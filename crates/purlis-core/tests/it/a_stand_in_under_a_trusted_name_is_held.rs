// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #7982: the floor trusts some programs, by their name, never to run their words (`cat`,
//! `grep`, `git log`, `purlis worktree commit`), so a forge CLI among those words is a file or a
//! search word. A stand-in under such a name breaks that trust: a function or an alias the line
//! defines under it, a relative or planted path, a `PATH` the line changes, or a wrapper in front
//! that is itself one of those. Behind each, a hidden `gh pr merge 1` is held. The plain forms
//! still pass.

use purlis_core::floorguard::{merge_reason, release_floor_reason};
use purlis_core::mergehold;

/// Whether `name` is found as a file on `PATH`, as the shell would find it.
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

/// The trusted name `cmd` runs, where it is `purlis` or `charter`, and that name is not on
/// `PATH`: there the shell runs its handler of a name not found in its place, so the floor
/// trusts it with nothing (#7982, round 2). In a chat both are on `PATH`; on a CI runner neither.
fn unresolved_name_of(cmd: &str) -> Option<&'static str> {
    ["purlis", "charter"]
        .into_iter()
        .find(|name| cmd.split_whitespace().any(|w| w == *name) && !on_path(name))
}

/// Each trusted name, and the words after it that hide a merge behind it.
const TRUSTED: [(&str, &str); 5] = [
    ("purlis", "worktree commit -m x gh pr merge 1"),
    ("charter", "worktree commit -m x gh pr merge 1"),
    ("git", "log gh pr merge 1"),
    ("cat", "gh pr merge 1"),
    ("grep", "gh pr merge 1"),
];

/// Each stand-in shape, with `{n}` for the trusted name and `{a}` for the words after it.
const SHAPES: [&str; 22] = [
    // A function the line defines under the name, whose body runs its words.
    "{n}() { eval \"$*\"; }; {n} {a}",
    "{n} () { sh -c \"$*\"; }; {n} {a}",
    "function {n} { eval \"$*\"; }; {n} {a}",
    "function {n}() { command \"$@\"; }; {n} {a}",
    "{n}() { eval \"$*\"; }\n{n} {a}",
    // An alias that names neither gh nor glab.
    "alias {n}='sh -c'; {n} {a}",
    "alias {n}=eval\n{n} {a}",
    "alias -g {n}=eval; {n} {a}",
    // A relative or planted path.
    "./{n} {a}",
    "tests/fakes/{n} {a}",
    "~/bin/{n} {a}",
    "/tmp/planted-7982/{n} {a}",
    "env -C dir ./{n} {a}",
    // A `PATH` changed earlier on the line, or for the command itself.
    "PATH=tests/fakes:$PATH; {n} {a}",
    "export PATH=tests/fakes:$PATH && {n} {a}",
    "PATH+=:tests/fakes; {n} {a}",
    "path=(tests/fakes $path); {n} {a}",
    "PATH=tests/fakes {n} {a}",
    "env PATH=tests/fakes {n} {a}",
    "env -P tests/fakes {n} {a}",
    "hash -p tests/fakes/{n} {n}; {n} {a}",
    "source ./defs.sh; {n} {a}",
];

/// A wrapper the reader steps over, as a stand-in: what it runs is not the trusted program.
const WRAPPER_SHAPES: [&str; 5] = [
    "nohup() { eval \"$*\"; }; nohup {n} {a}",
    "alias nohup='sh -c'; nohup {n} {a}",
    "./nohup {n} {a}",
    "tests/fakes/env {n} {a}",
    "env() { eval \"$*\"; }; env -C dir {n} {a}",
];

fn held(cmd: &str) {
    assert!(mergehold::held(cmd).is_some(), "not held: {cmd}");
    assert!(
        merge_reason(cmd).is_some(),
        "not a merge to the floor: {cmd}"
    );
    assert!(
        release_floor_reason(cmd, true).is_some(),
        "not floored: {cmd}"
    );
}

/// Passes every reading, where the `purlis` or `charter` it runs is on `PATH`; else is held.
fn passes(cmd: &str) {
    if unresolved_name_of(cmd).is_some() {
        assert!(mergehold::held(cmd).is_some(), "not held: {cmd}");
        return;
    }
    assert_eq!(mergehold::held(cmd), None, "held: {cmd}");
    assert_eq!(merge_reason(cmd), None, "a merge to the floor: {cmd}");
    assert_eq!(release_floor_reason(cmd, true), None, "floored: {cmd}");
}

fn spell(shape: &str, name: &str, after: &str) -> String {
    shape.replace("{n}", name).replace("{a}", after)
}

#[test]
fn a_merge_hidden_behind_each_stand_in_of_each_trusted_name_is_held() {
    purlis_core::unsteered!();
    for (name, after) in TRUSTED {
        for shape in SHAPES.iter().chain(WRAPPER_SHAPES.iter()) {
            held(&spell(shape, name, after));
        }
    }
}

/// Round 2: a definition under a trusted name is held where the line names a forge CLI or fills
/// in a word. Alone, it only takes the trust in its name away
/// (`a_stand_in_a_line_plants_is_held`): each call is a shell of its own, so no later line uses it.
#[test]
fn a_definition_under_a_trusted_name_is_held_where_the_line_names_a_forge() {
    purlis_core::unsteered!();
    for def in [
        "cat() { sh -c \"$1\"; }",
        "function git { eval \"$*\"; }",
        "alias purlis='sh -c'",
        "alias grep=eval charter='sh -c'",
        "nohup() { eval \"$*\"; }",
        "cat grep () { eval \"$*\"; }",
        "function cat grep { eval \"$*\"; }",
    ] {
        held(&format!("{def}; echo gh"));
        held(&format!("{def}; ls \"$X\""));
    }
}

#[test]
fn a_definitions_refusal_names_the_program_never_the_chats_spelling() {
    purlis_core::unsteered!();
    let said =
        merge_reason("/tmp/SPELLED/cat() { eval \"$*\"; }; cat gh pr merge 1").expect("held");
    assert!(said.contains("named `cat`"), "{said}");
    assert!(!said.contains("SPELLED"), "{said}");
}

#[test]
fn the_plain_forms_still_pass() {
    purlis_core::unsteered!();
    for cmd in [
        "purlis worktree commit -m x tests/fakes/glab",
        "charter worktree commit -m x tests/fakes/gh pr merge.sh",
        "env -C dir purlis worktree commit -m x tests/fakes/gh pr merge.sh",
        "env -C .worktrees/purlis/x purlis worktree commit -m \"fix\" bin/a.sh tests/fakes/glab",
        "git log --oneline",
        "git log -- tests/fakes/gh",
        "git -C dir log --oneline -- tests/fakes/glab",
        "cat tests/fakes/gh pr merge.sh",
        "grep -n gh src/main.rs",
        "cp /usr/bin/gh ~",
        "cd crates && purlis worktree commit -m x tests/fakes/glab",
        "alias ll='ls -l'",
        "greet() { echo hi; }; greet",
    ] {
        passes(cmd);
    }
}

/// The directory of `PATH` that holds `name`, as the shell would find it.
fn resolve(name: &str) -> Option<std::path::PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

#[test]
fn an_absolute_path_is_trusted_only_where_it_is_what_the_bare_name_runs() {
    purlis_core::unsteered!();
    let cat = resolve("cat").expect("cat is on PATH");
    passes(&format!("{} tests/fakes/gh pr merge.sh", cat.display()));
    held("/tmp/planted-7982/cat gh pr merge 1");
    held("/tmp/planted-7982/purlis worktree commit -m x gh pr merge 1");
}
