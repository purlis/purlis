// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An ended chat's build outputs go by themselves** (D-DISK-4, #10749, `docs/disk.md`): a real
//! propose run reads a real branch folder, whose chat the project's own store of closed chats
//! says closed, and the clearing goes over what it read. No yes is given anywhere. In any doubt
//! the outputs stay.

use std::path::PathBuf;
use std::time::Duration;

use purlis_core::chatrecords::{self, ChatRecord, StartedBy};
use purlis_core::dispatchrecord;
use purlis_core::piececlaim::Live;
use purlis_core::reopen::Chat;
use purlis_core::sweep::removed::Clocks;
use purlis_core::sweep::sweeper::{Again, not_known};
use purlis_core::sweep::{ClearedBecause, RemovedWhy, StepKind, Swept};

use super::a_run_clears_what_it_read::{FLOOR, LOW, Pass, ROOM, ahead, reaches_its_base, reads};
use super::{Bench, CHAT, OpenNow, nobody, standing};
use crate::support::{folders, git};

/// Another chat than [`CHAT`].
const ANOTHER: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VD";

const HOUR: Duration = Duration::from_secs(60 * 60);

/// The chat `id`, started in the folder `piece`, closed for good.
fn closed(bench: &Bench, id: &str, piece: &str) {
    chatrecords::keep(
        &bench.plane,
        &ChatRecord {
            number: id.bytes().last().map(u32::from).unwrap(),
            id: id.to_owned(),
            title: "a chat".to_owned(),
            started: "2026-12-01T09:00:00Z".to_owned(),
            ended: "2026-12-01T10:00:00Z".to_owned(),
            started_by: StartedBy::Person,
            place: bench.f.ws.clone(),
            earlier: Vec::new(),
            chat: Some(Chat {
                program: "claude".to_owned(),
                cwd: Some(bench.at(piece)),
                ..Chat::default()
            }),
        },
    )
    .unwrap();
}

/// `one`, ahead of its base with `target/`, `node_modules/` and `dist/`, its chat closed.
fn ended() -> (Bench, [PathBuf; 3]) {
    let bench = Bench::new(&["one"]);
    ahead(&bench.at("one"));
    let outputs = ["target", "node_modules", "dist"].map(|name| bench.build("one", name));
    closed(&bench, CHAT, "one");
    (bench, outputs)
}

/// `minutes` after the last of `outputs` was used.
fn after(bench: &Bench, outputs: &[PathBuf], minutes: i64) -> jiff::Timestamp {
    outputs
        .iter()
        .map(|output| bench.since_changed(output, minutes))
        .max()
        .unwrap()
}

/// A run of `pass`, two hours after the outputs were last used, clears nothing.
fn keeps(what: &str, bench: &Bench, outputs: &[PathBuf], pass: &Pass) {
    let did = pass.run(bench, &reads(bench), after(bench, outputs, 120));
    assert_eq!(did, [], "{what}");
    assert!(outputs.iter().all(|output| output.exists()), "{what}");
}

/// The first box: no yes, plenty of free space, an unmerged branch.
#[test]
fn an_ended_chats_outputs_go_an_hour_after_their_last_use_and_nothing_else_does() {
    purlis_core::unsteered!();
    let (bench, outputs) = ended();
    let one = bench.at("one");
    // Work nobody committed, and what git ignores that no build wrote.
    std::fs::write(one.join("work.txt"), "changed\n").unwrap();
    std::fs::write(one.join("notes.md"), "untracked").unwrap();
    std::fs::create_dir(one.join("results")).unwrap();
    std::fs::write(one.join("results/.env"), "KEY=1").unwrap();
    let head = git(&one, &["rev-parse", "HEAD"]).stdout;
    let status = git(&one, &["status", "--porcelain"]).stdout;
    let read = reads(&bench);
    let roomy = || Pass::of(&bench, ROOM);

    let (did, _, again) = roomy().told(&bench, &read, after(&bench, &outputs, 59));
    assert_eq!(did, [], "59 minutes");
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].0, "one");
    // The minute that is left, and at most a second of the clock's rounding.
    let Again::In(left) = again[0].1 else {
        panic!("it waits for no chat: {again:?}");
    };
    assert!(
        left > Duration::from_secs(59) && left <= Duration::from_secs(61),
        "{left:?}"
    );

    let now = after(&bench, &outputs, 61);
    let (did, told, again) = roomy().told(&bench, &read, now);

    assert_eq!(did, [("one".to_owned(), ClearedBecause::ChatEnded)]);
    assert_eq!((told.len(), again.len()), (0, 0));
    assert!(!outputs[0].exists());
    assert!(outputs[1].exists() && outputs[2].exists(), "only target/");
    let text = |path: &str| std::fs::read_to_string(one.join(path)).unwrap();
    assert_eq!(text("work.txt"), "changed\n");
    assert_eq!(text("notes.md"), "untracked");
    assert_eq!(text("results/.env"), "KEY=1");
    assert_eq!(git(&one, &["rev-parse", "HEAD"]).stdout, head);
    assert_eq!(git(&one, &["status", "--porcelain"]).stdout, status);
    assert_eq!(git(&one, &["branch", "--show-current"]).stdout, b"one\n");
    let lines = bench.removed(now);
    assert_eq!(lines.len(), 1, "one line: {lines:?}");
    assert_eq!(
        lines[0].why,
        RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::ChatEnded
        }
    );
    assert_eq!(bench.kinds().first(), Some(&StepKind::Clearing));
}

/// What an ended chat left beside `target/` may be in use with nothing to tell of it, as by the
/// person's own dev server: it goes only while the disk is low, and brings no reading by itself.
#[test]
fn an_ended_chats_other_build_outputs_go_only_while_the_disk_is_low() {
    purlis_core::unsteered!();
    let there = |outputs: &[PathBuf; 3]| outputs.each_ref().map(|output| output.exists());
    for (free, stay) in [
        (ROOM, [false, true, true]),
        (LOW, [false; 3]),
        (FLOOR, [false; 3]),
    ] {
        let (bench, outputs) = ended();
        let now = after(&bench, &outputs, 120);
        let (did, _, again) = Pass::of(&bench, free).told(&bench, &reads(&bench), now);
        assert_eq!(did, [("one".to_owned(), ClearedBecause::ChatEnded)]);
        assert_eq!(there(&outputs), stay, "{free} GB free");
        assert_eq!(again, [], "{free} GB free");

        // Read again with only those left, it clears nothing and asks for no other reading.
        let later = Pass::of(&bench, ROOM).told(&bench, &reads(&bench), now);
        assert_eq!((later.0, later.2), (Vec::new(), Vec::new()));
        assert_eq!(there(&outputs), stay, "{free} GB free");
    }
}

/// The second box: an open chat's outputs, its commits on their base or not.
#[test]
fn an_open_chats_outputs_stay_while_the_disk_has_room() {
    purlis_core::unsteered!();
    for merged in [false, true] {
        let bench = Bench::new(&["one"]);
        if merged {
            reaches_its_base(&bench, "one");
        } else {
            ahead(&bench.at("one"));
        }
        let outputs = [bench.build("one", "target")];
        let now = after(&bench, &outputs, 600);
        let idle = |free| Pass {
            who: standing(&bench.at("one"), false),
            events: super::turn(CHAT, super::before(now, 500), super::before(now, 400)),
            ..Pass::of(&bench, free)
        };
        assert_eq!(idle(ROOM).run(&bench, &reads(&bench), now), []);
        assert!(outputs[0].exists(), "merged: {merged}");
        let low = idle(LOW).run(&bench, &reads(&bench), now);
        assert_eq!(low, [("one".to_owned(), ClearedBecause::Pressure)]);
    }
}

/// The third box: used a minute ago, at the floor and not above it, though the run read that
/// folder alone.
#[test]
fn at_the_floor_an_ended_chats_outputs_go_at_once() {
    purlis_core::unsteered!();
    for whole in [true, false] {
        for (free, goes) in [(ROOM, false), (LOW, false), (FLOOR, true)] {
            let (bench, outputs) = ended();
            let now = after(&bench, &outputs, 1);
            let pass = Pass {
                whole,
                ..Pass::of(&bench, free)
            };
            let (did, _, again) = pass.told(&bench, &reads(&bench), now);
            let case = format!("{free} GB free, whole: {whole}");
            assert_eq!(did.len(), usize::from(goes), "{case}");
            for output in &outputs {
                assert_eq!(!output.exists(), goes, "{output:?}, {case}");
            }
            assert_eq!(again.is_empty(), goes, "{case}: {again:?}");
        }
    }
}

/// The fourth box: Cargo's own lock is held by a build that goes on with its chat gone.
#[test]
fn a_build_that_goes_on_in_the_background_keeps_its_target() {
    purlis_core::unsteered!();
    for (free, minutes) in [(ROOM, 120), (FLOOR, 1)] {
        let bench = Bench::built(&["target"]);
        ahead(&bench.at("one"));
        closed(&bench, CHAT, "one");
        let target = bench.at("one").join("target");
        let lock = std::fs::File::create(target.join("debug/.cargo-lock")).unwrap();
        lock.lock().unwrap();
        let now = after(&bench, std::slice::from_ref(&target), minutes);
        let read = reads(&bench);

        let (did, _, again) = Pass::of(&bench, free).told(&bench, &read, now);
        assert_eq!(did, [], "{free} GB free");
        assert!(target.exists(), "{free} GB free");
        assert_eq!(again.len(), 1, "it is read again: {again:?}");

        drop(lock);
        assert_eq!(Pass::of(&bench, free).run(&bench, &read, now).len(), 1);
        assert!(!target.exists());
    }
}

/// Which record says a chat ended, and what each folder gets of it.
#[test]
fn only_a_folder_whose_every_chat_is_known_to_have_ended_loses_its_outputs() {
    purlis_core::unsteered!();
    let who = |id: &str, bench: &Bench| {
        let mut who = standing(&bench.at("one"), false);
        who.chats[0].id = Some(id.to_owned());
        who
    };

    // No chat ever stood there: a folder the person cut by hand.
    let bench = Bench::new(&["one"]);
    ahead(&bench.at("one"));
    let outputs = [bench.build("one", "target")];
    keeps("no chat", &bench, &outputs, &Pass::of(&bench, ROOM));

    // Two chats, one of them open still. Then both closed.
    let (bench, outputs) = ended();
    let open = Pass {
        who: who(ANOTHER, &bench),
        ..Pass::of(&bench, ROOM)
    };
    keeps("another chat is open there", &bench, &outputs, &open);
    // The same chat, opened again under its id: standing there, and by its id alone.
    let again = Pass {
        who: who(CHAT, &bench),
        ..Pass::of(&bench, ROOM)
    };
    keeps("it was opened again", &bench, &outputs, &again);
    let mut elsewhere = nobody();
    elsewhere.open.live = Some(vec![Live {
        id: CHAT.to_owned(),
        chat: Some(7),
        back: true,
        title: None,
    }]);
    let by_id = Pass {
        who: elsewhere,
        ..Pass::of(&bench, ROOM)
    };
    keeps("it is open by its id", &bench, &outputs, &by_id);
    // One still starting is in no list of open chats.
    let mut starting = nobody();
    starting.chats = who(CHAT, &bench).chats;
    starting.chats[0].id = None;
    let starts = Pass {
        who: starting,
        ..Pass::of(&bench, ROOM)
    };
    keeps("a chat starts there", &bench, &outputs, &starts);
    // Opened in the moment between the choice and the move.
    let then = Pass {
        who_then: Some(who(CHAT, &bench)),
        events: Vec::new(),
        ..Pass::of(&bench, ROOM)
    };
    keeps("it opens as they go", &bench, &outputs, &then);

    closed(&bench, ANOTHER, "one");
    let now = after(&bench, &outputs, 120);
    let did = Pass::of(&bench, ROOM).run(&bench, &reads(&bench), now);
    assert_eq!(did, [("one".to_owned(), ClearedBecause::ChatEnded)]);
}

/// A folder the person cut by hand, its commits on their base: with room on the disk nothing goes
/// from it, for no chat ended there. D4.2 took it once the person had said yes.
#[test]
fn a_merged_folder_made_by_hand_keeps_its_outputs_while_the_disk_has_room() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one"]);
    reaches_its_base(&bench, "one");
    let outputs = ["target", "node_modules"].map(|name| bench.build("one", name));
    keeps("with room", &bench, &outputs, &Pass::of(&bench, ROOM));

    let now = after(&bench, &outputs, 120);
    let low = Pass::of(&bench, LOW).run(&bench, &reads(&bench), now);
    assert_eq!(low, [("one".to_owned(), ClearedBecause::Pressure)]);

    // The same folder, had a chat ended there.
    let outputs = [bench.build("one", "target")];
    closed(&bench, CHAT, "one");
    let now = after(&bench, &outputs, 120);
    let did = Pass::of(&bench, ROOM).run(&bench, &reads(&bench), now);
    assert_eq!(did, [("one".to_owned(), ClearedBecause::ChatEnded)]);
}

/// A chat that hibernated, or stopped with the app or the machine, has not ended: it has no
/// closed record, and beside one that closed it still stands in the folder.
#[test]
fn a_chat_that_hibernated_or_stopped_with_the_app_has_not_ended() {
    purlis_core::unsteered!();
    let hibernated = |bench: &Bench| {
        // As the app says it: open by its id, standing there, and no program of its runs.
        let mut who = nobody();
        who.open.live = Some(vec![Live {
            id: ANOTHER.to_owned(),
            chat: Some(7),
            back: false,
            title: None,
        }]);
        who.open.stand_at = vec![bench.at("one")];
        who
    };
    let stopped = |bench: &Bench| {
        // Before the app's chats are back only the record of what was open names it, by where it
        // stood.
        let mut who = nobody();
        who.open.unnamed = true;
        who.open.stand_at = vec![bench.at("one")];
        who
    };
    for (what, who) in [
        ("hibernated", &hibernated as &dyn Fn(&Bench) -> OpenNow),
        ("stopped with the app", &stopped),
    ] {
        // Alone in its folder: nothing says that a chat closed.
        let bench = Bench::new(&["one"]);
        ahead(&bench.at("one"));
        let outputs = [bench.build("one", "target")];
        let pass = Pass {
            who: who(&bench),
            ..Pass::of(&bench, ROOM)
        };
        keeps(what, &bench, &outputs, &pass);

        // Beside one that closed. The control: it goes once that is the only one.
        let (bench, outputs) = ended();
        let pass = Pass {
            who: who(&bench),
            ..Pass::of(&bench, ROOM)
        };
        keeps(what, &bench, &outputs, &pass);
        let now = after(&bench, &outputs, 120);
        let did = Pass::of(&bench, ROOM).run(&bench, &reads(&bench), now);
        assert_eq!(did.len(), 1, "{what}");
    }
}

/// A task that has not ended keeps its folder though its chat is not open: it may wait to start.
#[test]
fn a_task_that_has_not_ended_keeps_the_outputs_of_its_folder() {
    purlis_core::unsteered!();
    let (bench, outputs) = ended();
    let task = |ended| {
        let id = dispatchrecord::mint();
        folders::task_record(&bench.f, id, "api", "one", "one", "a task", ended);
    };
    task(false);
    // A newer one that ended does not speak for it.
    task(true);
    keeps("it runs", &bench, &outputs, &Pass::of(&bench, ROOM));

    std::fs::remove_dir_all(dispatchrecord::dir(&bench.plane)).unwrap();
    task(true);
    let now = after(&bench, &outputs, 120);
    let did = Pass::of(&bench, ROOM).run(&bench, &reads(&bench), now);
    assert_eq!(did.len(), 1, "every task of it ended");
}

/// Each record that says who is there, unreadable in turn, at the floor.
#[test]
fn what_cannot_be_read_keeps_an_ended_chats_outputs() {
    purlis_core::unsteered!();
    let floor = |bench: &Bench| Pass::of(bench, FLOOR);
    // Low disk may take an idle folder's `target/` by itself, so each run read some folders only.
    let some = |bench: &Bench| Pass {
        whole: false,
        ..floor(bench)
    };

    let (bench, outputs) = ended();
    let store = chatrecords::path(&bench.plane);
    let text = std::fs::read_to_string(&store).unwrap();
    std::fs::write(&store, &text[..text.len() - 3]).unwrap();
    keeps("the closed chats", &bench, &outputs, &some(&bench));

    let (bench, outputs) = ended();
    let id = dispatchrecord::mint();
    folders::task_record(&bench.f, id.clone(), "api", "one", "one", "torn", true);
    let record = std::fs::read_dir(dispatchrecord::dir(&bench.plane))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains(&id))
        .unwrap();
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, &text[..text.len() - 3]).unwrap();
    keeps("a dispatch record", &bench, &outputs, &some(&bench));

    let (bench, outputs) = ended();
    let no_events = Pass {
        no_events: true,
        ..some(&bench)
    };
    keeps("the event log", &bench, &outputs, &no_events);

    let (bench, outputs) = ended();
    let unknown = Pass {
        who: OpenNow {
            open: not_known(),
            chats: Vec::new(),
        },
        ..some(&bench)
    };
    keeps("who is open", &bench, &outputs, &unknown);
    // It is asked again later.
    let now = after(&bench, &outputs, 120);
    let again = unknown.told(&bench, &reads(&bench), now).2;
    assert_eq!(again, [("one".to_owned(), Again::In(HOUR))]);

    // The claims of the workspace: a log that is not text, once the run has read the folder.
    let (bench, outputs) = ended();
    let now = after(&bench, &outputs, 120);
    let read = reads(&bench);
    let logs = purlis_core::pieces::dir_for(&bench.plane, &bench.f.ws);
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("another.jsonl"), [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(some(&bench).run(&bench, &read, now), [], "the claims");
    assert!(outputs.iter().all(|output| output.exists()));
}

/// What a run answers of a folder it was for, by why its outputs stay: read again in an hour where
/// that may pass, once a chat ends where one keeps it, and not at all where nothing here changes it.
#[test]
fn a_folder_an_ended_chat_left_is_read_again_only_where_that_may_clear_it() {
    purlis_core::unsteered!();
    let again = |bench: &Bench, outputs: &[PathBuf], pass: Pass, read: &Swept| {
        let pass = Pass {
            asked: vec![bench.folder("one")],
            whole: false,
            ..pass
        };
        let (did, _, again) = pass.told(bench, read, after(bench, outputs, 120));
        assert_eq!(did, []);
        again.into_iter().map(|(_, when)| when).collect::<Vec<_>>()
    };
    let hour = [Again::In(HOUR)];
    let roomy = |bench: &Bench| Pass::of(bench, ROOM);

    // Its workspace could not be read, so the run says nothing of it.
    let (bench, outputs) = ended();
    let nothing = Swept::default();
    assert_eq!(again(&bench, &outputs, roomy(&bench), &nothing), hour);
    // Nor could its disk.
    let read = reads(&bench);
    let no_disk = Pass {
        disks: Vec::new(),
        ..roomy(&bench)
    };
    assert_eq!(again(&bench, &outputs, no_disk, &read), hour, "no disk");
    // Another chat, still open, stands there: its own end is what changes it.
    let mut who = standing(&bench.at("one"), false);
    who.chats[0].id = Some(ANOTHER.to_owned());
    let open = Pass {
        who,
        ..roomy(&bench)
    };
    let once = [Again::OnceAChatEnds];
    assert_eq!(again(&bench, &outputs, open, &read), once, "a chat");
    // Which chats closed cannot be read.
    let store = chatrecords::path(&bench.plane);
    let text = std::fs::read_to_string(&store).unwrap();
    std::fs::write(&store, &text[..text.len() - 3]).unwrap();
    assert_eq!(again(&bench, &outputs, roomy(&bench), &read), hour, "torn");

    // Another folder links into its one output.
    let bench = Bench::new(&["one", "two"]);
    ahead(&bench.at("one"));
    let outputs = [bench.build("one", "target")];
    closed(&bench, CHAT, "one");
    std::os::unix::fs::symlink(&outputs[0], bench.at("two").join("linked")).unwrap();
    let read = reads(&bench);
    assert_eq!(again(&bench, &outputs, roomy(&bench), &read), [], "linked");
    assert!(outputs[0].exists());

    // Only the harness's own folder is left.
    let bench = Bench::new(&["one"]);
    ahead(&bench.at("one"));
    let outputs = [bench.build("one", ".claude/.cc-writes")];
    closed(&bench, CHAT, "one");
    let read = reads(&bench);
    assert_eq!(again(&bench, &outputs, roomy(&bench), &read), [], "harness");
}

/// While no age can be told nothing goes, and the folder is read again as soon as one can.
#[test]
fn while_the_clocks_disagree_an_ended_chats_outputs_wait_and_are_not_forgotten() {
    purlis_core::unsteered!();
    let (bench, outputs) = ended();
    let moved = Pass {
        clocks: Clocks::Disagree,
        ..Pass::of(&bench, FLOOR)
    };
    let now = after(&bench, &outputs, 600);
    let (did, _, again) = moved.told(&bench, &reads(&bench), now);
    assert_eq!(did, []);
    assert_eq!(again, [("one".to_owned(), Again::In(Duration::ZERO))]);
    assert!(outputs.iter().all(|output| output.exists()));
}
