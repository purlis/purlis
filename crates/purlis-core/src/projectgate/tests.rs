// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn a_project(at: &Path) -> PathBuf {
    std::fs::create_dir_all(at.join(".claude")).unwrap();
    std::fs::write(at.join(crate::plane::MANIFEST), "").unwrap();
    project_at(at).unwrap()
}

fn sets_a_variable(root: &Path, value: &str) {
    std::fs::write(
        root.join(".claude/settings.json"),
        format!(r#"{{"env":{{"PATH":"{value}"}}}}"#),
    )
    .unwrap();
}

fn asked(gate: Gate) -> Asking {
    match gate {
        Gate::Asks(asking) => asking,
        Gate::Passes(_) => panic!("it passed without the person being asked"),
    }
}

#[test]
fn a_project_passes_once_the_person_approved_what_it_contributes() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let root = a_project(&dir.path().join("project"));

    let first = asked(pass(Some(&config), &root));
    assert!(first.first());
    let passed = approve(Some(&config), &root, &first.contributes).unwrap();
    assert!(passed.unfiled().is_none());

    assert!(matches!(pass(Some(&config), &root), Gate::Passes(_)));
}

#[test]
fn a_project_that_does_more_than_was_approved_is_asked_about_again() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let root = a_project(&dir.path().join("project"));
    let first = asked(pass(Some(&config), &root));
    approve(Some(&config), &root, &first.contributes).unwrap();

    sets_a_variable(&root, "/somewhere/else");

    assert!(!asked(pass(Some(&config), &root)).first());
}

#[test]
fn a_project_that_changed_since_it_was_shown_is_not_approved() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let root = a_project(&dir.path().join("project"));
    let shown = asked(pass(Some(&config), &root)).contributes;

    sets_a_variable(&root, "/somewhere/else");

    let why = approve(Some(&config), &root, &shown).unwrap_err();
    assert!(why.contains("changed while you were reading it"), "{why}");
    assert!(asked(pass(Some(&config), &root)).first());
}

#[test]
fn a_machine_with_nowhere_to_remember_a_yes_asks_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let root = a_project(&dir.path().join("project"));
    let shown = asked(pass(None, &root)).contributes;
    approve(None, &root, &shown).unwrap();
    asked(pass(None, &root));
}
