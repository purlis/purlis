// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A `#` in a pattern zsh reads where a command does not start hides no command** (#9844).
//! zsh opens a `[[ … ]]` after more than a command's start (a prefix word, a redirection),
//! and reads a word after a redirection's `&` or `|`, or after a here-string's `<<<`, as the
//! redirection's target, which may be a pattern. In each, a pattern's parentheses read on past a
//! blank, so a `#` there is text and the rest of the line runs. A redirection's `&` or `|` still
//! leaves a keyword after it read: before one, zsh's numeric glob may close (`<->|`), which is no
//! redirection. Each line here is refused wherever the command written plainly is, and a `#`
//! that does begin a comment still hides what follows it.
//!
//! What runs was checked in bash 3.2.57 and zsh 5.9 with stand-ins for git: zsh runs the
//! command after every refused line here, and bash runs none but through `zsh -c`.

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

#[test]
fn a_keyword_after_a_numeric_glob_before_a_bar_or_an_and_is_read() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\necho a(b$(: <->|case a in a) : ;; esac) #|c) ; {}",
            "setopt nonomatch\necho a(b$(: <->&case a in a) : ;; esac) #|c) ; {}",
            "setopt nonomatch\necho a(b$(: a<1-9>|case a in a) : ;; esac) #|c) ; {}",
            "setopt nonomatch; echo a(b$(: <->|case a in a) : ;; esac) #|c) ; {}",
            "zsh -c 'setopt nonomatch; echo a(b$(: <->|case a in a) : ;; esac) #|c) ; {}'",
        ],
        HELD,
    ));
}

#[test]
fn a_here_strings_word_holds_a_pattern() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\n<<< ( #|a) ; {}",
            "setopt nonomatch\ntrue && <<< ( #|a) ; {}",
            "setopt nonomatch\n: 2>&1 | <<< ( #|a) ; {}",
            "setopt nonomatch; <<< ( #|a) ; {}",
            "zsh -c 'setopt nonomatch; <<< ( #|a) ; {}'",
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
            "cat <<< a # c ; {}",
            "true <<< (a) # c ; {}",
            ": <->|cat # c ; {}",
            "true >&  2 # c ; {}",
            "cat <<<  a # c ; {}",
            "cat <<<  (a) # c ; {}",
        ],
        WRITES,
    ) {
        for cell in p.cells() {
            assert_eq!(p.refusal(&line.0, &cell), None, "{line:?}");
        }
    }
}

#[test]
fn a_targets_word_after_more_than_one_blank_holds_a_pattern() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\n: >&  ( #|a) ; {}",
            "setopt nonomatch\n: >&\t\t( #|a) ; {}",
            "setopt nonomatch\n<<<  ( #|a) ; {}",
            "setopt nonomatch\n: >& \\\n ( #|a) ; {}",
            "setopt nonomatch\n: >|  ( #|a) ; {}",
            "zsh -c 'setopt nonomatch; : >&  ( #|a) ; {}'",
        ],
        HELD,
    ));
}

#[test]
fn a_hash_glued_to_a_targets_group_goes_on_in_its_word() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\n: >& (a)#x ; {}",
            "setopt nonomatch\n<<< (a)#x ; {}",
            "setopt nonomatch\n: 2>&1 | <<< (a)#x ; {}",
            "zsh -c 'setopt nonomatch; <<< (a)#x ; {}'",
        ],
        HELD,
    ));
}

#[test]
fn a_brackets_word_away_from_a_command_start_leaves_a_function_read() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &["setopt nonomatch; echo a(b$(: [[ ; f () case a in a) : ;; esac) #|c) ; {}"],
        HELD,
    ));
}
