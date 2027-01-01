// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's Clear build outputs, on real folders** (#10750, R-236): what a run read says
//! which of the chosen folders have outputs to lose, and `sweep::clear` takes them. Only the
//! chosen folders' go, and everything that keeps an output from purlis's own clearing keeps it
//! from the person's too, each with its reason.

use std::path::PathBuf;

use purlis_core::reposmodel::{Found, Outputs, Stays, Went};
use purlis_core::sweep::clearing::chosen::{chosen, read};
use purlis_core::sweep::removed::Clocks;
use purlis_core::sweep::trash::Places;
use purlis_core::sweep::{ClearedBecause, Mode, RemovedWhy, Scope, Swept};

use super::super::swept;
use super::a_run_clears_what_it_read::{Pass, ROOM, ahead, reads};
use super::{Bench, CHAT, before, event, standing, turn};

/// `one` and `two`, each ahead of its base with a `target/` and a `node_modules/`: what purlis's
/// own clearing leaves while the disk has room. And two hours after they were built.
fn both() -> (Bench, [PathBuf; 4], jiff::Timestamp) {
    let bench = Bench::new(&["one", "two"]);
    ahead(&bench.at("one"));
    ahead(&bench.at("two"));
    let outputs = [
        bench.build("one", "target"),
        bench.build("one", "node_modules"),
        bench.build("two", "target"),
        bench.build("two", "node_modules"),
    ];
    let now = outputs
        .iter()
        .map(|output| bench.since_changed(output, 120))
        .max()
        .unwrap();
    (bench, outputs, now)
}

/// What came of clearing `pieces` for the person, `pass` saying how the world is.
fn clears(
    pass: &Pass,
    bench: &Bench,
    swept: &Swept,
    pieces: &[&str],
    now: jiff::Timestamp,
) -> Vec<(String, Went)> {
    let folders: Vec<_> = pieces.iter().map(|piece| bench.folder(piece)).collect();
    let (went, heard, told) = pass.over(&pass.volumes(), bench, swept, |clears| {
        chosen(clears, &folders, now)
    });
    assert!(told.is_empty(), "the person's clear tells no chat (R-615)");
    let cleared: Vec<_> = went.iter().filter(|(_, went)| went.cleared).collect();
    assert_eq!(heard.len(), cleared.len(), "{heard:?} {went:?}");
    assert!(heard.iter().all(|(_, why)| *why == ClearedBecause::You));
    went.into_iter()
        .map(|(folder, went)| (folder.piece, went))
        .collect()
}

/// What the run that answered `swept` found of `piece`'s outputs, on the disks of `pass`.
fn found(pass: &Pass, bench: &Bench, swept: &Swept, piece: &str) -> Option<Outputs> {
    found_whole(pass, bench, swept, piece).map(|found| found.outputs)
}

fn found_whole(pass: &Pass, bench: &Bench, swept: &Swept, piece: &str) -> Option<Found> {
    let places = Places {
        plane: &bench.plane,
        state: &bench.state,
        project_state: &bench.project_state,
    };
    read(
        &bench.plane,
        &swept.clearable,
        &swept.ignored,
        &pass.volumes(),
        &places,
        &|| pass.stopped,
    )
    .get(&bench.folder(piece))
    .copied()
}

/// **Every kind of the chosen folder's outputs goes, though the disk has room, and no other
/// folder's**: its line says the person did it, and its work stays.
#[test]
fn only_the_chosen_folders_outputs_go_and_the_line_says_the_person_did_it() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    let results = bench.build("one", "results");
    let (pass, swept) = (Pass::of(&bench, ROOM), reads(&bench));
    assert_eq!(pass.run(&bench, &swept, now), [], "purlis's own takes none");
    assert_eq!(found(&pass, &bench, &swept, "one"), Some(Outputs::Go));

    let went = clears(&pass, &bench, &swept, &["one"], now);

    let [(piece, came)] = &went[..] else {
        panic!("{went:?}");
    };
    assert_eq!((&**piece, came.cleared, &came.stays), ("one", true, &None));
    assert!(!outputs[0].exists() && !outputs[1].exists(), "both kinds");
    assert!(outputs[2].exists() && outputs[3].exists(), "not chosen");
    assert!(bench.at("one").join("work.txt").exists(), "its work stays");
    assert!(results.join("made.txt").exists(), "no build made it");
    let lines = bench.removed(now);
    let [line] = &lines[..] else {
        panic!("one line: {lines:?}");
    };
    assert_eq!(Some(line.id), came.line);
    assert_eq!(
        line.why,
        RemovedWhy::BuildOutputsCleared {
            because: ClearedBecause::You
        }
    );
    assert_eq!(line.branch_name, "one");
    // What the list says next: it has none now.
    assert_eq!(found(&pass, &bench, &swept, "one"), Some(Outputs::Nothing));
}

/// **A folder in use keeps its outputs whoever asks**, and the folder beside it loses its own.
#[test]
fn a_chosen_folder_in_use_keeps_its_outputs_and_says_why() {
    purlis_core::unsteered!();
    let long_ago = |now| turn(CHAT, before(now, 600), before(now, 500));
    type World = Box<dyn Fn(&Bench, jiff::Timestamp, &mut Pass)>;
    let cases: [(Stays, World); 3] = [
        (
            Stays::ChatWorking,
            Box::new(|bench, now, pass| {
                pass.who = standing(&bench.at("one"), false);
                pass.events = vec![event(CHAT, "hook.userpromptsubmit", before(now, 90))];
            }),
        ),
        (
            Stays::ChatLately,
            Box::new(|bench, now, pass| {
                pass.who = standing(&bench.at("one"), false);
                pass.events = turn(CHAT, before(now, 90), before(now, 5));
            }),
        ),
        (
            Stays::Building,
            Box::new(move |bench, now, pass| {
                pass.who = standing(&bench.at("one"), true);
                pass.events = long_ago(now);
            }),
        ),
    ];
    for (why, world) in cases {
        let (bench, outputs, now) = both();
        let mut pass = Pass::of(&bench, ROOM);
        world(&bench, now, &mut pass);

        let went = clears(&pass, &bench, &reads(&bench), &["one", "two"], now);

        assert_eq!(went[0], ("one".to_owned(), Went::stays(why.clone())));
        assert!(went[1].1.cleared, "{why:?}: {went:?}");
        assert!(outputs[0].exists() && outputs[1].exists(), "{why:?}");
        assert!(!outputs[2].exists() && !outputs[3].exists(), "{why:?}");
    }
}

/// A build with no chat of purlis's holds Cargo's own lock.
#[test]
fn a_build_in_progress_keeps_the_chosen_folder_s_target() {
    purlis_core::unsteered!();
    let (bench, outputs, _) = both();
    let lock = outputs[0].join("debug/.cargo-lock");
    std::fs::write(&lock, "").unwrap();
    let held = std::fs::File::open(&lock).unwrap();
    held.lock().unwrap();
    let now = bench.later();

    let went = clears(
        &Pass::of(&bench, ROOM),
        &bench,
        &reads(&bench),
        &["one"],
        now,
    );

    assert_eq!(went[0].1.stays, Some(Stays::Building), "{went:?}");
    assert!(outputs[0].exists(), "a build in progress is never touched");
    drop(held);
}

/// The hour and the steady clock hold for the person as for purlis.
#[test]
fn outputs_used_lately_and_a_clock_that_moved_keep_them_all() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    let swept = reads(&bench);
    let moved = Pass {
        clocks: Clocks::Disagree,
        ..Pass::of(&bench, ROOM)
    };
    let went = clears(&moved, &bench, &swept, &["one"], now);
    assert_eq!(went, [("one".to_owned(), Went::stays(Stays::ClockMoved))]);

    // The list is told when they were last used, by the look the clearing takes.
    let used = found_whole(&Pass::of(&bench, ROOM), &bench, &swept, "one").and_then(|it| it.used);
    let (first, last) = used.expect("read");
    let latest = |output: &PathBuf| bench.since_changed(&output.join("debug"), 0);
    let each = [latest(&outputs[0]), latest(&outputs[1])];
    assert!(first >= each[0].min(each[1]) && last >= first && last < now);

    let soon = bench.since_changed(&outputs[0], 30);
    let went = clears(&Pass::of(&bench, ROOM), &bench, &swept, &["one"], soon);
    assert_eq!(went, [("one".to_owned(), Went::stays(Stays::UsedLately))]);
    assert!(outputs.iter().all(|output| output.exists()));
}

/// **R-239**: one of its outputs linked into keeps that one alone; every one keeps them all.
#[test]
fn an_output_another_folder_links_into_stays_and_the_rest_go() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    let link = |to: &PathBuf, name: &str| {
        std::os::unix::fs::symlink(to.join("debug"), bench.at("two").join(name)).unwrap();
    };
    let pass = Pass::of(&bench, ROOM);
    link(&outputs[0], "deps");
    link(&outputs[1], "modules");
    let swept = reads(&bench);
    assert_eq!(
        found(&pass, &bench, &swept, "one"),
        Some(Outputs::LinkedInto)
    );
    let went = clears(&pass, &bench, &swept, &["one"], now);
    assert_eq!(went, [("one".to_owned(), Went::stays(Stays::LinkedInto))]);
    assert!(outputs[0].exists() && outputs[1].exists());

    std::fs::remove_file(bench.at("two").join("modules")).unwrap();
    let swept = reads(&bench);
    assert_eq!(found(&pass, &bench, &swept, "one"), Some(Outputs::GoInPart));
    let went = clears(&pass, &bench, &swept, &["one"], now);
    assert!(went[0].1.cleared, "{went:?}");
    assert_eq!(went[0].1.stays, Some(Stays::LinkedInto));
    assert!(outputs[0].exists() && !outputs[1].exists());
}

/// **R-239, as an act reads**: the chosen folder alone is read, and a folder nobody chose links
/// into its `target/`. The links of the whole workspace are read all the same, so it stays.
#[test]
fn a_link_from_a_folder_not_chosen_keeps_the_output() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    std::os::unix::fs::symlink(outputs[0].join("debug"), bench.at("two").join("deps")).unwrap();
    let alone = Scope::Folders(vec![bench.folder("one")]);
    let read = swept(&bench.plane, alone, Mode::Propose, &bench.records).0;
    let judged: Vec<_> = read.clearable.iter().map(|one| &one.folder).collect();
    assert_eq!(judged, [&bench.folder("one")], "no other is read");
    let pass = Pass::of(&bench, ROOM);
    assert_eq!(found(&pass, &bench, &read, "one"), Some(Outputs::GoInPart));

    let went = clears(&pass, &bench, &read, &["one"], now);

    assert_eq!(went[0].1.stays, Some(Stays::LinkedInto), "{went:?}");
    assert!(outputs[0].exists(), "linked into from a folder not chosen");
    assert!(!outputs[1].exists(), "nothing links into node_modules");
}

/// **A folder on another disk than both trash places stays**, and nothing of it is moved or
/// deleted where it stands. One place on its disk is enough for it to go.
#[test]
fn a_chosen_folder_on_another_disk_keeps_its_outputs() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    let swept = reads(&bench);
    let gb = |free: u64| free * 1_000_000_000;
    let mut pass = Pass::of(&bench, ROOM);
    pass.disks.push((bench.at("one"), gb(ROOM), gb(1_000)));
    pass.disks.push((bench.data.clone(), gb(ROOM), gb(1_000)));
    assert_eq!(
        found(&pass, &bench, &swept, "one"),
        Some(Outputs::OtherDisk)
    );
    assert_eq!(found(&pass, &bench, &swept, "two"), Some(Outputs::Go));

    let went = clears(&pass, &bench, &swept, &["one", "two"], now);

    assert_eq!(went[0].1, Went::stays(Stays::OtherDisk));
    assert!(went[1].1.cleared, "{went:?}");
    assert!(outputs[0].exists() && outputs[1].exists());

    // Where a trash place's disk is not known, and the other's is another: not known.
    pass.disks.pop();
    assert_eq!(found(&pass, &bench, &swept, "one"), Some(Outputs::Unread));
}

/// **What cannot be read is kept and said**: git cannot read `two` now, so whether it links into
/// `one` is not known, and neither is judged. A folder the run did not read is as little.
#[test]
fn what_the_run_could_not_read_keeps_its_outputs() {
    purlis_core::unsteered!();
    let (bench, outputs, now) = both();
    let pass = Pass::of(&bench, ROOM);
    std::fs::write(bench.at("two").join(".git"), "gitdir: /nowhere\n").unwrap();
    let swept = reads(&bench);

    let went = clears(&pass, &bench, &swept, &["one", "two"], now);

    for (piece, came) in &went {
        assert_eq!(*came, Went::stays(Stays::Unread), "{piece}");
    }
    assert_eq!(found(&pass, &bench, &swept, "one"), Some(Outputs::Unread));
    assert!(outputs.iter().all(|output| output.exists()));
}

/// A folder with none says so, and a sweeper being stopped clears nothing more.
#[test]
fn a_folder_with_no_outputs_and_a_stopped_sweeper_say_so() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one"]);
    let now = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let pass = Pass::of(&bench, ROOM);
    let went = clears(&pass, &bench, &reads(&bench), &["one"], now);
    assert_eq!(went, [("one".to_owned(), Went::stays(Stays::Nothing))]);

    let (bench, outputs, now) = both();
    let stopping = Pass {
        stopped: true,
        ..Pass::of(&bench, ROOM)
    };
    let swept = reads(&bench);
    assert_eq!(found(&stopping, &bench, &swept, "one"), None, "not read");
    let went = clears(&stopping, &bench, &swept, &["one", "two"], now);
    assert!(
        went.iter()
            .all(|(_, came)| *came == Went::stays(Stays::Stopped)),
        "{went:?}"
    );
    assert!(outputs.iter().all(|output| output.exists()));
}
