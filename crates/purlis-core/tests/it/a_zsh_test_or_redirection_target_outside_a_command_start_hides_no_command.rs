// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A `#` in a pattern zsh reads where a command does not start hides no command** (#9844).
//! zsh opens a `[[ … ]]` after more than a command's start (a prefix word, a redirection),
//! and reads a word after a redirection's `&` or `|` as the redirection's target, which may be a
//! pattern. In both, a pattern's parentheses read on past a blank, so a `#` there is text and
//! the rest of the line runs. Each line here is refused wherever the command written plainly
//! is, and a `#` that does begin a comment still hides what follows it.
//!
//! What runs was checked in bash 3.2.57 and zsh 5.9 with stand-ins for git: zsh runs the
//! command after every line here, and bash runs none.

use crate::a_substitution_in_a_word_not_wholly_bare_is_held_as_written_plainly::{Project, filled};

/// A merge, a branch move, a write and a handoff, each refused written plainly.
const HELD: &[&str] = &[
    "gh pr merge 5",
    "git checkout -b x",
    "git add -A",
    "purlis handoff x",
];

#[test]
fn a_test_opened_after_a_prefix_or_a_redirection_holds_a_pattern() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "coproc [[ a ==\n( #|a) ]] ; {}",
            "repeat 1 [[ a ==\n( #|a) ]] ; {}",
            ">/dev/null [[ a ==\n( #|a) ]] ; {}",
            "2>/dev/null [[ a ==\n( #|a) ]] && {}",
            "2>&1 [[ a ==\n( #|a) ]] ; {}",
            "<&0 [[ a ==\n( #|a) ]] ; {}",
            "if 2>/dev/null [[ a ==\n( #|a) ]]; then {}; fi",
            "echo $(>/dev/null [[ a ==\n( #|a) ]] ; {})",
            "zsh -c '>/dev/null [[ a ==\n( #|a) ]] ; {}'",
        ],
        HELD,
    ));
}

#[test]
fn a_redirections_target_after_its_and_or_bar_holds_a_pattern() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\n: >& ( #|a) ; {}",
            "setopt nonomatch\n: 2>& ( #|a) ; {}",
            "setopt nonomatch\n: >| ( #|a) ; {}",
            "setopt nonomatch\n: >&| ( #|a) ; {}",
            "setopt nonomatch\n: >>| ( #|a) ; {}",
            "setopt nonomatch\n: &>| ( #|a) ; {}",
        ],
        HELD,
    ));
}

/// The writes of #9844, each refused written plainly.
const WRITES: &[&str] = &[
    "git add -A",
    "git checkout main",
    "git commit -am x",
    "git push origin main",
];

#[test]
fn a_write_in_a_comment_after_a_redirection_or_an_operator_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in filled(
        &[
            "true >&2 # c ; {}",
            "true 2>&1 # c ; {}",
            "true >| f # c ; {}",
            "true >&| f # c ; {}",
            "[[ a == a ]] >/dev/null # c ; {}",
        ],
        WRITES,
    ) {
        for cell in p.cells() {
            assert_eq!(p.refusal(&line.0, &cell), None, "{line:?}");
        }
    }
}
