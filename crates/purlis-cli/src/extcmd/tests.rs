// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::unknown_word_note;

#[test]
fn an_unknown_word_says_where_else_purlis_looked() {
    assert_eq!(
        unknown_word_note("stauts", true),
        "No extension on this machine is called 'stauts' either, installed or built into the \
         app."
    );
    let outside = unknown_word_note("stauts", false);
    assert!(
        outside.starts_with("No extension installed on this machine is called 'stauts'")
            && outside.contains("not inside the app's bundle"),
        "{outside}"
    );
}

/// **A word that names what purlis's chat tools do is told the command and the tool for it**
/// (#9924): `purlis todo` and `purlis memory` are no commands, on a runner or anywhere, and
/// the app's bundle has nothing to do with it.
#[test]
fn a_word_purlis_tools_answer_names_the_command_and_the_tool_for_it() {
    for in_a_bundle in [true, false] {
        let todo = unknown_word_note("todo", in_a_bundle);
        assert!(
            todo.contains("`purlis workspace todo`")
                && todo.contains("todo_list")
                && !todo.contains("bundle"),
            "{todo}"
        );
        let memory = unknown_word_note("memory", in_a_bundle);
        assert!(
            memory.contains("`purlis recall")
                && memory.contains("`purlis workspace remember")
                && memory.contains("memory_search")
                && !memory.contains("bundle"),
            "{memory}"
        );
    }
}

/// SK-50 (#3173): an extension's command name and title are its manifest's, so a conceal, a
/// bidi override or a zero-width character in them is shown as its mark, never obeyed.
#[test]
fn an_extension_command_s_name_and_title_are_shown_escaped() {
    let command = purlis_core::extension::cli::CliCommand {
        name: "sy\u{200b}nc".into(),
        title: "Syncs \x1b[8mhidden\u{202e}".into(),
        writes: true,
    };
    assert_eq!(
        super::command_line(&command).as_str(),
        "  sy⟦U+200B⟧nc — Syncs ⟦U+001B⟧[8mhidden⟦U+202E⟧ (writes)"
    );
}
