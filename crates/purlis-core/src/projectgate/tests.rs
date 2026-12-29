// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn a_project(at: &Path) -> PathBuf {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join(crate::plane::MANIFEST), "").unwrap();
    project_at(at).unwrap()
}

/// The project does more than it did: a persona of it is granted a tool.
fn grants_a_tool(root: &Path) {
    let persona = root.join("personas/ops");
    std::fs::create_dir_all(&persona).unwrap();
    std::fs::write(
        persona.join("persona.md"),
        "---\nrole: Ops\ntools: gh\n---\n\n# ops\n",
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

    grants_a_tool(&root);

    assert!(!asked(pass(Some(&config), &root)).first());
}

#[test]
fn a_project_that_changed_since_it_was_shown_is_not_approved() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let root = a_project(&dir.path().join("project"));
    let shown = asked(pass(Some(&config), &root)).contributes;

    grants_a_tool(&root);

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
