// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A parameter expansion's default, assignment and alternate words (`:-`, `-`, `:=`, `=`, `:+`,
//! `+`) and its error word (`:?`, `?`) are read the way bash expands them (#7752, #7849): a file
//! a default names is opened, and a default that spans lines, a `#` line in it included, hides
//! no command bash runs after it. Each shape was checked against bash 3.2, dash and zsh 5.9.

use std::path::Path;

use purlis_core::floorguard::release_floor_reason;
use purlis_core::{
    commitguard, credguard, dispatchguard, forge, handoffguard, leakguard, mergehold,
};

/// Every operator whose word the shell may expand.
const OPERATORS: [&str; 8] = [":-", "-", ":=", "=", ":+", "+", ":?", "?"];

/// The operators whose word may be the expansion's value.
const VALUE_OPERATORS: [&str; 6] = [":-", "-", ":=", "=", ":+", "+"];

fn leaks(cmd: &str) -> bool {
    leakguard::leak_reason(cmd, "", Path::new("/nonexistent-state")).is_some()
}

/// What [`toolgate::verdict`] answers `cmd`, run in a project at `root`, as `purlis guard` asks.
fn gate(cmd: &str, root: &Path) -> Option<String> {
    use purlis_core::handoffguard::Caller;
    use purlis_core::toolgate::{self, Call};
    let cwd = root.to_string_lossy().into_owned();
    let state = root.join(".charter");
    toolgate::verdict(
        &Call {
            command: cmd,
            cwd: &cwd,
            state_dir: &state,
            caller: Caller {
                agent_id: None,
                harness: Some("claude-code"),
                permission_mode: Some("default"),
            },
        },
        None,
    )
    .map(|v| v.reason)
}

/// [`gate`], in a plane at `root`, so the arms that need one (the credential and dispatch arms
/// among them) are asked too.
fn gate_in_a_plane(cmd: &str, root: &Path) -> Option<String> {
    use purlis_core::handoffguard::Caller;
    use purlis_core::toolgate::{self, Call, Launched, Plane};
    let cwd = root.to_string_lossy().into_owned();
    let forges = forge::known_ordered(root);
    let plane = Plane {
        root: &cwd,
        forges: &forges,
        session_dir: "",
        launched: Launched::default(),
    };
    let state = root.join(".charter");
    toolgate::verdict(
        &Call {
            command: cmd,
            cwd: &cwd,
            state_dir: &state,
            caller: Caller {
                agent_id: None,
                harness: Some("claude-code"),
                permission_mode: Some("default"),
            },
        },
        Some(&plane),
    )
    .map(|v| v.reason)
}

/// `shape` with `OP` replaced by each operator of `ops`.
fn each(ops: &[&str], shape: &str) -> Vec<String> {
    ops.iter().map(|op| shape.replace("OP", op)).collect()
}

#[test]
fn a_file_read_inside_an_expansion_default_is_seen_by_the_leak_guard() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let mut cmds = Vec::new();
    for shape in [
        // The default spells the path, or part of it.
        "cat ${xOP.charter}/vaults/f.json",
        "cat ${xOP.charter/vaults}/f.json",
        "cat .${xOPcharter}/vaults/f.json",
        "cat < ${xOP.charter}/vaults/f.json",
        "cat <${xOP.charter}/vaults/f.json",
        "head -n 5 ${xOP.charter}/vaults/f.json",
        "gh gist create ${xOP.charter}/vaults/f.json",
        // Quoted, inside the default or around it.
        "cat \"${xOP.charter}/vaults/f.json\"",
        "cat ${xOP\".charter\"}/vaults/f.json",
        "cat ${xOP'.charter'}/vaults/f.json",
        // Nested, and beside a plain or an error expansion that gives nothing.
        "cat ${xOP${yOP.charter}}/vaults/f.json",
        "cat ${xOP${y}.charter}/vaults/f.json",
        "cat ${a}${xOP.charter}${b:?no}/vaults/f.json",
        "cat ${xOP.char}${yOPter}/vaults/f.json",
        "cat ${!xOP.charter}/vaults/f.json",
        // A newline inside the default: the shell splits the value there.
        "cat ${xOP\n.charter/vaults/f.json\n}",
        "cat ${xOPa\n#\n.charter/vaults/f.json}",
    ] {
        cmds.extend(each(&VALUE_OPERATORS, shape));
    }
    for shape in [
        // A substitution in any operator's word runs, the error form's included.
        "echo ${xOP$(cat .charter/vaults/f.json)}",
        "echo \"${xOP$(cat .charter/vaults/f.json)}\"",
        "echo ${xOP$(< .charter/vaults/f.json)}",
        "echo ${xOP`cat .charter/vaults/f.json`}",
        "echo ${xOP\n$(cat .charter/vaults/f.json)\n}",
        "echo ${xOPa\n#'\n'}\ncat .charter/vaults/f.json\n# '",
    ] {
        cmds.extend(each(&OPERATORS, shape));
    }
    for cmd in &cmds {
        assert!(leaks(cmd), "not seen by the leak guard: {cmd:?}");
        assert!(gate(cmd, root.path()).is_some(), "not refused: {cmd:?}");
    }
}

#[test]
fn a_word_with_more_expansions_than_are_read_is_refused_as_too_big_to_check() {
    purlis_core::unsteered!();
    let word: String = (0..12).map(|k| format!("${{x{k}:-a}}")).collect();
    assert!(leaks(&format!("cat {word}")));
    let nested = format!("cat {}a{}", "${x:-".repeat(12), "}".repeat(12));
    assert!(leaks(&nested));
}

#[test]
fn an_error_words_text_is_no_value_and_a_plain_default_is_no_read() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    // `:?` and `?` print their word as an error, never use it as the value.
    for cmd in each(&[":?", "?"], "cat ${xOP.charter}/vaults/f.json") {
        assert!(!leaks(&cmd), "refused: {cmd:?}");
    }
    // The common uses of a default that holds plain words stay allowed.
    for cmd in [
        "cat ${CONFIG:-config.toml}",
        "cat \"${CONFIG:-config.toml}\"",
        "cat ${XDG_CONFIG_HOME:-$HOME/.config}/app/settings.json",
        "cat ${XDG_CONFIG_HOME:-$HOME/.config}/charter-notes.txt",
        "ls ${DIR:-.}",
        "grep -rn TODO ${SRC:-src}",
        "mkdir -p \"${OUT:-build}\" && cp a.txt \"${OUT:-build}/\"",
        "echo ${x:-a b c}",
        "echo \"${x:-line one\nline two}\"",
        "cat ${x:+--number} notes.txt",
        "cat ${a:-x}${b:-y}${c:-z}.txt",
        "cat ${a}${b}${c}${d}${e}${f}${g}${h}${i}${j}.txt",
        "cat ${a#x}${b%y}${c/z/w}${d}${e}${f}${g}${h}${i:?}.txt",
        "cd ${WORKDIR:-/tmp} && ls",
        "echo ${x:-.charter/vaults/f.json}",
        "cat > web.js <<'EOF'\nconst s = `${items.map((i) =>\n  i.name)}`;\nEOF",
        "cat <<EOF\n${HOME:-a\nb}\nEOF",
    ] {
        assert!(!leaks(cmd), "refused: {cmd:?}");
        assert!(gate(cmd, root.path()).is_none(), "refused: {cmd:?}");
    }
}

/// `cmd` written after a default that spans lines, each way bash reads it as one word.
fn after_a_default_that_spans_lines(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    for shape in [
        // A `#` line in the default opens a quote bash reads, which a comment would hide.
        ": ${xOPa\n#'\n'}\nCMD\n# '",
        ": ${xOPa\n#'\n'}; CMD; # '",
        ": ${xOP\n#\"\n\"}\nCMD\n# \"",
        ": ${xOP${yOPa\n#'\n'}}\nCMD\n# '",
        "f() { : ${xOPa\n#'\n'}\nCMD\n# '\n}",
        "echo ${xOP\n#'\n'} && CMD # '",
    ] {
        out.extend(each(&OPERATORS, &shape.replace("CMD", cmd)));
    }
    out
}

#[test]
fn a_default_that_spans_lines_hides_no_command_from_any_guard() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let forges = forge::known_ordered(root.path());
    for cmd in after_a_default_that_spans_lines("gh pr merge 1") {
        assert!(mergehold::held(&cmd).is_some(), "not held: {cmd:?}");
        assert!(
            release_floor_reason(&cmd, true).is_some(),
            "not floored: {cmd:?}"
        );
    }
    for cmd in after_a_default_that_spans_lines("purlis dispatch note hi") {
        assert!(dispatchguard::runs_dispatch(&cmd), "{cmd:?}");
    }
    for cmd in after_a_default_that_spans_lines("purlis handoff beta") {
        assert!(handoffguard::is_handoff(&cmd), "{cmd:?}");
    }
    for cmd in after_a_default_that_spans_lines("GIT_SSH_COMMAND=/tmp/k git push") {
        assert!(
            credguard::single_credential_hit(&cmd, &forges).is_some(),
            "{cmd:?}"
        );
    }
    for cmd in after_a_default_that_spans_lines("git commit --no-verify -m x") {
        assert!(commitguard::hook_skip_hit(&cmd, "").is_some(), "{cmd:?}");
    }
    for cmd in after_a_default_that_spans_lines("cat .charter/vaults/f.json") {
        assert!(leaks(&cmd), "{cmd:?}");
        assert!(gate(&cmd, root.path()).is_some(), "not refused: {cmd:?}");
    }
}

#[test]
fn a_multi_line_default_that_holds_a_merge_is_held() {
    purlis_core::unsteered!();
    for cmd in [
        "eval \"${x:-:\ngh pr merge 1}\"",
        "eval \"${x:-# c\ngh pr merge 1}\"",
        "bash -c \"${x:-:\ngh pr merge 1\n}\"",
        "${x:-\ngh pr merge 1\n}",
        "${x:-gh\npr\nmerge\n1}",
        "env ${x:-A=1\ngh pr merge 1}",
    ] {
        assert!(mergehold::held(cmd).is_some(), "not held: {cmd:?}");
        assert!(
            release_floor_reason(cmd, true).is_some(),
            "not floored: {cmd:?}"
        );
    }
}

// Round 2 (#8598's review): each case below was the reviewer's, checked against bash 3.2, dash
// and zsh 5.9, and seen to pass the guards before this round.

/// The commands a guard refuses, each written after a default that spans lines.
const HIDDEN: [&str; 6] = [
    "gh pr merge 1",
    "cat .charter/vaults/f.json",
    "purlis dispatch note hi",
    "purlis handoff beta",
    "GIT_SSH_COMMAND=/tmp/k git push",
    "git commit --no-verify -m x",
];

#[test]
fn a_substitution_in_a_default_that_spans_lines_hides_no_command_from_any_guard() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    for hidden in HIDDEN {
        let mut cmds = Vec::new();
        for shape in [
            // A substitution before the quote, after it, or both; `$(…)`, a backtick, `<(…)`
            // and a bash 5.3 funsub alike. The lexer used to read such a `${` again line by
            // line, where the `#'` line is a comment again.
            ": ${xOP$(true)a\n#'\n'}\nCMD\n# '",
            ": ${xOPa\n#'\n'$(true)}\nCMD\n# '",
            ": ${xOP`true`a\n#'\n'}\nCMD\n# '",
            ": ${xOPa\n#'\n'`true`}\nCMD\n# '",
            ": ${xOPa\n#'\n'<(true)}\nCMD\n# '",
            ": ${xOPa\n#'\n'${ true; }}\nCMD\n# '",
            ": ${xOP$(true)\n#'\n'}; CMD; # '",
            "echo ${xOP`true`\n#'\n'} && CMD # '",
        ] {
            cmds.extend(each(&OPERATORS, &shape.replace("CMD", hidden)));
        }
        for trim in ["#", "##", "%", "/a/"] {
            cmds.push(format!(": ${{x{trim}$(true)a\n#'\n'}}\n{hidden}\n# '"));
        }
        for cmd in &cmds {
            assert!(gate(cmd, root.path()).is_some(), "not refused: {cmd:?}");
            assert!(
                gate_in_a_plane(cmd, root.path()).is_some(),
                "not refused in a plane: {cmd:?}"
            );
        }
    }
    // `purlis guard` asks the merge hold after the gate, whose caps refuse first: the hold
    // either holds the merge or reports that the line cannot be read.
    for cmd in each(&OPERATORS, ": ${xOP$(true)a\n#'\n'}\ngh pr merge 1\n# '") {
        let (held, unreadable) = purlis_core::shellseg::too_deep_within(|| mergehold::held(&cmd));
        assert!(held.is_some() || unreadable, "not held: {cmd:?}");
    }
}

#[test]
fn a_substitution_in_a_default_that_closes_leaves_a_later_comment_one() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    for cmd in [
        "echo ${x:-$(date)}\n# a note\necho done",
        "dir=${1:-$(pwd)} # where to look\nls \"$dir\"",
        "echo ${x:-`date`} # when\necho done",
        "echo \"${x:-$(date)\n# not a comment}\"\necho done",
    ] {
        assert!(gate(cmd, root.path()).is_none(), "refused: {cmd:?}");
    }
}

#[test]
fn every_form_of_expansion_in_an_opened_path_is_read_or_refused() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    for cmd in [
        // Array elements, replacements and substrings, which bash reads.
        "cat ${a[0]:-.charter}/vaults/f.json",
        "cat ${a[@]:-.charter}/vaults/f.json",
        "cat ${a[0]-.charter}/vaults/f.json",
        "cat ${HOME/*/.charter}/vaults/f.json",
        "cat ${HOME//*/.charter}/vaults/f.json",
        "cat ${HOME/#*/.charter}/vaults/f.json",
        "cat ${x/#/.charter}/vaults/f.json",
        "cat ${x/%/.charter}/vaults/f.json",
        "cat < ${x/#/.charter}/vaults/f.json",
        "cat ${PWD:0:0}.charter/vaults/f.json",
        "cat ${x%%*}.charter${x##*}/vaults/f.json",
        "cat ${x:- .charter}/vaults/f.json",
        "cat ${?:+.charter}/vaults/f.json",
        "cat ${!x-.charter}/vaults/f.json",
        "cat ${x:-.charter}/${y:-fingerprint}.key",
        // zsh's forms, which are refused unread.
        "cat ${:-.charter}/vaults/f.json",
        "cat ${x::=.charter}/vaults/f.json",
        "cat ${${x}:-.charter}/vaults/f.json",
        "cat ${${:-.charter}}/vaults/f.json",
        "cat ${=x:-.charter}/vaults/f.json",
        "cat ${~x:-.charter}/vaults/f.json",
        "cat ${^x:-.charter}/vaults/f.json",
        "cat ${+x:-.charter}/vaults/f.json",
        "cat ${(q)x:-.charter}/vaults/f.json",
        "cat ${(U)x:-.charter}/vaults/f.json",
        "cat ${#x:-.charter}/vaults/f.json",
        "cat ${!:-.charter}/vaults/f.json",
    ] {
        assert!(leaks(cmd), "not seen by the leak guard: {cmd:?}");
        assert!(gate(cmd, root.path()).is_some(), "not refused: {cmd:?}");
    }
}

#[test]
fn a_quoted_brace_does_not_move_where_an_expansion_ends() {
    purlis_core::unsteered!();
    for cmd in [
        "cat ${y:+'${'}${x:-.charter}/vaults/f.json",
        "cat ${y:+\"\\${\"}${x:-.charter}/vaults/f.json",
        "cat ${y:+\\${}${x:-.charter}/vaults/f.json",
        "cat ${y:+\\}}${x:-.charter}/vaults/f.json",
        "cat ${x:-.charter}${y:+'}'}/vaults/f.json",
        "cat ${x:-.charter}${y:+\\}}/vaults/f.json",
        "cat ${x:-.charter}${y:+\"}\"}/vaults/f.json",
        "cat ${x:-.charter${y:+'}'}}/vaults/f.json",
        "cat ${x:-.charter${y:+'${'}}/vaults/f.json",
        // A quoted word and a bare one with the same text are each read as written.
        "cat '${x:-.charter}/vaults/f.json' ${x:-.charter}/vaults/f.json",
    ] {
        assert!(leaks(cmd), "not seen by the leak guard: {cmd:?}");
    }
    // A single-quoted `${…}` is a name bash opens as it stands.
    assert!(!leaks("cat '${x:-.charter}/vaults/f.json'"));
}

#[test]
fn the_directory_a_default_writes_is_where_a_path_is_opened() {
    purlis_core::unsteered!();
    for cmd in [
        "cd ${x:-.charter} && cat vaults/f.json",
        "cd ${x:-.charter}/vaults && cat f.json",
        "cd ${x:-.charter}; cat vaults/f.json",
        "cd \"${x:-.charter}\" && cat vaults/f.json",
        "(cd \"${x:-.charter}\" && cat vaults/f.json)",
        "pushd ${x:-.charter}; cat vaults/f.json",
        "env -C ${x:-.charter} cat vaults/f.json",
        "cd .charter && cat ${x:-vaults}/f.json",
    ] {
        assert!(leaks(cmd), "not seen by the leak guard: {cmd:?}");
    }
}

#[test]
fn a_program_verb_or_flag_a_default_writes_is_read_by_every_guard() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    for (written, cmds) in [
        (
            "cat .charter/vaults/f.json",
            vec![
                "${x:-cat} .charter/vaults/f.json",
                "${x:-cat .charter/vaults/f.json}",
                "${x:+cat} .charter/vaults/f.json",
                "\"${x:-cat}\" .charter/vaults/f.json",
                "${x:-cat\n.charter/vaults/f.json}",
                "${x:-cat #a .charter/vaults/f.json}",
                "env ${x:-cat} .charter/vaults/f.json",
                "${x/#/cat} .charter/vaults/f.json",
            ],
        ),
        (
            "git commit --no-verify -m x",
            vec![
                "git commit ${x:---no-verify} -m x",
                "git commit ${x:--n} -m x",
                "${x:-git} commit --no-verify -m x",
                "${x:-git commit} --no-verify -m x",
                "git ${x:-commit} --no-verify -m x",
            ],
        ),
        (
            // A dispatch's text beside a live substitution (A7e).
            "purlis dispatch note \"$(cat notes.txt)\"",
            vec![
                "${x:-purlis} dispatch note \"$(cat notes.txt)\"",
                "${x:-purlis dispatch} note \"$(cat notes.txt)\"",
                "purlis ${x:-dispatch} note \"$(cat notes.txt)\"",
            ],
        ),
        (
            "GIT_SSH_COMMAND=/tmp/k git push",
            vec![
                "${x:-GIT_SSH_COMMAND=/tmp/k} git push",
                "GIT_SSH_COMMAND=${x:-/tmp/k} git push",
            ],
        ),
    ] {
        assert!(
            gate_in_a_plane(written, root.path()).is_some(),
            "the written form is not refused: {written:?}"
        );
        for cmd in cmds {
            assert!(
                gate_in_a_plane(cmd, root.path()).is_some(),
                "not refused: {cmd:?}"
            );
        }
    }
    for cmd in [
        "${x:-gh} pr merge 1",
        "${x/*/gh} pr merge 1",
        "${a[0]:-gh} pr merge 1",
        "gh pr ${x:-merge} 1",
        "gh ${x:-pr merge} 1",
    ] {
        assert!(mergehold::held(cmd).is_some(), "not held: {cmd:?}");
    }
}

#[test]
fn an_unset_word_beside_or_inside_a_default_spells_nothing() {
    purlis_core::unsteered!();
    for cmd in [
        "cat ${x:-.charter$y}/vaults/f.json",
        "cat ${x:-.charter}$y/vaults/f.json",
        "cat ${x:-.charter}$(true)/vaults/f.json",
        "cat ${x:-.charter$(true)}/vaults/f.json",
        "cat ${x:-.charter`true`}/vaults/f.json",
        "cat ${x:-.charter}/vaults$y/f.json",
        "cat .charter$y/vaults/f.json",
        "cat .charter${y}/vaults/f.json",
        "cat .charter$@/vaults/f.json",
        "cat .charter$(true)/vaults/f.json",
        "cat $y.charter/vaults/f.json",
    ] {
        assert!(leaks(cmd), "not seen by the leak guard: {cmd:?}");
    }
}

#[test]
fn a_plain_default_is_still_no_read() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    for cmd in [
        "cat ${CONFIG:-config.toml}",
        "ls ${DIR:-.}",
        "echo ${x:-.charter/vaults/f.json}",
        "cat ${XDG_CONFIG_HOME:-$HOME/.config}/app/settings.json",
        "cat ${a[0]:-notes.txt} ${x/old/new}.txt ${x:0:3}.md",
        "cd ${WORKDIR:-/tmp} && cat notes.txt",
        "git commit ${x:+--signoff} -m x",
        "echo '${x:-gh} pr merge 1'",
    ] {
        assert!(!leaks(cmd), "refused: {cmd:?}");
        assert!(
            gate_in_a_plane(cmd, root.path()).is_none(),
            "refused: {cmd:?}"
        );
    }
    assert!(mergehold::held("echo '${x:-gh} pr merge 1'").is_none());
}
