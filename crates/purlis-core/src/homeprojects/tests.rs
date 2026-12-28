// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::projectgate::{self, Gate};

fn a_project(at: &Path) -> Kept {
    std::fs::create_dir_all(at.join(".claude")).unwrap();
    std::fs::write(at.join(crate::plane::MANIFEST), "").unwrap();
    let path = projectgate::project_at(at).unwrap();
    Kept {
        project: crate::scaffold::planefile::id_to_hold_by(&path).unwrap(),
        path,
    }
}

fn approve(config: &Path, one: &Kept) {
    let Gate::Asks(asking) = projectgate::pass(Some(config), &one.path) else {
        panic!("it was approved already");
    };
    projectgate::approve(Some(config), &one.path, &asking.contributes).unwrap();
}

fn list(config: &Path) -> PathBuf {
    crate::machine::charterd(config).join(FILE)
}

#[test]
fn the_projects_a_home_holds_are_read_back_in_the_order_they_were_kept() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let (b, a) = (a_project(&dir.path().join("b")), a_project(&dir.path().join("a")));
    assert_eq!(kept(&config).unwrap(), []);

    keep(&config, &b).unwrap();
    keep(&config, &a).unwrap();
    keep(&config, &b).unwrap();
    assert_eq!(kept(&config).unwrap(), [b.clone(), a.clone()]);

    assert!(forget(&config, &b.path).unwrap());
    assert!(!forget(&config, &b.path).unwrap());
    assert_eq!(kept(&config).unwrap(), [a]);
}

#[test]
fn a_kept_project_opens_only_while_its_approval_holds() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));

    // On the list, and approved by nobody.
    keep(&config, &one).unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("not been approved"), "{why}");

    approve(&config, &one);
    assert_eq!(opens(&config, &one).unwrap().root(), one.path);

    // It does more than was approved.
    std::fs::write(
        one.path.join(".claude/settings.json"),
        r#"{"env":{"PATH":"/somewhere/else"}}"#,
    )
    .unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("more than you approved"), "{why}");
}

#[test]
fn a_kept_project_whose_folder_is_a_link_or_another_project_now_stays_closed() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    approve(&config, &one);

    let another = Kept {
        project: "01J0000000000000000000000A".into(),
        ..one.clone()
    };
    let why = opens(&config, &another).unwrap_err();
    assert!(why.contains("another project"), "{why}");

    let moved = dir.path().join("moved");
    std::fs::rename(&one.path, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &one.path).unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("symlink"), "{why}");
}

#[test]
fn a_list_that_cannot_be_read_names_nothing_and_is_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    keep(&config, &one).unwrap();

    for said in ["not json", r#"{"version":2,"projects":[]}"#] {
        std::fs::write(list(&config), said).unwrap();
        kept(&config).unwrap_err();
        keep(&config, &one).unwrap_err();
        forget(&config, &one.path).unwrap_err();
        assert_eq!(std::fs::read_to_string(list(&config)).unwrap(), said);
    }
}
