// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's yes, from the window's command to the disk** (F2.2, #8164): the list
//! `folders_preview` drew is handed over, the project's own sweeper carries it out, and what it
//! came to goes to the window that asked. How each folder is judged again is the core's, tested
//! there.

use purlis_core::reposmodel::ConfirmList;

use super::{Accepted, HANDING, handed};
use crate::planes::{PlaneId, Planes};

/// `folders_apply` of `list`, as the main window asks it.
pub(crate) async fn hand(
    planes: &Planes,
    plane: &PlaneId,
    list: ConfirmList,
) -> Result<Accepted, String> {
    let hand = handed(planes, crate::windows::MAIN, plane, list)?;
    crate::answer("folders_apply", HANDING, hand).await
}

/// A project no sweeper reads answers that nothing was removed, never an id no result follows.
#[test]
fn with_no_sweeper_the_yes_is_refused_in_words() {
    let project = crate::reposmodel::tests::a_project_of(&[]);
    let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
    let plane = planes.open(&project.root);
    let said = tauri::async_runtime::block_on(hand(&planes, &plane, ConfirmList::default()));
    assert_eq!(said, Err(super::NO_SWEEPER.to_owned()));
}

#[cfg(unix)]
mod clearing;

#[cfg(unix)]
mod carried_out {
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, PoisonError};

    use purlis_core::forge::budget::{Time as _, VirtualClock};
    use purlis_core::reposmodel::changed::ActOutcome;
    use purlis_core::sweep::Limits;

    use super::hand;
    use crate::planes::{Held, PlaneId, Planes};
    use crate::reposevents::Acted;
    use crate::reposmodel::tests as model;

    /// Every act's result sent, with the window it was for.
    type Told = Arc<Mutex<Vec<Acted>>>;

    /// `project`, held on `clock` with its state followed, its acts' results kept in `told`.
    fn a_sweeping(
        project: &model::Project,
        clock: &Arc<VirtualClock>,
        told: &Told,
    ) -> (Planes, PlaneId, Arc<Held>) {
        let keep = Arc::clone(told);
        let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
            .telling_sweeper(crate::sweeper::counted_telling(
                Arc::clone(clock) as _,
                model::a_scope(),
                purlis_core::appstate::made(&project.root).expect("its app state"),
                Some(Arc::new(model::Nobody)),
                Arc::new(move |_, _, acts: &[Acted]| {
                    keep.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend(acts.iter().cloned());
                }),
            ));
        let plane = planes.open(&project.root);
        let held = planes.held(&plane).expect("held");
        held.arrival_followed().store(true, Ordering::SeqCst);
        // The open sweep's listing and its answers are heard.
        held.with_repos_events(|events| events.until_told(2))
            .expect("the model follows");
        (planes, plane, held)
    }

    #[test]
    fn a_yes_removes_the_folder_and_tells_only_the_window_that_asked() {
        let project = model::a_project_of(&[("api", &["done"])]);
        let (clock, told) = (model::a_clock(), Told::default());
        let (planes, plane, held) = a_sweeping(&project, &clock, &told);
        let folder = purlis_core::worktree::list(&project.root, "alpha", "api")
            .expect("listed")
            .into_iter()
            .find(|found| found.piece == "done")
            .expect("the folder")
            .path;
        let app = model::an_app(planes);
        let id = model::id_of("api", "done");
        let list = model::folders_preview(&app, &plane, std::slice::from_ref(&id));
        assert_eq!(list.goes.len(), 1, "{list:#?}");

        let planes = tauri::Manager::state::<Planes>(&app);
        let taken = tauri::async_runtime::block_on(hand(&planes, &plane, list)).expect("taken up");
        held.with_repos_events(|events| {
            events.until_acted();
            // Past every window under way, so the event that carries the result goes out.
            let window = Limits::default().coalesce_measuring.as_millis();
            clock.advance(u64::try_from(window).expect("ms"));
            events.until_caught_up(clock.monotonic());
            events.until_idle();
        })
        .expect("the model follows");

        let told = told.lock().unwrap_or_else(PoisonError::into_inner);
        let [(window, result)] = &told[..] else {
            panic!("one act came to a result: {told:#?}");
        };
        assert_eq!(window, crate::windows::MAIN);
        assert_eq!(result.id, taken.id, "by the id it was answered with");
        let ActOutcome::Applied(applied) = &result.outcome else {
            panic!("carried out: {result:#?}");
        };
        let [gone] = &applied.removed[..] else {
            panic!("one row went: {applied:#?}");
        };
        assert_eq!((&*gone.workspace, &gone.id), ("alpha", &id));
        assert_eq!(applied.lines.len(), 1, "one Removed line: {applied:#?}");
        assert!(!folder.exists(), "the folder is gone from its place");
        drop(project.dir);
    }

    /// Every event sent, in order.
    type Events = Arc<Mutex<Vec<purlis_core::reposmodel::changed::ReposModelChanged>>>;

    #[test]
    fn the_event_for_a_removed_row_names_its_removed_id() {
        // R-086: one event says the row went and which Removed line it became, and carries it.
        let project = model::a_project_of(&[("api", &["done"])]);
        let (clock, events) = (model::a_clock(), Events::default());
        let keep = Arc::clone(&events);
        let planes = Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
            .telling_sweeper(crate::sweeper::counted_telling(
                Arc::clone(&clock) as _,
                model::a_scope(),
                purlis_core::appstate::made(&project.root).expect("its app state"),
                Some(Arc::new(model::Nobody)),
                Arc::new(move |_, event, _: &[Acted]| {
                    keep.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(event.clone());
                }),
            ));
        let plane = planes.open(&project.root);
        let held = planes.held(&plane).expect("held");
        held.arrival_followed().store(true, Ordering::SeqCst);
        // Past every window under way, so what was told goes out.
        let window_passes = |events: &crate::reposevents::Emitter| {
            let window = Limits::default().coalesce_measuring.as_millis();
            clock.advance(u64::try_from(window).expect("ms"));
            events.until_caught_up(clock.monotonic());
            events.until_idle();
        };
        // The window has the row before it goes.
        held.with_repos_events(|events| {
            events.until_told(2);
            window_passes(events);
        })
        .expect("the model follows");
        let app = model::an_app(planes);
        let id = model::id_of("api", "done");
        let list = model::folders_preview(&app, &plane, std::slice::from_ref(&id));

        let planes = tauri::Manager::state::<Planes>(&app);
        tauri::async_runtime::block_on(hand(&planes, &plane, list)).expect("taken up");
        held.with_repos_events(|events| {
            events.until_acted();
            window_passes(events);
        })
        .expect("the model follows");

        let events = events.lock().unwrap_or_else(PoisonError::into_inner);
        let gone: Vec<_> = events
            .iter()
            .filter(|event| event.rows_gone.iter().any(|row| row.id == id))
            .collect();
        let [event] = &gone[..] else {
            panic!("one event says it went: {events:#?}");
        };
        let [line] = &event.removed_upserted[..] else {
            panic!("and carries its line: {event:#?}");
        };
        assert_eq!(event.rows_gone[0].removed.as_ref(), Some(&line.id));
        assert_eq!(line.branch_name, "done");
        assert_eq!(line.why, purlis_core::sweep::RemovedWhy::YouRemoved);
        assert!(line.why_said.starts_with("You removed it"), "{line:#?}");
        assert_eq!(
            line.restore,
            purlis_core::reposmodel::RemovedRestore::Can,
            "its branch was kept"
        );
        assert!(line.last_commit.is_some(), "filled: {line:#?}");
        drop(project.dir);
    }
}
