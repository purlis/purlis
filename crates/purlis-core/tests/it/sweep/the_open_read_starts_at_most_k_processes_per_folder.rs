// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The open read's ceiling `k`** (R-626, design §12, §8.2): `sweep::run` in `Mode::Propose`,
//! on the test's thread inside one counted scope, over the 168-folder fixture in two repos
//! (R-569), with a forge that asks nothing. The process starts per folder, the two
//! `worktree list` starts aside, are exactly [`K`], which is defined once, in core
//! ([`purlis_core::sweep::OPEN_READ_K`]): phase 2's M5 and phase 3's B5 lower it, and never raise
//! it.

use purlis_core::forklock::counting;

use super::super::support;
use super::{another_clone, cut, proposed};

/// **`k`**: the processes the open read starts per folder, measured on this fixture by the
/// run of 2026-11-30 (V1.2, #8129): 34. Lowered to 23 by D2 (#8162, 2026-12-01): a folder's
/// reading takes its ignored paths from its one `at_risk`, where it read a second.
const K: usize = purlis_core::sweep::OPEN_READ_K;

/// The fixture's folders: 168, as the smart-ide case holds, in two repos.
const FOLDERS: usize = 168;

#[test]
fn the_open_read_starts_at_most_k_processes_per_folder() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    another_clone(&f, "alpha", "site");
    for n in 0..FOLDERS {
        let repo = if n % 2 == 0 { "api" } else { "site" };
        cut(
            &f.plane,
            "alpha",
            repo,
            &format!("a-long-lane-name-for-the-repos-view-effort-{n}"),
        );
    }
    // The site's objects packed, as git gc leaves a clone: its folders' commits are read from
    // its pack store, opened once for the clone (#8995).
    let site = purlis_core::worktree::clone_folder(&f.plane, "alpha", "site").unwrap();
    support::git(&site, &["repack", "-a", "-d", "-q"]);
    support::git(&site, &["prune-packed"]);

    let (swept, tally) = counting::counted(|| proposed(&f.plane, &["alpha"]));

    assert_eq!(swept.proposed.len(), FOLDERS, "{:?}", swept.kept);
    let lists = tally
        .programs
        .iter()
        .filter(|program| program.contains("worktree list"))
        .count();
    assert_eq!(lists, 2, "the positive control: each repo is listed, once");
    // The listing's own starts aside: each repo's `worktree list` and the clone checks it runs.
    let (_, listing) = counting::counted(|| purlis_core::finished::folders(&f.plane, "alpha"));
    assert!(listing.started >= lists && tally.started >= listing.started);
    let per_folder = tally.started - listing.started;
    assert_eq!(
        per_folder,
        K * FOLDERS,
        "the open read starts {} processes per folder ({} in all), and k is {K}: lower K when \
         a change lowers it, never raise it",
        per_folder as f64 / FOLDERS as f64,
        per_folder
    );
    // Each folder's last commit (#8995) starts nothing, so `k` holds it: it is read from the
    // clone's files. Half the folders' commits are loose, half packed, and the packed clone's
    // store is opened once.
    assert_eq!(
        tally.git_file_reads,
        LOOSE_READS * FOLDERS / 2 + PACKED_READS * FOLDERS / 2 + 1 + CONFIG_READS,
        "the open read reads {} of git's files per folder for its last commit",
        tally.git_file_reads as f64 / FOLDERS as f64,
    );
}

/// **The files of git's read for a folder's last commit, loose** (#8995, R-279): its branch's
/// loose ref and its commit's loose object, with no process.
const LOOSE_READS: usize = 2;

/// **The reads of a clone's `config`, for its object format** (#9071): one per clone, the
/// fixture's two.
const CONFIG_READS: usize = 2;

/// **The reads for a folder's last commit, packed** (#8995): its branch's loose ref, its loose
/// object looked for, and its object read from the clone's store; the store's one opening
/// is the clone's, counted once.
const PACKED_READS: usize = 3;

/// **`k` for a folder kept before its files are read** (D28.17 as amended by instruction 151):
/// git's lock, a task still running in it, or a holder not known keeps it before
/// `finished::own`, and the open read still reads its one `status --ignored` for the measure.
/// Measured on this fixture by the run of 2026-12-01 (D2, #8162): 11, the 8 such a folder
/// started before and the reading's 3 (the clone's check, its config, the one `status`).
const K_KEPT_EARLY: usize = 11;

/// The folders of each early-kept kind.
const EACH: usize = 4;

#[test]
fn the_open_read_starts_at_most_k_processes_per_folder_kept_early() {
    use purlis_core::dispatchplace::OpenChats;
    use purlis_core::dispatchrecord::{
        self, Asker, ChatRef, Mode, Opening, Place, Worker, Worktree,
    };
    use purlis_core::sweep::{Counting, Scope};

    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let mut locked = Vec::new();
    for n in 0..EACH {
        let piece = format!("locked-{n}");
        let at = cut(&f.plane, "alpha", "api", &piece);
        support::git(&f.clone, &["worktree", "lock", at.to_str().unwrap()]);
        locked.push(piece);
    }
    let chat = |id: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".to_owned(),
        persona: None,
    };
    let now = "2026-12-01T10:00:00Z".parse().unwrap();
    for n in 0..EACH {
        let piece = format!("running-{n}");
        cut(&f.plane, "alpha", "api", &piece);
        dispatchrecord::open(
            &f.plane,
            Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: chat("asker"),
                    workspace: Some("alpha".to_owned()),
                    ..Asker::default()
                },
                persona: None,
                worker: Worker {
                    chat: chat(&format!("worker-{n}")),
                    ..Worker::default()
                },
                task: None,
                place: Place {
                    workspace: Some("alpha".to_owned()),
                    folder: None,
                    worktree: Some(Worktree {
                        repo: "api".to_owned(),
                        piece: piece.clone(),
                        branch: Some(piece.clone()),
                        there_before: false,
                        removed: None,
                        kept: Vec::new(),
                        rest: Default::default(),
                    }),
                    rest: Default::default(),
                },
                brief: "do it".to_owned(),
                report_owed: true,
            },
            now,
        )
        .unwrap();
    }
    let records = Counting::default();
    let every = || Scope::Every {
        ws: vec!["alpha".to_owned()],
    };
    let (listing, listed) = counting::counted(|| purlis_core::finished::folders(&f.plane, "alpha"));
    assert!(listing.is_ok());

    let ((swept, _), tally) = counting::counted(|| {
        super::swept_with(
            &f.plane,
            every(),
            purlis_core::sweep::Mode::Propose,
            &records,
            &OpenChats::nobody,
        )
    });
    assert_eq!(
        swept.proposed,
        Vec::new(),
        "every folder is kept: {:?}",
        swept.kept
    );
    assert_eq!(swept.kept.len(), 2 * EACH);
    assert_eq!(
        swept.ignored.len(),
        2 * EACH,
        "each carries its reading for the measure"
    );
    let per_folder = tally.started - listed.started;

    // A holder not known keeps every folder before its files are read (D28.14).
    let unknown = || OpenChats {
        live: None,
        unknown: true,
        ..OpenChats::nobody()
    };
    let ((swept, _), unknown_tally) = counting::counted(|| {
        super::swept_with(
            &f.plane,
            every(),
            purlis_core::sweep::Mode::Propose,
            &records,
            &unknown,
        )
    });
    assert_eq!(swept.kept.len(), 2 * EACH, "every folder is kept");
    assert_eq!(swept.ignored.len(), 2 * EACH);
    let unknown_per_folder = unknown_tally.started - listed.started;

    assert_eq!(
        per_folder,
        K_KEPT_EARLY * 2 * EACH,
        "a folder kept early starts {} processes ({per_folder} in all), and its k is \
         {K_KEPT_EARLY}: lower it when a change lowers it, never raise it",
        per_folder as f64 / (2 * EACH) as f64,
    );
    assert_eq!(unknown_per_folder, K_KEPT_EARLY * 2 * EACH);

    // A chat's stand in each folder: held by it, and still kept before its files are read
    // (its lock, its running task), with its one reading for the measure.
    let folders: Vec<std::path::PathBuf> = locked
        .iter()
        .chain(
            &(0..EACH)
                .map(|n| format!("running-{n}"))
                .collect::<Vec<_>>(),
        )
        .map(|piece| purlis_core::worktree::path_for(&f.plane, "alpha", "api", piece).unwrap())
        .collect();
    let standing = || OpenChats {
        stand_at: folders.clone(),
        ..OpenChats::nobody()
    };
    let ((swept, _), stand_tally) = counting::counted(|| {
        super::swept_with(
            &f.plane,
            every(),
            purlis_core::sweep::Mode::Propose,
            &records,
            &standing,
        )
    });
    assert_eq!(swept.kept.len(), 2 * EACH, "every folder is kept");
    assert_eq!(swept.ignored.len(), 2 * EACH, "each carries its reading");
    assert_eq!(
        stand_tally.started - listed.started,
        K_KEPT_EARLY * 2 * EACH,
        "a stand-held folder kept early"
    );
}
