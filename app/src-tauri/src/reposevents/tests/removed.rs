// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What was removed reaches the Repos view** (F3, #8165): today's lines in the model and the
//! rest under Earlier, answered from memory; one event at local midnight; and a set-aside entry
//! as a row before its removal and on its line after. Every timed case runs on the shared
//! `VirtualClock` (R-606).

use std::path::Path;
use std::sync::{Arc, Mutex};

use jiff::{Timestamp, ToSpan as _};
use purlis_core::dispatchplace::OpenChats;
use purlis_core::forge::budget::{Time as _, VirtualClock};
use purlis_core::forklock::counting;
use purlis_core::reposmodel::{
    FolderState, RemovedEntry, RemovedRestore, ReposModel, WorkspaceRepos,
};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::removed::Removed;
use purlis_core::sweep::{
    BranchFate, FailWhy, LastCommit, Mark, Marked, Place, PlaceRoot, Records, Removal, RemovedLine,
    RemovedWhy, SetAsideWhy, Step, Trigger, Writer,
};

use super::{Open, Sent, after_the_run, model, row_of};
use crate::planes::{PlaneId, Planes};

/// 24 November 2025 at `hour` o'clock where this machine is, `days` before it.
fn at(days: i64, hour: i8) -> Timestamp {
    jiff::civil::date(2025, 11, 24)
        .at(hour, 0, 0, 0)
        .checked_sub(days.days())
        .expect("a day")
        .to_zoned(jiff::tz::TimeZone::system())
        .expect("a time here")
        .timestamp()
}

fn ms(at: Timestamp) -> u64 {
    u64::try_from(at.as_millisecond()).expect("after the epoch")
}

/// A clock at `at`.
fn a_clock(at: Timestamp) -> Arc<VirtualClock> {
    Arc::new(VirtualClock::new(ms(at), 0))
}

/// The line of `alpha`'s `api` folder `piece`, on a branch of its name, removed at `at`.
fn a_line(piece: &str, at: Timestamp) -> RemovedLine {
    RemovedLine {
        v: 1,
        id: ulid::Ulid::from_parts(ms(at), 1),
        ts: at.to_string(),
        repo: "api".to_owned(),
        title: None,
        branch_name: piece.to_owned(),
        piece: piece.to_owned(),
        base: "main".to_owned(),
        last_commit: LastCommit {
            sha: "9f31e19d0c2b9f31e19d0c2b9f31e19d0c2b9f31".to_owned(),
            subject: "one".to_owned(),
            at: at.to_string(),
        },
        checkout_bytes: 4_096,
        why: RemovedWhy::OnBase,
        trigger: Trigger::You,
        branch: BranchFate::Kept,
        bytes_freed: None,
    }
}

/// `project`, held on `clock`, its records in `state` and its events kept in `sent`.
fn a_sweeping(
    project: &model::Project,
    clock: &Arc<VirtualClock>,
    state: &Path,
    sent: &Sent,
) -> (Planes, PlaneId) {
    let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .telling_sweeper(crate::sweeper::counted_telling(
            Arc::clone(clock) as _,
            model::a_scope(),
            state.to_path_buf(),
            Some(Arc::new(Open(Arc::new(Mutex::new(OpenChats::nobody()))))),
            sent.sends(),
        ));
    let plane = planes.open(&project.root);
    (planes, plane)
}

fn alpha(model: &ReposModel) -> &WorkspaceRepos {
    model
        .workspaces
        .iter()
        .find(|ws| ws.workspace == "alpha")
        .expect("alpha")
}

/// A page of Earlier, as the window's command reads it.
fn earlier(planes: &Planes, plane: &PlaneId, before: Option<&RemovedEntry>) -> Vec<RemovedEntry> {
    let before = before.map(|line| line.id.clone());
    crate::reposmodel::earlier(planes, plane, "alpha".to_owned(), before).expect("held")()
        .expect("a page")
}

fn names(entries: &[RemovedEntry]) -> Vec<&str> {
    entries.iter().map(|one| one.branch_name.as_str()).collect()
}

#[test]
fn today_s_lines_are_in_the_model_and_the_rest_under_earlier() {
    // R-170, R-283.
    let project = model::a_project_of(&[("api", &[])]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let removed = Removed::at(&state);
    for (piece, when) in [
        ("long-ago", at(31, 12)),
        ("weeks-ago", at(29, 12)),
        ("yesterday", at(1, 12)),
        ("today", at(0, 9)),
    ] {
        removed
            .append("alpha", &a_line(piece, when))
            .expect("a line");
    }
    let (clock, sent) = (a_clock(at(0, 12)), Sent::default());
    let (planes, plane) = a_sweeping(&project, &clock, &state, &sent);
    clock.until_waiting(1);

    let model = crate::reposmodel::of_held(&planes.held(&plane).expect("held"));
    assert_eq!(names(&alpha(&model).removed), ["today"]);
    assert_eq!(alpha(&model).earlier, 2, "within 30 days");
    let page = earlier(&planes, &plane, None);
    assert_eq!(names(&page), ["yesterday", "weeks-ago"]);
    let next = earlier(&planes, &plane, page.first());
    assert_eq!(names(&next), ["weeks-ago"], "the lines after the one held");
    assert!(earlier(&planes, &plane, page.last()).is_empty());
    drop(project.dir);
}

#[test]
fn removed_earlier_reads_no_file() {
    // R-294, R-309: once heard, a page is answered with Removed taken off the disk.
    let project = model::a_project_of(&[("api", &[])]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let removed = Removed::at(&state);
    removed
        .append("alpha", &a_line("yesterday", at(1, 12)))
        .expect("a line");
    let (clock, sent) = (a_clock(at(0, 12)), Sent::default());
    let (planes, plane) = a_sweeping(&project, &clock, &state, &sent);
    clock.until_waiting(1);
    std::fs::remove_dir_all(removed.folder()).expect("off the disk");

    let (page, tally) = counting::counted(|| earlier(&planes, &plane, None));
    assert_eq!(names(&page), ["yesterday"]);
    assert_eq!((tally.started, tally.mark_scans), (0, 0), "{tally:?}");
    drop(project.dir);
}

#[test]
fn one_event_is_emitted_at_local_midnight() {
    // R-294: with nothing else due or told.
    let project = model::a_project_of(&[("api", &[])]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let removed = Removed::at(&state);
    for (piece, hour) in [("morning", 9), ("noon", 12)] {
        removed
            .append("alpha", &a_line(piece, at(0, hour)))
            .expect("a line");
    }
    // Ten minutes before it, nearer than the timer's half hour.
    let midnight = at(-1, 0);
    let ten = 10 * 60 * 1_000;
    let (clock, sent) = (
        Arc::new(VirtualClock::new(ms(midnight) - ten, 0)),
        Sent::default(),
    );
    let (planes, plane) = a_sweeping(&project, &clock, &state, &sent);
    after_the_run(&planes, &plane, &clock, 3);
    let held = planes.held(&plane).expect("held");
    let told = held
        .with_repos_events(crate::reposevents::Emitter::told)
        .expect("the model follows");
    let before = sent.of(&plane).len();
    let model = crate::reposmodel::of_held(&held);
    assert_eq!(names(&alpha(&model).removed), ["noon", "morning"]);

    clock.advance(ms(midnight) - clock.wall() - 1);
    assert_eq!(sent.of(&plane).len(), before, "a moment before it: none");
    clock.advance(1);
    after_the_run(&planes, &plane, &clock, told + 1);

    let after = sent.of(&plane);
    assert_eq!(after.len(), before + 1, "one event: {after:#?}");
    let event = after.last().expect("the event");
    assert!(alpha(&event.head).removed.is_empty());
    assert_eq!(alpha(&event.head).earlier, 2);
    assert_eq!(event.removed_gone.len(), 2, "both left today");
    assert!(event.removed_upserted.is_empty());
    drop(held);
    drop(planes);
    drop(project.dir);
}

#[test]
fn a_set_aside_entry_shows_before_and_after_removed() {
    // R-120: a Finished row before `removed`, on its Removed line after; never needs you; its
    // bytes in `set_aside_bytes`.
    let project = model::a_project_of(&[("api", &["one"])]);
    let state = purlis_core::appstate::made(&project.root).expect("its app state");
    let (clock, sent) = (a_clock(at(0, 12)), Sent::default());
    let (planes, plane) = a_sweeping(&project, &clock, &state, &sent);
    after_the_run(&planes, &plane, &clock, 2);
    let held = planes.held(&plane).expect("held");
    let told = || {
        held.with_repos_events(crate::reposevents::Emitter::told)
            .expect("the model follows")
    };
    let records = StateRecords::at(&state)
        .with_project(&purlis_core::names::state(&project.root))
        .with_plane(held.root());
    // The first line of two is told to no one, so the one read that follows finds both.
    let quietly = StateRecords::at(&state)
        .with_project(&purlis_core::names::state(&project.root))
        .telling_no_one();

    let line = a_line("one", at(0, 11));
    let mark = Mark {
        id: line.id,
        folder: purlis_core::sweep::Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "one".to_owned(),
        },
    };
    let entry_at = format!("trash/{}/one", mark.id);
    std::fs::create_dir_all(state.join(&entry_at)).expect("its entry");
    let aside = |why: SetAsideWhy| Step::SetAside {
        ts: line.ts.clone(),
        at: Place {
            at: PlaceRoot::State,
            path: entry_at.clone(),
        },
        why,
    };
    let marked = Step::Marked(Box::new(Marked {
        ts: line.ts.clone(),
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "one".to_owned(),
        branch: "one".to_owned(),
        judged_tip: line.last_commit.sha.clone(),
        base: "main".to_owned(),
        fate: BranchFate::Kept,
        last_commit: line.last_commit.clone(),
        checkout_bytes: line.checkout_bytes,
        why: line.why.clone(),
        trigger: Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: Writer { pid: 1 },
    }));
    let was = told();
    quietly.step(&mark, marked).expect("marked");
    records
        .step(&mark, aside(SetAsideWhy::CouldNotFinish(FailWhy::InUse)))
        .expect("set aside");
    after_the_run(&planes, &plane, &clock, was + 1);
    let model = crate::reposmodel::of_held(&held);
    let state_of = |model: &ReposModel| row_of(model, "one").map(|row| row.state.clone());
    assert!(
        matches!(
            state_of(&model),
            Some(FolderState::Finished(Removal::SetAside { .. }))
        ),
        "{model:#?}"
    );
    assert!(alpha(&model).removed.is_empty());
    assert_eq!((model.badge, alpha(&model).counts.needs_you), (0, 0));

    // It is finished later, and its entry changed after: the folder is gone from its place.
    let folder = row_of(&model, "one")
        .and_then(|row| row.path.clone())
        .expect("a path");
    std::fs::remove_dir_all(&folder).expect("moved away");
    Removed::at(&state)
        .append("alpha", &line)
        .expect("its line");
    let was = told();
    let ts = line.ts.clone();
    quietly.step(&mark, Step::Removed { ts }).expect("removed");
    records
        .step(&mark, aside(SetAsideWhy::ChangedAfterRemoval))
        .expect("set aside again");
    after_the_run(&planes, &plane, &clock, was + 1);

    let model = crate::reposmodel::of_held(&held);
    assert_eq!(state_of(&model), None, "no row any more");
    let [one] = &alpha(&model).removed[..] else {
        panic!("one line: {model:#?}");
    };
    let note = one.set_aside.as_ref().expect("where it is");
    assert_eq!(note.why, SetAsideWhy::ChangedAfterRemoval);
    assert_eq!(note.path, state.join(&entry_at).display().to_string());
    assert!(
        matches!(&one.restore, RemovedRestore::Cannot(why) if why.in_window == "Delete it first."),
        "{one:#?}"
    );
    assert_eq!((model.badge, alpha(&model).counts.needs_you), (0, 0));
    assert_eq!(alpha(&model).totals.set_aside_bytes.to_string(), "4096");
    let event = sent.of(&plane).pop().expect("an event");
    assert_eq!(event.rows_gone.len(), 1, "{event:#?}");
    assert_eq!(event.rows_gone[0].removed.as_deref(), Some(one.id.as_str()));
    drop(held);
    drop(planes);
    drop(project.dir);
}
