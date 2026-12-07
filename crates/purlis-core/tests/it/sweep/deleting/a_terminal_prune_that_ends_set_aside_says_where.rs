// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-628's terminal line, and #9065's item 3** (A4.2b, #8160): the person's terminal prune
//! waits for its deleting child. Where the child sets the entry aside (it changed after it was
//! removed), the prune says the set-aside sentence with where it is, as the window's notice
//! does, word for word. Where the child refuses the mark, the prune does not say the app deletes
//! it when it next opens, which would not be true: it says purlis cannot delete it, and that
//! `purlis doctor` lists it.

use jiff::Timestamp;
use purlis_core::background::Platform;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::pieces::Who;
use purlis_core::prune::{self, Asked, Asker};
use purlis_core::sweep::child::{DONE, REFUSED};
use purlis_core::sweep::here::Foreground;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::queue::Queue;
use purlis_core::sweep::{
    Folder, FullVolume, Limits, Mark, Place, PlaceRoot, Records, SetAsideWhy, Step,
};

use super::super::super::support::{self, Fixture};
use super::Spy;

fn at() -> Timestamp {
    Timestamp::from_second(1_764_000_000).unwrap()
}

/// The person's terminal prune of `f`'s workspace, keeping branches and waiting, its entries
/// handed to `foreground`; what it said, without the marks.
fn pruned(f: &Fixture, foreground: &Foreground<'_>) -> Vec<String> {
    let records = prune::records_for(&f.plane, false, false, at()).unwrap();
    let who = Who::here(None, None, None);
    let mut said = Vec::new();
    prune::prune_with(
        &Asked {
            ws: &f.ws,
            repo: None,
            dry_run: false,
            keep_branches: true,
            no_wait: false,
            forge: purlis_core::finished::merged::Forge::none(),
            records: &*records,
            open: &prune::by_a_terminal,
        },
        &Asker {
            who: &who,
            live: None,
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        at(),
        foreground,
        &mut |line| {
            let line = line.to_string();
            said.push(
                line.trim_start_matches("• ")
                    .trim_start_matches("! ")
                    .to_owned(),
            );
        },
    );
    said
}

#[test]
fn a_terminal_prune_that_ends_set_aside_says_where() {
    purlis_core::unsteered!();
    if !purlis_core::sweep::here::removes_through_the_trash() {
        return;
    }
    let f = support::plane_with_clone("api");
    super::super::cut(&f.plane, &f.ws, &f.repo, "aside");
    let exe = std::env::current_exe().unwrap();
    let limits = Limits::default();
    let room = FullVolume::new();
    let state = purlis_core::appstate::made(&f.plane).expect("its app state");

    // The child finds the entry changed and sets it aside, as A4.1's child does, then ends DONE.
    let spy = Spy::scripted(&[(0, Some(i32::from(DONE)))]);
    let (plane, ws, repo, written) = (f.plane.clone(), f.ws.clone(), f.repo.clone(), state.clone());
    *spy.on_start.lock().unwrap() = Some(Box::new(move |id| {
        let records = StateRecords::at(&written)
            .with_project(&purlis_core::names::state(&plane))
            .with_plane(&plane);
        let mark = Mark {
            id,
            folder: Folder {
                ws: ws.clone(),
                repo: repo.clone(),
                piece: "aside".to_owned(),
            },
        };
        records
            .step(
                &mark,
                Step::SetAside {
                    ts: at().to_string(),
                    at: Place {
                        at: PlaceRoot::State,
                        path: format!("trash/{id}/aside"),
                    },
                    why: SetAsideWhy::ChangedAfterRemoval,
                },
            )
            .unwrap();
    }));
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let said = pruned(&f, &Foreground::over(q));
    let started = spy.started();
    assert_eq!(started.len(), 1, "{said:?}");
    let id = started[0].0.last().unwrap().to_string_lossy().into_owned();
    let path = state.join("trash").join(&id).join("aside");
    let line = format!(
        "api · aside: purlis kept this folder aside: files changed while it was being removed. It \
         is at `{}`.",
        path.display()
    );
    assert!(said.contains(&line), "{line}\n{said:#?}");

    // The child refuses the next one: no promise that the app deletes it.
    super::super::cut(&f.plane, &f.ws, &f.repo, "refused");
    let spy = Spy::scripted(&[(0, Some(i32::from(REFUSED)))]);
    let clock = VirtualClock::new(1_764_000_000_000, 0);
    let q = Queue::new(
        &exe,
        Platform::Linux,
        &|_| None,
        &spy,
        &room,
        &clock,
        &limits,
    );
    let said = pruned(&f, &Foreground::over(q));
    assert!(
        said.contains(
            &"1 removed folder is still in purlis's trash: purlis cannot delete it. `purlis \
              doctor` lists it."
                .to_owned()
        ),
        "{said:#?}"
    );
    assert!(
        !said.iter().any(|line| line.contains("when it next opens")),
        "{said:#?}"
    );
}
