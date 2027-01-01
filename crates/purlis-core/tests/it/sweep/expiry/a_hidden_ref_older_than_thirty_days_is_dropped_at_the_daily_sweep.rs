// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-166: hidden-ref expiry lists the refs themselves** (design §3.6, D10.4, D25.2): one older
//! than 30 days goes at the day's first run with no Removed line naming it, on a day nothing was
//! removed; a younger one stays; and no ref but a removal's own is ever touched.

use purlis_core::sweep::{Place, PlaceRoot, Records as _, SetAsideWhy, Step, Trigger};

use super::{Bench, DAY, START, marked, time};

#[test]
fn a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep() {
    purlis_core::unsteered!();
    for trigger in [Trigger::Timer, Trigger::ProjectOpened] {
        let mut b = Bench::new(trigger);
        b.settled();
        let next = b.wall() + DAY;
        let old = b.hidden(next - 31 * DAY, 1);
        let young = b.hidden(next - 29 * DAY, 2);
        let old_id = ulid::Ulid::from_parts(START - 300 * DAY, 3);
        let others = [
            format!("refs/purlis/other/{old_id}"),
            format!("refs/purlis/removed/{}", old_id.to_string().to_lowercase()),
            format!("refs/purlis/removed/{old_id}.kept"),
            format!("refs/purlis/removed/kept/{old_id}"),
            format!("refs/heads/{old_id}"),
            format!("refs/tags/{old_id}"),
        ];
        for other in &others {
            b.points(other);
        }
        // A ref that only points at another is none purlis wrote.
        let link = format!(
            "refs/purlis/removed/{}",
            ulid::Ulid::from_parts(START - 300 * DAY, 4)
        );
        super::git(&b.f.clone, &["symbolic-ref", &link, "refs/heads/main"]);

        b.run_after(DAY);

        assert!(!b.has(&old), "{trigger:?}: 31 days old");
        assert!(b.has(&young), "{trigger:?}: 29 days old");
        for other in others.iter().chain([&link]) {
            assert!(b.has(other), "{trigger:?}: {other} is no hidden ref");
        }
        assert!(b.has("refs/heads/main"));
        assert!(
            !b.state.join("removed-folders").exists(),
            "nothing was removed, and no line names it"
        );
    }
}

/// A removal set aside whose folder is still there keeps its ref: the folder's commits may be
/// nowhere else. With the folder gone, the ref goes by its age.
#[test]
fn a_hidden_ref_of_a_removal_set_aside_stays_while_its_folder_does() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let born = START - 40 * DAY;
    let mark = super::mark(&b.f.ws, "done", born, 1);
    let held = b.hidden(born, 1);
    let place = format!("trash/{}/done", mark.id);
    let entry = b.state.join(&place);
    purlis_same_user::PrivateDirectory::open(&entry).unwrap();
    let records = b.records();
    for step in [
        marked(&mark),
        Step::Removed {
            ts: time(born).to_string(),
        },
        Step::SetAside {
            ts: time(born).to_string(),
            at: Place {
                at: PlaceRoot::State,
                path: place,
            },
            why: SetAsideWhy::ChangedAfterRemoval,
        },
    ] {
        records.step(&mark, step).unwrap();
    }
    b.run_after(DAY);
    assert!(b.has(&held), "its folder is there");
    // The folder that holds it renamed: where it is cannot be told, by recovery or by the expiry.
    let (holds, away) = (entry.parent().unwrap(), b.state.join("trash/away"));
    std::fs::rename(holds, &away).unwrap();
    b.run_after(DAY);
    assert!(b.has(&held), "its folder may be there");
    assert!(records.file_of(mark.id).is_file(), "and its mark stays");
    std::fs::rename(&away, holds).unwrap();
    std::fs::remove_dir_all(entry).unwrap();
    b.run_after(DAY);
    assert!(!b.has(&held), "its folder is gone");
}

/// A removal still under way keeps its ref: its folder may yet be put back, its branch already
/// deleted. Once the removal has ended, the ref goes by its age.
#[test]
fn a_hidden_ref_of_a_removal_still_under_way_stays() {
    purlis_core::unsteered!();
    let mut b = Bench::new(Trigger::ProjectOpened);
    b.settled();
    let born = START - 40 * DAY;
    let mark = super::mark(&b.f.ws, "done", born, 1);
    let held = b.hidden(born, 1);
    let records = b.records();
    records.step(&mark, marked(&mark)).unwrap();
    records
        .step(
            &mark,
            Step::GitRemoving {
                ts: time(born).to_string(),
            },
        )
        .unwrap();
    b.expire_after(DAY);
    assert!(b.has(&held), "the removal has not ended");
    records
        .step(
            &mark,
            Step::Deleted {
                ts: time(b.wall()).to_string(),
                bytes: 1,
            },
        )
        .unwrap();
    b.expire_after(DAY);
    assert!(!b.has(&held), "it has");
}

#[test]
fn broken_ref_for_ever_a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep() {
    purlis_core::sweep::broken::now("ref for ever");
    a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep();
}

#[test]
fn broken_ref_early_a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep() {
    purlis_core::sweep::broken::now("ref early");
    a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep();
}

#[test]
fn broken_link_a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep() {
    purlis_core::sweep::broken::now("link");
    a_hidden_ref_older_than_thirty_days_is_dropped_at_the_daily_sweep();
}

#[test]
fn broken_not_ended_a_hidden_ref_of_a_removal_set_aside_stays_while_its_folder_does() {
    purlis_core::sweep::broken::now("not ended");
    a_hidden_ref_of_a_removal_set_aside_stays_while_its_folder_does();
}

#[test]
fn broken_not_found_is_gone_a_hidden_ref_of_a_removal_set_aside_stays_while_its_folder_does() {
    purlis_core::sweep::broken::now("not found is gone");
    a_hidden_ref_of_a_removal_set_aside_stays_while_its_folder_does();
}

#[test]
fn broken_not_ended_a_hidden_ref_of_a_removal_still_under_way_stays() {
    purlis_core::sweep::broken::now("not ended");
    a_hidden_ref_of_a_removal_still_under_way_stays();
}
