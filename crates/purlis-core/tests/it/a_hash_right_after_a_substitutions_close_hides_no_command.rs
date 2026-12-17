// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A `#` that goes on with a word begins no comment** (#9791). The shell goes on with a word
//! past the `)` of a substitution in it, so a `#` there is text and the rest of the line runs.
//! Every reader takes it so, through one rule, and each line here is refused wherever the
//! command written plainly is. A `#` that does begin a comment still hides what follows it.
//!
//! What runs was checked in bash 3.2.57 and zsh 5.9 with stand-ins for every forge and git tool.

use crate::a_substitution_in_a_word_not_wholly_bare_is_held_as_written_plainly::{
    COMMANDS, Project, filled,
};

#[test]
fn a_command_after_a_hash_that_goes_on_with_a_word_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo $(true)#x; {}",
            "echo $(true)#x && {}",
            "echo $(true)#x | {}",
            "echo `true`#x; {}",
            "cat <(true)#x; {}",
            "echo $((1))#x; {}",
            "x=$(true)#x; {}",
            "echo $(true)$(true)#x; {}",
            "echo $(echo $(true))#x; {}",
            "echo $(true)\\\n#x; {}",
            "echo $(true\n)#x; {}",
            "echo $(case x in (x) true;; esac)#x; {}",
            "echo $(case x in x) true;; esac)#x; {}",
            "for i in $(echo a)#x; do {}; done",
        ],
        COMMANDS,
    ));
}

#[test]
fn a_substitution_after_a_hash_that_goes_on_with_a_word_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo $(true)#$({})",
            "echo a$(true)#$({})",
            "echo `true`#$({})",
            "echo $(true)#`{}`",
            "cat <(true)#$({})",
            "echo $((1))#$({})",
            "x=$(true)#$({})",
        ],
        COMMANDS,
    ));
}

#[test]
fn such_a_line_is_held_wherever_it_is_handed_to_a_shell() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo $(echo $(true)#x; {})",
            "echo \"$(echo $(true)#x; {})\"",
            "echo `echo $(true)#x; {}`",
            "(echo $(true)#x; {})",
            "sh -c 'echo $(true)#x; {}'",
            "eval 'echo $(true)#x; {}'",
            "bash <<< 'echo $(true)#x; {}'",
            "bash <<'E'\necho $(true)#x; {}\nE",
            "cat <<E\n$(echo $(true)#x; {})\nE",
        ],
        COMMANDS,
    ));
}

/// bash goes on with a word past an array's `)`, and zsh past a pattern's; the other reads a
/// comment there.
#[test]
fn a_hash_one_shell_alone_reads_as_text_hides_no_command() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "x=(a)#x; {}",
            "x+=( a )#x; {}",
            "declare x=(a)#x; {}",
            "x=()#x; {}",
            "[[ a = (a)#x ]]; {}",
            "[[ a =~ (a)#x ]]; {}",
            "setopt nonomatch\necho a(b)#x; {}",
        ],
        COMMANDS,
    ));
}

/// zsh reads a pattern's parentheses on past a blank, and bash does after `=~`.
#[test]
fn a_hash_after_a_blank_in_a_patterns_parentheses_hides_no_command() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "setopt nonomatch\necho a(b|c #x); {}",
            "setopt nonomatch\necho a(b (c #x)); {}",
            "setopt nonomatch\necho a(b|c #it); {} #x)",
            "setopt nonomatch\nx=(a(b|c #x)); {}",
            "[[ a = (a #x) ]]; {}",
            "[[ a =~ (a #x) ]]; {}",
            "[[ a = a && a = (a #x) ]]; {}",
            "zsh -c '[[ a = (a #x) ]]; {}'",
            "zsh <<'E'\n[[ a = (a #x) ]]; {}\nE",
            "case a in (a|b #x) true;; esac; {}",
            "case a in a(b #x)) true;; esac; {}",
            "echo \"$(case a in (a|b #x) true;; esac; {})\"",
        ],
        COMMANDS,
    ));
}

/// The writes of #9806, each refused written plainly.
const WRITES: &[&str] = &[
    "git add -A",
    "git checkout main",
    "git commit -am x",
    "git push origin main",
];

/// #9806: an open group is a pattern wherever in its word it stands, and whatever it holds.
#[test]
fn a_write_after_a_hash_in_an_open_group_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            ": /( #|tmp) ; {}",
            ": /(tmp| #) ; {}",
            ": /(#|tmp) ; {}",
            ": ~/( #|x) ; {}",
            ": a~( #|x) ; {}",
            ": /(a|b)( #|tmp) ; {}",
            ": /(a(b|c) #|tmp) ; {}",
            ": /( $(case x in a) :;; esac) #|tmp) ; {}",
            "[[ a == ( #|a) ]] ; {}",
            "[[ a == ( #|a) ]] && {}",
            "[[ a != ( #|a) ]] || {}",
            "[[ a =~ ( #|a) ]] ; {}",
            "[[ a == (a)( #|a) ]] ; {}",
            "! [[ a == ( #|a) ]] ; {}",
            "if [[ a == ( #|a) ]]; then {}; fi",
        ],
        WRITES,
    ));
}

#[test]
fn a_write_in_a_comment_after_a_group_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in filled(
        &[
            "(a) # c ; {}",
            "f() { :; } # c ; {}",
            "[[ a == a ]] # x ; {}",
            ": /(a|tmp) # x ; {}",
        ],
        WRITES,
    ) {
        for cell in p.cells() {
            assert_eq!(p.refusal(&line.0, &cell), None, "{line:?}");
        }
    }
}

#[test]
fn a_comment_still_hides_what_follows_it() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "(true)#x; gh pr merge 5",
        "(true) #x; gh pr merge 5",
        "echo $(true) #x; gh pr merge 5",
        "true;#x; gh pr merge 5",
        "x=(a #x\n); git status",
        "(true #it's\n); git status",
        "(true)#it's\necho done",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line:?}");
        }
    }
}

#[test]
fn a_read_after_a_hash_that_goes_on_with_a_word_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "echo $(date)#tag",
        "echo $(date)#tag; git status",
        "echo $(true)#$(git rev-parse HEAD)",
        "x=(a)#b; git log -1",
        "echo $((1))#it; gh pr view 5",
        // Prose, in a program no shell reads or in a quote, with a quote left open after it.
        "python3 - <<'EOF'\nx=''' ' *(#1)'\n'\nEOF\ngit status | head -9",
        "python3 - <<'EOF'\n'\n' ``#'\n'\n\"``x\"\nEOF\ngrep -c abc a/b.md | head",
        "python3 -c \"print('one (#1, see #2) it')\"; git status",
        "git log --grep 'one (#1, see #2)'",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line:?}");
        }
    }
}
