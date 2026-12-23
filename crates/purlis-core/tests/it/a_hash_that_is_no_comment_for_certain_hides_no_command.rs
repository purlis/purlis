// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A `#` hides what follows it only where it begins a comment for certain** (#9844). Whether a
//! parenthesis holds a pattern, and so whether a `#` in it is text, turns on what the shell's
//! parser stands in. The guards do not rest on a guess at that: a line with a `#` in doubt is
//! judged with it as a comment and as text, and refused if either is. And a comment in a
//! backtick's body ends with the body (#10224).
//!
//! What runs was checked in bash 3.2.57 and zsh 5.9 with stand-ins for every forge and git tool:
//! at least one of them runs the command in every line held here.

use crate::a_hash_right_after_a_substitutions_close_hides_no_command::HELD;
use crate::a_substitution_in_a_word_not_wholly_bare_is_held_as_written_plainly::{
    COMMANDS, Project, filled,
};

/// Asserts that each of `shapes`, filled with each held command, is refused where that is.
fn held(shapes: &[&str]) {
    Project::new().refused_where(&filled(shapes, HELD));
}

#[test]
fn a_group_after_a_redirections_operator_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "setopt nonomatch\n: >& ( #|a) ; {}",
        "setopt nonomatch\n: >&  ( #|a) ; {}",
        "setopt nonomatch\n: >&\t\t( #|a) ; {}",
        "setopt nonomatch\n: >& \\\n ( #|a) ; {}",
        "setopt nonomatch\n: 2>& ( #|a) ; {}",
        "setopt nonomatch\n: >|  ( #|a) ; {}",
        "setopt nonomatch\n: >&| ( #|a) ; {}",
        "setopt nonomatch\n: >>| ( #|a) ; {}",
        "setopt nonomatch\n: &>| ( #|a) ; {}",
        "setopt nonomatch\n: >&! ( #|a) ; {}",
        "setopt nonomatch\n: >>&! ( #|a) ; {}",
        "zsh -c 'setopt nonomatch; : >&  ( #|a) ; {}'",
    ]);
}

#[test]
fn a_hash_glued_to_the_group_a_redirection_names_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "setopt nonomatch\n: >& (a)#x ; {}",
        "setopt nonomatch\n: >&!  (a)#x ; {}",
        "setopt nonomatch\n<<< (a)#x ; {}",
        "setopt nonomatch\n: 2>&1 | <<< (a)#x ; {}",
        "zsh -c 'setopt nonomatch; <<< (a)#x ; {}'",
    ]);
}

#[test]
fn a_group_a_here_string_or_a_heredoc_names_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "setopt nonomatch\n<<< ( #|a) ; {}",
        "setopt nonomatch\n<<<  ( #|a) ; {}",
        "setopt nonomatch\ntrue && <<< ( #|a) ; {}",
        "setopt nonomatch\n: 2>&1 | <<< ( #|a) ; {}",
        "<< ( #|a) ; {}",
        "<<- ( #|a) ; {}",
        "true && << ( #|a) ; {}",
        "true | << ( #|a) ; {}",
        "zsh -c '<< ( #|a) ; {}'",
    ]);
}

#[test]
fn a_case_or_a_function_after_a_numeric_glob_and_an_operator_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "setopt nonomatch; echo a(b$(: <->|case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: <->&case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: a<1-9>|case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: <->& f() case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: <->|f() case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: <->& () case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: a<1-9>|f() case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: <->|f()case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch\necho a(b$(: <->& f () case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$(: [[ ; f () case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$([[ [[ == a ]] ; f () case a in a) : ;; esac) #|c) ; {}",
        "setopt nonomatch; echo a(b$([[ a == [[ ]] ; f() case a in a) : ;; esac) #|c) ; {}",
        "zsh -c 'setopt nonomatch; echo a(b$(: <->|f() case a in a) : ;; esac) #|c) ; {}'",
    ]);
}

#[test]
fn a_group_in_a_test_hides_no_command_wherever_the_test_or_the_group_stands() {
    purlis_core::unsteered!();
    held(&[
        ">/dev/null [[ a ==\n( #|a) ]] ; {}",
        "true 2>&1 | <&0 [[ a ==\n( #|a) ]] ; {}",
        "coproc [[ a ==\n( #|a) ]] ; {}",
        "repeat 1 [[ a ==\n( #|a) ]] ; {}",
        "if >/dev/null [[ a ==\n( #|a) ]] ; then : ; fi ; {}",
        "[[ a ==\n(a)#c ]] ; {}",
        "[[ a !=\n( )#c ]] ; {}",
        "[[ a =~\n(a)(b)#c ]] ; {}",
        ">/dev/null [[ a ==\n(a)#c ]] ; {}",
        "[[ a == a || b ==\n(a)#c ]] ; {}",
        "[[ a == a ]] && [[ b !=\n(a)#c ]] ; {}",
        "if [[ a ==\n(a)#c ]] ; then : ; fi ; {}",
        "echo $([[ a ==\n(a)#c ]] ; {})",
        "zsh -c '[[ a ==\n(a)#c ]] ; {}'",
        ">/dev/null [[ a == a && x( )#c ]] ; {}",
        "coproc [[ a == a && x( )#c ]] ; {}",
        "[[ [[ == a && x( )#c ]] ; {}",
    ]);
}

#[test]
fn a_hash_in_a_cases_pattern_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "case x in (a(b) #|c)) ;; esac ; {}",
        "case x in a) ;| (b #c) ;; esac ; {}",
        "case x in a) ;;\n(b #c) ;; esac ; {}",
        "case x in a) ;; # y\n(b #c) ;; esac ; {}",
    ]);
}

#[test]
fn a_hash_in_arithmetic_a_subscript_or_an_expansion_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "echo $[ 1 + #a ] ; {}",
        "echo $(( #a )) ; {}",
        "echo $(( 1 + #a )) ; {}",
        "(( 1 + #a )) ; {}",
        "echo ${x:-{a} #b} ; {}",
        "echo ${x-{ #} } ; {}",
        "echo $$'\\' ; {} # '",
    ]);
}

#[test]
fn a_hash_a_shell_is_told_to_read_as_text_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "zsh <<'E'\nhistchars='!^%'\necho # ; {}\nE",
        "histchars='!^%'\neval 'echo # ; {}'",
        "zsh -is <<'E'\necho # ; {}\nE",
        "zsh -o interactive -s <<'E'\necho # ; {}\nE",
        "bash -i <<'E'\nshopt -u interactive_comments\necho # ; {}\nE",
    ]);
}

/// bash 3.2, macOS's, looks for a substitution's `)` knowing no heredoc in it, and no comment
/// in a quoted one, so a quote there moves where it reads the next comment.
#[test]
fn a_comment_after_a_substitution_bash_3_2_ends_elsewhere_hides_no_command() {
    purlis_core::unsteered!();
    held(&[
        "echo \"$(true # '\n)\" # ' )\" ; {}",
        "echo $(cat <<'E'\n'\nE\n) # ' ) ; {}",
        "echo \"$(cat <<'E'\n'\nE\n)\" # ' )\" ; {}",
        "echo \"$(cat <<'E'\nit's\nE\n)\" ; true # ' )\" ; {}",
    ]);
}

/// #10224.
#[test]
fn a_comment_in_a_backticks_body_hides_nothing_past_the_body() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&filled(
        &[
            "echo `true # x`; {}",
            "echo `true #x`; {}",
            "x=`true # x`; {}",
            "echo `true # x` && {}",
            "echo `true # x` | {}",
            "echo `# x`; {}",
            "x=`#`; {}",
            "echo a`true #`b; {}",
            "{ echo `true # x`; {}; }",
            "(echo `true # x`; {})",
            "if true; then echo `true # x`; {}; fi",
            "bash -c 'echo `true # x`; {}'",
            "echo `true # it's`; {}",
            "echo `echo \\`true # x\\`; {}`",
        ],
        COMMANDS,
    ));
}

/// What a guard does not refuse with its comment left out, it does not refuse for the comment.
#[test]
fn a_write_in_an_ordinary_comment_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for (line, _) in filled(
        &[
            "git status # {}",
            "true >&2 # {}",
            "true >&  2 # {}",
            "true 2>&1 | cat # {}",
            "cat <<<  a # {}",
            "[[ -n x ]] >&2 # it's {}",
            "(true; true # it's {}\n)",
            "x=(\n a # it's {}\n b # it's\n)",
            "case x in\n a) true ;; # it's {}\n b|c) true ;; # it's\nesac # it's",
            "x=$(true) # it's {}",
            "echo `date` # {}",
        ],
        &["git add -A", "gh pr merge 5"],
    ) {
        for cell in p.cells() {
            assert_eq!(p.refusal(&line, &cell), None, "{line:?}");
        }
    }
}

/// A `#` in a script in another language is no shell's, wherever it stands in it.
#[test]
fn a_comment_in_a_script_in_another_language_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "python3 - <<'EOF'\nx = f(  # it's\n  1)\ny = g(  # don't\n  2)\nEOF",
        "cd . && python3 - <<'EOF'\ns = '`a`'\nx = f(  # it's\n  1)\ny = g(  # don't\n  2)\nEOF\ntrue",
        "node - <<'EOF'\nx = [ '#a', '(#b)' ] // `#c` (it's\ny = '#d )'\nEOF",
    ] {
        for cell in p.cells() {
            assert_eq!(p.refusal(line, &cell), None, "{line:?}");
        }
    }
}

/// And what the shell runs after such a script, or expands in it first, is still read.
#[test]
fn a_command_beside_a_script_in_another_language_is_held() {
    purlis_core::unsteered!();
    held(&[
        "python3 - <<'EOF'\nx = f(  # it's\n  1)\nEOF\nsetopt nonomatch\n: >& ( #|a) ; {}",
        "setopt nonomatch\n: >& ( #|a) ; {}\npython3 - <<'EOF'\nx = f(  # it's\n  1)\nEOF",
        "python3 - <<EOF\nx = f(  # $({})\n  1)\nEOF",
        "cat <<'EOF'\nit is (a, #b\nEOF\nsetopt nonomatch\n: >& ( #|a) ; {}",
        "cat <<'EOF'\nx\nEOF\nsetopt nonomatch\n: >& ( #|a) ; {}",
        "cat <<-'EOF' > f\n\tx\n\tEOF\nsetopt nonomatch\n: >& ( #|a) ; {}",
    ]);
}
