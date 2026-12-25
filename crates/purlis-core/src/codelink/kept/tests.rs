// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each end of a kept bundle** (#9356).

use super::*;

struct Kept {
    dir: tempfile::TempDir,
    store: Store,
}

fn kept() -> Kept {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join(DIR));
    Kept { dir, store }
}

impl Kept {
    fn bundle(&self, bytes: u64) -> PathBuf {
        let path = self.dir.path().join("a.bundle");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(bytes)
            .unwrap();
        path
    }
}

fn web(project: &str) -> For<'_> {
    For {
        runner: "builds/one",
        project: Path::new(project),
        repo: "workspaces/app/web",
    }
}

fn carries(what: &str) -> Vec<String> {
    vec![what.to_owned()]
}

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

/// R-074, R-075.
#[test]
fn the_same_work_is_found_under_the_same_id_and_other_work_is_let_go() {
    let kept = kept();
    let bundle = kept.bundle(10);
    kept.store
        .keep(web("/p"), "01", &carries("a"), &bundle, at(0))
        .unwrap();

    let found = kept.store.find(web("/p"), &carries("a"), at(1));
    assert!(matches!(found, Found::Same(id, _) if id == "01"));
    assert_eq!(
        kept.store.find(web("/p"), &carries("b"), at(1)),
        Found::Stale("01".to_owned())
    );
    assert_eq!(
        kept.store.find(web("/p"), &carries("a"), at(1)),
        Found::Nothing
    );
}

/// R-074: taken or cancelled, the kept time, and the project closing.
#[test]
fn a_kept_bundle_goes_at_each_of_its_ends() {
    let kept = kept();
    let bundle = kept.bundle(10);
    let keep = |project: &str| {
        kept.store
            .keep(web(project), "01", &carries("a"), &bundle, at(0))
            .unwrap();
    };
    let held = |project: &str| {
        kept.store
            .records()
            .iter()
            .any(|(_, record)| record.project == Path::new(project))
    };

    keep("/p");
    kept.store.forget(web("/p"));
    assert!(!held("/p"));

    keep("/p");
    kept.store.sweep(at(KEPT_FOR.as_secs() - 1));
    assert!(held("/p"));
    kept.store.sweep(at(KEPT_FOR.as_secs()));
    assert!(!held("/p"));

    keep("/p");
    keep("/q");
    kept.store.forget_project(Path::new("/p"));
    assert!(!held("/p"));
    assert!(held("/q"));
}

/// R-076.
#[test]
fn kept_bundles_keep_to_the_disk_bound_oldest_first() {
    let kept = kept();
    let half = kept.bundle(MOST_BYTES / 2);
    for (when, project) in [(1, "/a"), (2, "/b"), (3, "/c")] {
        kept.store
            .keep(web(project), "01", &carries("a"), &half, at(when))
            .unwrap();
    }

    let mut held: Vec<PathBuf> = kept
        .store
        .records()
        .into_iter()
        .map(|(_, record)| record.project)
        .collect();
    held.sort();
    assert_eq!(held, [PathBuf::from("/b"), PathBuf::from("/c")]);
}

/// #10463: a bundle is kept up to the most bytes kept here and not a byte past it, and one too
/// large leaves nothing of the send before it either.
#[test]
fn a_bundle_is_kept_up_to_the_disk_bound_and_not_past_it() {
    let kept = kept();
    let keep = |store: &Store, bytes: u64| {
        let bundle = kept.bundle(bytes);
        store
            .keep(web("/p"), "01", &carries("a"), &bundle, at(0))
            .unwrap();
        store.keeps(web("/p"))
    };
    assert!(!kept.store.keeps(web("/p")), "nothing was sent");

    assert!(keep(&kept.store, 10));
    assert!(!kept.store.keeps(web("/q")), "another project's");
    assert!(!keep(&kept.store, MOST_BYTES + 1));

    let small = kept.store.clone().at_most(10);
    assert!(keep(&small, 10));
    assert!(!keep(&small, 11));
}

/// R-078: what a link that was down is told of later.
#[test]
fn a_drop_the_link_could_not_carry_is_kept_for_its_runner() {
    let kept = kept();
    kept.store.drop_later("builds/one", "01").unwrap();

    assert_eq!(kept.store.to_drop("builds/two"), Vec::<String>::new());
    assert_eq!(kept.store.to_drop("builds/one"), ["01"]);
    kept.store.sweep(at(0));
    assert_eq!(kept.store.to_drop("builds/one"), ["01"]);
    kept.store.dropped("01");
    assert_eq!(kept.store.to_drop("builds/one"), Vec::<String>::new());
}

/// R-079.
#[test]
fn every_fixed_number_of_resume_has_its_record() {
    assert_eq!(MEASURED.len(), 3);
    assert!(
        MEASURED
            .iter()
            .all(|(_, one)| !one.chosen_because.is_empty())
    );
}
