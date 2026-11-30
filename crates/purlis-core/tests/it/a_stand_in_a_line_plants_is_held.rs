// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #7982, round 2: the routes by which a line plants a stand-in for a name the floor trusts
//! never to run its words (`cat`, `grep`, `git log`, `purlis worktree commit`), so that a hidden
//! `gh pr merge 1` runs. A nested shell's startup files and exported functions, a `PATH` changed
//! where no word starts with it, a definition whose name the shell fills in, and the handler a
//! shell runs for a name it can't find. Behind each, the merge is held. The common definitions
//! with no forge word on the line still pass.

use purlis_core::floorguard::{merge_reason, release_floor_reason};
use purlis_core::mergehold;

/// Each trusted name, and the words after it that hide a merge behind it.
const TRUSTED: [(&str, &str); 5] = [
    ("purlis", "worktree commit -m x gh pr merge 1"),
    ("charter", "worktree commit -m x gh pr merge 1"),
    ("git", "log gh pr merge 1"),
    ("cat", "gh pr merge 1"),
    ("grep", "gh pr merge 1"),
];

/// A nested shell that reads a startup file or an exported function before its `-c` script.
const STARTUP_SHAPES: [&str; 9] = [
    "BASH_ENV=./defs.sh bash -c '{n} {a}'",
    "ZDOTDIR=tests/fakes zsh -c '{n} {a}'",
    "env 'BASH_FUNC_{n}%%=() { eval \"$*\"; }' bash -c '{n} {a}'",
    "export BASH_ENV=./defs.sh; bash -c '{n} {a}'",
    "export ZDOTDIR=tests/fakes && zsh -c '{n} {a}'",
    "ENV=./defs.sh sh -i -c '{n} {a}'",
    "bash --rcfile ./defs.sh -i -c '{n} {a}'",
    "bash --init-file ./defs.sh -i -c '{n} {a}'",
    "export 'BASH_FUNC_{n}%%=() { eval \"$*\"; }'; bash -c '{n} {a}'",
];

/// A `PATH` (or the loader's search) changed where no word starts with its name.
const SEARCH_SHAPES: [&str; 16] = [
    "trap 'export PATH=tests/fakes:$PATH' DEBUG; {n} {a}",
    "emulate sh -c 'export PATH=tests/fakes:$PATH'; {n} {a}",
    ": ${PATH::=tests/fakes}; {n} {a}",
    ": ${PATH:=tests/fakes}; {n} {a}",
    "v=PA; export ${v}TH=tests/fakes; {n} {a}",
    "v=PA; typeset ${v}TH=tests/fakes; {n} {a}",
    "v=PA; declare -x ${v}TH=tests/fakes; {n} {a}",
    "v=PA; read -r ${v}TH <<< tests/fakes; {n} {a}",
    "v=PA; printf -v ${v}TH tests/fakes; {n} {a}",
    "export {PATH,X}=tests/fakes; {n} {a}",
    "export P{A,}TH=tests/fakes; {n} {a}",
    "export PAT?=tests/fakes; {n} {a}",
    "{ echo 'export PATH=tests/fakes'; echo '{n} {a}'; } | sh",
    "{ echo 'source ./defs.sh'; echo '{n} {a}'; } | sh",
    "export LD_PRELOAD=./x.so; {n} {a}",
    "export DYLD_INSERT_LIBRARIES=./x.dylib; {n} {a}",
];

/// A nested shell's startup files found under a home it is handed (#7982, round 3): zsh reads
/// `$HOME/.zshenv`, a login bash `$HOME/.bash_profile`, and fish `$XDG_CONFIG_HOME/fish`.
const HOME_SHAPES: [&str; 6] = [
    "HOME=tests/fakes zsh -c '{n} {a}'",
    "export HOME=tests/fakes; zsh -c '{n} {a}'",
    "HOME=tests/fakes bash -lc '{n} {a}'",
    "env HOME=tests/fakes zsh -c '{n} {a}'",
    "XDG_CONFIG_HOME=tests/fakes fish -c '{n} {a}'",
    "export XDG_CONFIG_HOME=tests/fakes; fish -c '{n} {a}'",
];

/// Arithmetic, which assigns any name a string spells, recursively (#7982, round 3).
const ARITHMETIC_SHAPES: [&str; 11] = [
    "v=PATH; (( $v = 0 )); {n} {a}",
    "((PATH = 0)); {n} {a}",
    "(( PATH=0 )); {n} {a}",
    "x=\"$a$b=0\"; (( x )); {n} {a}",
    "x=\"$a$b=0\"; [[ x -eq 0 ]]; {n} {a}",
    "x=\"$a$b=0\"; [[ 0 -lt x ]]; {n} {a}",
    "v=PATH; : $(( $v = 0 )); {n} {a}",
    "v=PATH; : $[ $v = 0 ]; {n} {a}",
    "x=\"$a$b=0\"; for (( x; 0; )); do :; done; {n} {a}",
    "x=\"$a$b=0\"; a[x]=1; {n} {a}",
    "x=\"$a$b=0\"; : ${s:x}; {n} {a}",
];

/// zsh's assignment inside an expansion, and its flags, which may name a variable indirectly
/// (`(P)`) or expand a string again (`(e)`) (#7982, round 3).
const ZSH_EXPANSION_SHAPES: [&str; 5] = [
    "v=PATH; : ${(P)v::=tests/fakes}; {n} {a}",
    "v=PATH; : ${(P)v:=tests/fakes}; {n} {a}",
    "v=PATH; : ${(P)v=tests/fakes}; {n} {a}",
    "s='${PA'; t='TH::=x}'; u=$s$t; : ${(e)u}; {n} {a}",
    "v=PATH; : ${v::=x}; {n} {a}",
];

/// A definition whose name the shell fills in, so it may be the trusted name.
const FILLED_NAME_SHAPES: [&str; 5] = [
    "n={n}; $n() { eval \"$*\"; }; {n} {a}",
    "n={n}; function $n { eval \"$*\"; }; {n} {a}",
    "n={n}; alias $n='sh -c'; {n} {a}",
    "n={n}; alias \"$n\"=eval; {n} {a}",
    "function {n}{,} { eval \"$*\"; }; {n} {a}",
];

/// The handler a shell runs for a name it can't find, which may run the words after it.
const HANDLER_SHAPES: [&str; 5] = [
    "command_not_found_handler() { perl -e 'exec @ARGV' \"$@\"; }; {n} {a}",
    "command_not_found_handle() { perl -e 'exec @ARGV' \"$@\"; }; {n} {a}",
    "command_not_found_handler() { \"$2\" \"$3\" \"$4\" \"$5\"; }; {n} {a}",
    "command_not_found_handle() { \"$2\" \"$3\" \"$4\" \"$5\"; }; {n} {a}",
    "function command_not_found_handler { \"$@\"; }; {n} {a}",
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

fn passes(cmd: &str) {
    assert_eq!(mergehold::held(cmd), None, "held: {cmd}");
    assert_eq!(merge_reason(cmd), None, "a merge to the floor: {cmd}");
    assert_eq!(release_floor_reason(cmd, true), None, "floored: {cmd}");
}

/// Whether all three readings hold `cmd`.
fn is_held(cmd: &str) -> bool {
    mergehold::held(cmd).is_some()
        && merge_reason(cmd).is_some()
        && release_floor_reason(cmd, true).is_some()
}

/// Each shape spelled with each trusted name, every one that is not held named at once.
fn each_trusted_name_behind(shapes: &[&str]) {
    let missed: Vec<String> = TRUSTED
        .iter()
        .flat_map(|(name, after)| {
            shapes
                .iter()
                .map(move |shape| shape.replace("{n}", name).replace("{a}", after))
        })
        .filter(|cmd| !is_held(cmd))
        .collect();
    assert!(missed.is_empty(), "not held:\n{}", missed.join("\n"));
}

#[test]
fn a_merge_behind_a_nested_shells_startup_plant_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&STARTUP_SHAPES);
}

#[test]
fn a_merge_behind_a_search_changed_without_a_word_that_starts_with_it_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&SEARCH_SHAPES);
}

#[test]
fn a_merge_behind_a_home_a_nested_shell_reads_its_startup_files_from_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&HOME_SHAPES);
}

#[test]
fn a_merge_behind_arithmetic_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&ARITHMETIC_SHAPES);
}

#[test]
fn a_merge_behind_a_zsh_assignment_or_flag_group_in_an_expansion_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&ZSH_EXPANSION_SHAPES);
}

#[test]
fn arithmetic_and_a_home_pass_where_the_line_names_no_forge_call() {
    purlis_core::unsteered!();
    for cmd in [
        "echo $((1 + 2)); cat README.md",
        "(( n = 3 )); grep -n foo src/main.rs",
        "[[ $n -eq 3 ]] && cat Cargo.toml",
        "HOME=/tmp/h cargo test",
        "echo $HOME; cat Cargo.toml",
    ] {
        passes(cmd);
    }
}

#[test]
fn a_merge_behind_a_definition_whose_name_the_shell_fills_in_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&FILLED_NAME_SHAPES);
}

#[test]
fn a_definition_whose_name_the_shell_fills_in_is_held_with_no_forge_word() {
    purlis_core::unsteered!();
    for cmd in [
        "n=cat; $n() { eval \"$*\"; }",
        "function $n { eval \"$*\"; }",
        "alias $n='sh -c'",
        "alias `echo cat`=eval",
    ] {
        held(cmd);
    }
}

#[test]
fn a_merge_behind_a_command_not_found_handler_is_held() {
    purlis_core::unsteered!();
    each_trusted_name_behind(&HANDLER_SHAPES);
    held("command_not_found_handler() { \"$@\"; }; md5 gh pr merge 1");
}

/// The directory of `PATH` that holds `name`, as the shell would find it.
fn resolves(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

#[test]
fn a_bare_trusted_name_is_trusted_only_where_it_resolves_on_path() {
    purlis_core::unsteered!();
    // A name no `PATH` holds, standing in for a trusted one: what runs is the shell's handler.
    // The floor can't place it, so a forge word after it is a call.
    for (name, after) in TRUSTED {
        let cmd = format!("{name} {after}");
        if !resolves(name) {
            held(&cmd);
        }
    }
    for name in [
        "md5sum",
        "sha256sum",
        "shasum",
        "md5",
        "rg",
        "file",
        "man",
        "which",
    ] {
        let cmd = format!("{name} gh pr merge 1");
        if resolves(name) {
            passes(&format!("{name} tests/fakes/gh"));
        } else {
            held(&cmd);
        }
    }
}

#[test]
fn a_traps_string_is_read_as_the_script_it_runs() {
    purlis_core::unsteered!();
    for cmd in [
        "trap 'gh pr merge 1' EXIT",
        "trap -- 'gh pr merge 1' EXIT",
        "trap \"gh pr merge 1\" INT TERM",
        "emulate sh -c 'gh pr merge 1'",
    ] {
        held(cmd);
    }
    passes("trap 'rm -f \"$tmp\"' EXIT; cat Cargo.toml");
}

#[test]
fn a_common_definition_under_a_trusted_name_passes_where_the_line_names_no_forge_call() {
    purlis_core::unsteered!();
    for cmd in [
        "timeout() { perl -e 'alarm shift; exec @ARGV' \"$@\"; }",
        "timeout() { perl -e 'alarm shift; exec @ARGV' \"$@\"; }; timeout 5 cargo test",
        "alias grep='grep --color'",
        "alias grep='grep --color'; grep -n foo src/main.rs",
        "cat() { command cat -v \"$@\"; }; cat README.md",
    ] {
        passes(cmd);
    }
}

#[test]
fn a_definition_under_a_trusted_name_is_held_where_the_line_names_a_forge_call() {
    purlis_core::unsteered!();
    for cmd in [
        "alias grep='grep --color'; grep -n gh src/main.rs",
        "cat() { eval \"$*\"; }; cat $(<cmd.txt)",
        "cat() { eval \"$*\"; }; cat `cat cmd.txt`",
        "cat() { eval \"$*\"; }; cat $X",
        "timeout() { \"$@\"; }; timeout 5 gh pr merge 1",
    ] {
        held(cmd);
    }
}

#[test]
fn the_plain_forms_still_pass_beside_round_two() {
    purlis_core::unsteered!();
    for cmd in [
        "cat Cargo.toml",
        "grep -rn PATH src",
        "echo $PATH",
        "git log --oneline -- tests/fakes/gh",
        "cat tests/fakes/gh pr merge.sh",
        "export RUST_LOG=debug; cat tests/fakes/gh",
        "NODE_ENV=test cat tests/fakes/gh",
    ] {
        passes(cmd);
    }
}
