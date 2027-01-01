// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_session_protocol::session::Holder;

use super::*;

const GB: u64 = 1_000_000_000;

/// What a runner says of a disk of 387 GB with `free` GB free.
fn says(free: u64, holders: Option<&[(HolderKind, u64)]>) -> RunnersPart {
    RunnersPart::Said(DiskHeld {
        free: Some(free * GB),
        size: Some(387 * GB),
        holders: holders.map(|all| {
            all.iter()
                .map(|(kind, gb)| Holder {
                    kind: *kind,
                    bytes: gb * GB,
                })
                .collect()
        }),
    })
}

const HOLDS: [(HolderKind, u64); 5] = [
    (HolderKind::BranchFolders, 200),
    (HolderKind::BuildOutputs, 168),
    (HolderKind::Caches, 12),
    (HolderKind::Repositories, 20),
    (HolderKind::Profiles, 0),
];

fn engine(older: u64, images: u64) -> EnginesPart {
    EnginesPart::Read {
        older: Some(older * GB),
        images: Some(images * GB),
    }
}

fn reading(runner: RunnersPart, engine: EnginesPart) -> Reading {
    Reading {
        disk: "engine-1".to_owned(),
        runner,
        engine,
        at: 1_000,
    }
}

fn of(runner: RunnersPart, engine: EnginesPart) -> Disks {
    let mut disks = Disks::default();
    disks.read("builds", reading(runner, engine));
    disks
}

fn rows(disks: &Disks) -> Vec<(String, String)> {
    let shown = disks.shown("builds").unwrap();
    shown
        .rows
        .into_iter()
        .map(|row| (row.label, row.said))
        .collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(label, said)| ((*label).to_owned(), (*said).to_owned()))
        .collect()
}

fn free(disks: &Disks) -> String {
    disks.shown("builds").unwrap().free
}

fn low(disks: &Disks) -> Vec<String> {
    disks.low(&[]).into_iter().map(|one| one.said).collect()
}

#[test]
fn a_pools_disk_says_what_is_free_of_how_much_and_what_holds_it_the_largest_first() {
    let disks = of(says(210, Some(&HOLDS)), engine(40, 4));
    assert_eq!(free(&disks), "210 GB of 387 GB");
    // Build outputs are in the branch folders, and are said once.
    assert_eq!(
        rows(&disks),
        pairs(&[
            ("Build outputs", "168 GB"),
            ("Older runners", "40 GB"),
            ("Branch folders", "32 GB"),
            ("Repositories", "20 GB"),
            ("Caches", "12 GB"),
            ("Runner images", "4 GB"),
        ])
    );
    assert_eq!(disks.shown("builds").unwrap().why, None);
    assert_eq!(low(&disks), Vec::<String>::new());
}

#[test]
fn a_part_that_is_not_read_says_not_read_and_never_nothing() {
    let some = [(HolderKind::BranchFolders, 200), (HolderKind::Caches, 12)];
    let engine = EnginesPart::Read {
        older: None,
        images: Some(4 * GB),
    };
    assert_eq!(
        rows(&of(says(210, Some(&some)), engine)),
        pairs(&[
            ("Branch folders, with their build outputs", "200 GB"),
            ("Caches", "12 GB"),
            ("Runner images", "4 GB"),
            ("Build outputs", "not read"),
            ("Repositories", "not read"),
            ("Conversations and sign-ins", "not read"),
            ("Older runners", "not read"),
        ])
    );
}

#[test]
fn free_space_that_is_not_read_says_so_and_is_no_low_disk() {
    let nothing = RunnersPart::Said(DiskHeld::default());
    let disks = of(nothing, engine(40, 4));
    assert_eq!(free(&disks), "not read");
    assert_eq!(low(&disks), Vec::<String>::new());
}

#[test]
fn a_kind_the_runner_still_measures_says_so_and_keeps_what_was_measured_before() {
    let mut disks = of(says(210, None), engine(0, 4));
    assert_eq!(
        rows(&disks),
        pairs(&[
            ("Runner images", "4 GB"),
            ("Build outputs", "being measured"),
            ("Branch folders", "being measured"),
            ("Caches", "being measured"),
        ])
    );
    disks.read("builds", reading(says(210, Some(&HOLDS)), engine(0, 4)));
    let measured = rows(&disks);
    disks.read("builds", reading(says(205, None), engine(0, 4)));
    assert_eq!(rows(&disks), measured);
    assert_eq!(free(&disks), "205 GB of 387 GB");
}

#[test]
fn a_pool_that_is_not_linked_says_what_the_engine_knows_and_not_read_for_the_rest() {
    let disks = of(RunnersPart::NotLinked, engine(40, 4));
    assert_eq!(free(&disks), "not read");
    assert_eq!(
        rows(&disks),
        pairs(&[
            ("Older runners", "40 GB"),
            ("Runner images", "4 GB"),
            ("Build outputs", "not read"),
            ("Branch folders", "not read"),
            ("Caches", "not read"),
        ])
    );
    let shown = disks.shown("builds").unwrap();
    assert_eq!(
        shown.why.as_deref(),
        Some("purlis has no link to this runner now.")
    );
    assert_eq!(shown.at, None, "nothing of its runner was read");
}

#[test]
fn a_pool_whose_link_went_keeps_what_its_runner_said_last_and_says_when() {
    let mut disks = of(says(21, Some(&HOLDS)), engine(40, 4));
    let was = (rows(&disks), free(&disks), low(&disks));
    assert_eq!(disks.low(&[])[0].at, None, "it was read just now");
    disks.read(
        "builds",
        Reading {
            at: 9_000,
            ..reading(RunnersPart::NotLinked, EnginesPart::NotRead)
        },
    );
    assert_eq!((rows(&disks), free(&disks), low(&disks)), was);
    let shown = disks.shown("builds").unwrap();
    assert_eq!(shown.at, Some(1_000));
    assert_eq!(
        shown.why.as_deref(),
        Some("purlis has no link to this runner now.")
    );
    assert_eq!(
        disks.low(&[])[0].at,
        Some(1_000),
        "the Notice says when it was read"
    );
    // Linked again, it says what is so now.
    disks.read(
        "builds",
        Reading {
            at: 9_600,
            ..reading(says(210, Some(&HOLDS)), engine(0, 4))
        },
    );
    assert!(low(&disks).is_empty());
    assert_eq!(disks.shown("builds").unwrap().why, None);
}

#[test]
fn a_kind_that_was_not_measured_again_keeps_its_older_number_with_its_time() {
    let mut disks = of(says(210, Some(&HOLDS)), engine(40, 4));
    let some = [
        (HolderKind::BranchFolders, 150),
        (HolderKind::BuildOutputs, 100),
        (HolderKind::Repositories, 20),
        (HolderKind::Profiles, 0),
    ];
    let engine = EnginesPart::Read {
        older: None,
        images: Some(5 * GB),
    };
    disks.read(
        "builds",
        Reading {
            at: 1_600,
            ..reading(says(209, Some(&some)), engine)
        },
    );
    let rows: Vec<(String, String, Option<u64>)> = disks
        .shown("builds")
        .unwrap()
        .rows
        .into_iter()
        .map(|row| (row.label, row.said, row.at))
        .collect();
    let row = |label: &str, said: &str, at| (label.to_owned(), said.to_owned(), at);
    assert_eq!(
        rows,
        [
            row("Build outputs", "100 GB", None),
            row("Branch folders", "50 GB", None),
            row("Older runners", "40 GB", Some(1_000)),
            row("Repositories", "20 GB", None),
            row("Caches", "12 GB", Some(1_000)),
            row("Runner images", "5 GB", None),
        ]
    );
}

fn branch_folders(disks: &Disks) -> Option<String> {
    rows(disks)
        .into_iter()
        .find(|(label, _)| label == "Branch folders")
        .map(|(_, said)| said)
}

#[test]
fn branch_folders_smaller_than_their_build_outputs_are_being_measured() {
    let odd = [
        (HolderKind::BranchFolders, 90),
        (HolderKind::BuildOutputs, 100),
    ];
    let disks = of(says(210, Some(&odd)), engine(0, 0));
    assert_eq!(branch_folders(&disks).as_deref(), Some("being measured"));
}

/// The folders were measured again, and their outputs were not.
#[test]
fn branch_folders_are_being_measured_until_one_reading_has_their_build_outputs_too() {
    let mut disks = of(says(210, Some(&HOLDS)), engine(0, 0));
    disks.read(
        "builds",
        Reading {
            at: 1_600,
            ..reading(
                says(210, Some(&[(HolderKind::BranchFolders, 170)])),
                engine(0, 0),
            )
        },
    );
    assert_eq!(branch_folders(&disks).as_deref(), Some("being measured"));
    disks.read(
        "builds",
        Reading {
            at: 2_200,
            ..reading(says(210, Some(&HOLDS)), engine(0, 0))
        },
    );
    assert_eq!(branch_folders(&disks).as_deref(), Some("32 GB"));
}

#[test]
fn an_older_runner_is_not_said_to_hold_nothing_nor_to_clear_itself() {
    let disks = of(RunnersPart::OlderVersion, engine(40, 4));
    assert_eq!(free(&disks), "not read");
    assert_eq!(
        disks.shown("builds").unwrap().why.as_deref(),
        Some("this runner's version does not say what holds its disk.")
    );
}

#[test]
fn a_cluster_pool_reads_no_engine_and_a_machine_without_docker_has_no_images() {
    let labels = |disks: &Disks| -> Vec<String> {
        rows(disks)
            .into_iter()
            .filter(|(_, said)| said == NOT_READ)
            .map(|(label, _)| label)
            .collect()
    };
    let cluster = of(says(210, Some(&HOLDS)), EnginesPart::NotRead);
    assert_eq!(labels(&cluster), ["Older runners", "Runner images"]);
    let native = of(says(210, Some(&HOLDS)), EnginesPart::NoEngine);
    assert_eq!(labels(&native), Vec::<String>::new());
}

#[test]
fn a_low_disk_says_what_is_free_and_names_the_largest_holder_with_its_way_out() {
    let disks = of(says(21, Some(&HOLDS)), engine(180, 4));
    let low = disks.low(&[]);
    assert_eq!(low.len(), 1);
    assert_eq!(
        low[0].said,
        "Disk is low on builds: 21 GB free. Older runners hold 180 GB."
    );
    assert_eq!(low[0].shows, Shows::OlderRunners);
    assert!(!low[0].almost_full);
    assert_eq!(free(&disks), "21 GB of 387 GB, low");

    let disks = of(says(3, Some(&HOLDS)), engine(40, 4));
    let low = disks.low(&[]);
    assert_eq!(
        low[0].said,
        "Disk is almost full on builds: 3 GB free. Build outputs hold 168 GB."
    );
    assert_eq!(low[0].shows, Shows::Pool);
    assert!(low[0].almost_full);
    assert_eq!(free(&disks), "3 GB of 387 GB, almost full");
}

#[test]
fn a_low_disk_with_no_size_known_says_only_what_is_free() {
    let disks = of(says(21, None), EnginesPart::NotRead);
    assert_eq!(low(&disks), ["Disk is low on builds: 21 GB free."]);
}

#[test]
fn a_pool_with_no_room_is_told_of_once_by_the_more_serious_notice() {
    let disks = of(says(3, Some(&HOLDS)), engine(40, 4));
    assert!(disks.low(&["builds".to_owned()]).is_empty());
    assert_eq!(disks.low(&["nightly".to_owned()]).len(), 1);
}

#[test]
fn pools_on_one_engine_share_one_disk_and_one_notice() {
    let mut disks = of(says(21, Some(&HOLDS)), engine(40, 4));
    disks.read("nightly", reading(says(21, None), engine(250, 4)));
    let low = disks.low(&[]);
    assert_eq!(low.len(), 1);
    assert_eq!(low[0].pools, ["builds", "nightly"]);
    assert_eq!(
        low[0].said,
        "Disk is low on builds and nightly: 21 GB free. Older runners hold 250 GB."
    );
    assert_eq!(low[0].pool, "nightly", "its way out goes where they are");
    assert!(
        disks.low(&["nightly".to_owned()]).is_empty(),
        "it is the same disk"
    );
    disks.read(
        "far",
        Reading {
            disk: "engine-2".to_owned(),
            ..reading(says(21, None), engine(0, 0))
        },
    );
    assert_eq!(disks.low(&[]).len(), 2);
}

#[test]
fn one_put_away_is_back_only_once_the_disk_falls_a_further_step_or_to_the_floor() {
    let mut disks = of(says(40, Some(&HOLDS)), engine(40, 4));
    let mut fall = |free: u64| {
        disks.read("builds", reading(says(free, Some(&HOLDS)), engine(40, 4)));
        disks.low(&[]).first().map(|one| one.fall)
    };
    // The step of a disk this large is 5 GB, its floor 15 GB, and it is low under 50.
    let first = fall(40);
    assert!(first.is_some());
    assert_eq!(fall(37), first);
    let further = fall(35);
    assert_ne!(further, first);
    assert_eq!(fall(38), further, "it moves about, and is not told again");
    let floor = fall(14);
    assert_ne!(floor, further);
    // It is low until it has a step more than the threshold.
    assert_eq!(fall(52), floor);
    assert_eq!(fall(56), None);
    assert_ne!(fall(40), first, "a later fall is another");
}

#[test]
fn a_pool_that_is_gone_is_forgotten() {
    let mut disks = of(says(3, Some(&HOLDS)), engine(40, 4));
    disks.keep_only(&["nightly".to_owned()]);
    assert_eq!(disks.shown("builds"), None);
    assert!(disks.low(&[]).is_empty());
}

#[test]
fn a_low_disk_says_when_it_was_read_once_no_runner_on_it_is_linked() {
    let mut disks = of(says(21, Some(&HOLDS)), engine(40, 4));
    let unlinked = Reading {
        at: 9_000,
        ..reading(RunnersPart::NotLinked, EnginesPart::NotRead)
    };
    disks.read("builds", unlinked);
    assert_eq!(disks.low(&[])[0].at, Some(1_000));
}

#[test]
fn a_disk_that_one_of_its_pools_had_no_room_on_has_no_notice_of_any_of_them() {
    let mut disks = of(says(21, Some(&HOLDS)), engine(40, 4));
    disks.read("nightly", reading(says(21, None), engine(40, 4)));
    assert!(disks.low(&["nightly".to_owned()]).is_empty());
}

/// Which fall the disk is in once each of `frees` GB was read, one after the other.
fn falls(frees: &[u64]) -> Vec<Option<u32>> {
    let mut disks = Disks::default();
    frees
        .iter()
        .map(|free| {
            disks.read("builds", reading(says(*free, None), engine(0, 0)));
            disks.low(&[]).first().map(|one| one.fall)
        })
        .collect()
}

/// The floor of a disk this large is 15 GB, and its step 5.
#[test]
fn the_floor_is_a_new_fall_though_it_is_less_than_a_step_away() {
    let falls = falls(&[17, 14]);
    assert_ne!(falls[0], falls[1]);
}

#[test]
fn a_disk_that_moves_about_the_floor_is_told_of_once() {
    let falls = falls(&[14, 16, 14]);
    assert!(falls[0].is_some());
    assert_eq!(falls, [falls[0]; 3]);
}
