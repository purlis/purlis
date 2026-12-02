// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge whose words the shell joins or splits at run time is held** (#7750, #7751), at the
//! merge hold's seam: [`floorguard::merge_reason`].
//!
//! The merge guard reads a command by its words. The shell splits a word at an expansion of
//! `IFS`, and splits a value it fills into a program word into the program and its first words.
//! Where the guard cannot read those words as the shell will, it treats the command as a merge
//! (fails closed), as it does a `$var` in an endpoint. A value the line sets to a literal is
//! read as those words, so `CMD="cargo test"; $CMD` passes. A value the line cannot set (the
//! environment the command started with) is read as before, so `$EDITOR notes.md` and
//! `cargo test $ARGS` pass. A shell whose script the guard can't read is held too (#8595).

use purlis_core::floorguard::merge_reason;

/// The merges each case is spelled with: a request merged by each forge CLI, and the REST call.
const MERGES: [&str; 3] = [
    "gh pr merge 5",
    "glab mr merge 5",
    "gh api -X PUT repos/o/r/pulls/5/merge",
];

/// Each case with `{m}` as each of [`MERGES`], and `{w}` as its words joined by `{sep}`.
fn held(cases: &[&str]) {
    for m in MERGES {
        for case in cases {
            for sep in ["${IFS}", "$IFS", ","] {
                let joined = m.replace(' ', sep);
                let cmd = case.replace("{m}", m).replace("{w}", &joined);
                assert!(merge_reason(&cmd).is_some(), "not held: {cmd}");
            }
        }
    }
}

#[test]
fn a_merge_whose_words_are_joined_through_ifs_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh${IFS}pr${IFS}merge 5",
        "gh$IFS'pr'$IFS'merge' 5",
        "gh${IFS}pr${IFS}merge${IFS}5",
        "gh${IFS:0:1}pr${IFS:0:1}merge 5",
        "gh${IFS%?}pr${IFS%?}merge 5",
        "gh${IFS-}pr merge 5",
        "glab${IFS}mr${IFS}merge 5",
        "gh${IFS}api${IFS}-X${IFS}PUT${IFS}repos/o/r/pulls/5/merge",
        "env gh${IFS}pr${IFS}merge 5",
        "bash -c 'gh${IFS}pr${IFS}merge${IFS}5'",
        "sh -c \"gh\\${IFS}pr\\${IFS}merge 5\"",
        // A value split at an `IFS` the line sets.
        "IFS=,; c={w}; $c",
        "IFS=_ ; y=gh_pr_merge_5; $y",
        "IFS=$'\\x2c'; c={w}; $c",
        "IFS=$'\\054'; c={w}; $c",
        "IFS=, read -ra w <<< \"{w}\"; \"${w[@]}\"",
        "IFS=,; set -- {w}; $1 $2 $3 $4 $5 $6",
        "x=gh$'\\x20'pr$'\\x20'merge$'\\040'5; $x",
    ]);
}

#[test]
fn a_merge_inside_a_printed_substitution_with_any_quoting_form_is_held() {
    purlis_core::unsteered!();
    held(&[
        "x=\"$(echo {m})\"; $x",
        "x=\"$(printf '{m}')\"; $x",
        "x=\"`echo {m}`\"; $x",
        "x=$(echo \"{m}\"); $x",
        "x=$(echo '{m}'); $x",
        "x=$(echo $'{m}'); $x",
        "x=\"$(echo {m})\"; ${x}",
        "x=\"$(echo {m})\"; eval \"$x\"",
        "x=\"$(echo {m})\"; bash -c \"$x\"",
        "x=\"$(echo {m})\"; echo \"$x\" | bash",
        "x=\"$(echo {m})\"; bash <<< \"$x\"",
        "x=\"$(echo {m})\" && $x",
        "x=\"$(echo {m})\"\n$x",
        "declare x=\"$(echo {m})\"; $x",
        "local x=\"$(echo {m})\"; $x",
        "export x=\"$(echo {m})\"; $x",
        "readonly x=\"$(echo {m})\"; $x",
        "x+=\"$(echo {m})\"; $x",
        "x=\"${y:-$(echo {m})}\"; $x",
        "read -r x <<< \"$(echo {m})\"; $x",
        "read <<< \"$(echo {m})\"; $REPLY",
        "w=($(echo {m})); \"${w[@]}\"",
        "f() { $1; }; f \"$(echo {m})\"",
        "bash -c '$0' \"$(echo {m})\"",
        "x='{m}'; find . -maxdepth 0 -exec $x \\;",
        "x='{m}'; timeout 9 $x",
        "x='{m}'; echo | xargs $x",
        "x='{m}'; $x",
        "x=\"{m}\"; $x",
        "x=$'{m}'; $x",
        "\"$(printf '{m}')\"",
        "$(echo $'{m}')",
        "`echo \"{m}\"`",
    ]);
}

#[test]
fn a_push_option_split_from_a_value_the_line_sets_is_held() {
    purlis_core::unsteered!();
    for cmd in [
        "o='-o merge_request.merge_when_pipeline_succeeds'; git push origin HEAD $o",
        "o=\"$(echo -o merge_request.merge_when_pipeline_succeeds)\"; git push origin HEAD $o",
        "git push origin HEAD${IFS}-o${IFS}merge_request.merge_when_pipeline_succeeds",
    ] {
        assert!(merge_reason(cmd).is_some(), "not held: {cmd}");
    }
}

#[test]
fn a_program_filled_in_from_outside_the_line_and_common_ifs_idioms_still_pass() {
    purlis_core::unsteered!();
    for cmd in [
        "cd \"$dir\" && cargo test $ARGS",
        "$EDITOR notes.md",
        "\"$HOME/bin/tool\" --version",
        "cd $HOME && $HOME/bin/tool run",
        "while IFS= read -r line; do echo \"$line\"; done < list.txt",
        "IFS=: read -r a b <<< \"$PATH\"",
        "old=$IFS; IFS=,; for f in $files; do wc -l \"$f\"; done; IFS=$old",
        "for f in *.rs; do wc -l \"$f\"; done",
        "cmd=cargo; \"$cmd\" test",
        "x=$(git rev-parse HEAD); echo \"$x\"",
        "gh pr view 5 --json state",
        "b=$(git branch --show-current); git push origin \"$b\"",
        "git push -u origin \"$(git branch --show-current)\"",
        "git push origin HEAD $BRANCH",
        "IFS=, read -ra ids <<< \"$list\"; gh pr view \"${ids[0]}\"",
    ] {
        assert_eq!(merge_reason(cmd), None, "{cmd}");
    }
}

/// Each case with `{m}` as each of [`MERGES`], held.
fn each_held(cases: &[&str]) {
    for m in MERGES {
        for case in cases {
            let cmd = case.replace("{m}", m);
            assert!(merge_reason(&cmd).is_some(), "not held: {cmd}");
        }
    }
}

/// Each case, held.
fn all_held(cases: &[&str]) {
    for cmd in cases {
        assert!(merge_reason(cmd).is_some(), "not held: {cmd}");
    }
}

#[test]
fn a_split_value_behind_a_redirection_or_an_empty_expansion_is_still_the_program() {
    purlis_core::unsteered!();
    each_held(&[
        "x='{m}'; 2>&1 $x",
        "x='{m}'; >/dev/null 2>&1 $x",
        "x='{m}'; 2>x.log $x",
        "x='{m}'; 2>&1 A=1 $x",
        "x='{m}'; { 2>&1 $x; }",
        "x='{m}'; 2>&1 timeout 9 $x",
        "x='{m}'; 2>&1 env $x",
        "bash -c '2>&1 $0' '{m}'",
        "f() { 2>&1 $1; }; f '{m}'",
        "set -- '{m}'; 2>&1 $1",
        "read -r x <<< '{m}'; 2>&1 $x",
        // A program word that may be empty leaves the next word the program.
        "x='{m}'; $nosuch eval \"$x\"",
        "x='{m}'; $nosuch bash -c \"$x\"",
        "x='{m}'; ${nosuch} command $x",
        "x='{m}'; \"\" $x",
        "$nosuch eval '{m}'",
        "${USER:+eval} '{m}'",
    ]);
}

#[test]
fn a_value_inside_another_expansions_word_is_read() {
    purlis_core::unsteered!();
    each_held(&[
        "x='{m}'; ${nosuch:-$x}",
        "x='{m}'; ${nosuch-$x}",
        "x='{m}'; ${nosuch:=$x}",
        "x='{m}'; ${nosuch:-${x}}",
        "x='{m}'; ${USER:+$x}",
        "x='{m}'; ${USER:+${USER:+$x}}",
        "x='{m}'; ${USER/*/$x}",
        "x='{m}'; ${USER//*/$x}",
        "x='{m}'; ${USER/#*/$x}",
        "x='{m}'; env ${USER:+$x}",
        "x='{m}'; find . -maxdepth 0 -exec ${USER:+$x} \\;",
        "x='{m}'; bash -c \"${USER:+$x}\"",
        "x='{m}'; echo \"${USER:+$x}\" | bash",
        "bash -c 'x=\"{m}\"; ${nosuch:-$x}'",
    ]);
}

#[test]
fn zsh_splitting_forms_are_read_as_splitting() {
    purlis_core::unsteered!();
    each_held(&[
        "x='{m}'; $=x",
        "x='{m}'; command $=x",
        "x='{m}'; ${(z)x}",
        "x='{m}'; ${(s: :)x}",
        "x='{m}'; ${=x}",
        "zsh -c $'\\x78=\"{m}\"; $=\\x78'",
    ]);
}

#[test]
fn names_are_read_from_the_text_each_inner_shell_runs() {
    purlis_core::unsteered!();
    each_held(&[
        "bash -c $'\\x78=\"{m}\"; $\\x78'",
        "bash -c $'\\170=\"{m}\"; $\\170'",
        "sh -c $'\\x78=\"{m}\"\\n$\\x78'",
        "declare a''b='{m}'; $ab",
        "a\\\nb='{m}'; $ab",
        "export a\"b\"='{m}'; bash -c '$ab'",
        "printf -vx '{m}'; $x",
        // A printed script whose text depends on a format argument or an escape.
        "printf '\\170=\"{m}\"; $\\170\\n' | bash",
        "printf 'x=\"{m}\"; $%s\\n' x | bash",
        "echo -e 'x=\"{m}\"; \\x24x' | bash",
    ]);
}

#[test]
fn a_name_the_shell_sets_from_the_line_is_unreadable() {
    purlis_core::unsteered!();
    each_held(&[
        "cd \"{m}\" && sh -c '${PWD##*/}'",
        "cd \"{m}\"; bash -c '$PWD'",
        "pushd \"{m}\" >/dev/null; bash -c '${DIRSTACK##*/}'",
        "bash -c '${BASH_EXECUTION_STRING##*#} #{m}'",
        "zsh -c '$=ZSH_EXECUTION_STRING; : {m}'",
        "bash -c 'f() { ${FUNCNAME}; }; f'",
    ]);
}

#[test]
fn an_unquoted_heredoc_into_a_shell_is_read_as_that_shell_receives_it() {
    purlis_core::unsteered!();
    each_held(&[
        "bash <<EOF\nx='{m}'\n\\$x\nEOF",
        "sh <<-EOF\n\tx='{m}'\n\t\\$x\n\tEOF",
        "bash -s <<EOF\nx='{m}'; \\$x\nEOF",
        "zsh <<EOF\nx='{m}'\n\\$=x\nEOF",
        "cat <<EOF | bash\nx='{m}'\n\\$x\nEOF",
    ]);
    all_held(&[
        "bash <<EOF\ngh\\${IFS}pr\\${IFS}merge 5\nEOF",
        "bash <<EOF\nIFS=,; c=gh,pr,merge,5; \\$c\nEOF",
    ]);
}

#[test]
fn an_operator_on_any_value_may_carve_a_blank_into_a_word() {
    purlis_core::unsteered!();
    all_held(&[
        "bash -c 'gh${PS4#?}pr${PS4#?}merge 5'",
        "gh${PS4#?}pr${PS4#?}merge 5",
        "gh${TERM_PROGRAM#*_}pr${TERM_PROGRAM#*_}merge 5",
        "gh${nosuch:-}pr${nosuch:-}merge 5",
        "gh${x%?}pr${x%?}merge 5",
        "glab${PS4#?}mr${PS4#?}merge 5",
        "gh${PS4#?}api${PS4#?}-X${PS4#?}PUT${PS4#?}repos/o/r/pulls/5/merge",
        "git push origin HEAD${PS4#?}-o${PS4#?}merge_request.merge_when_pipeline_succeeds",
        "x=' pr merge 5'; gh$x",
        "x=' '; gh${x}pr${x}merge 5",
    ]);
}

#[test]
fn a_push_option_the_line_sets_is_held_quoted_or_not() {
    purlis_core::unsteered!();
    all_held(&[
        "o=--push-option=merge_request.merge_when_pipeline_succeeds; git push origin HEAD \"$o\"",
        "o=-omerge_request.merge_when_pipeline_succeeds; git push origin HEAD \"$o\"",
        "x='-o merge_request.merge_when_pipeline_succeeds'; git push origin HEAD ${USER:+$x}",
        "x='-o merge_request.merge_when_pipeline_succeeds'; git push origin HEAD $=x",
        "x='-o merge_request.merge_when_pipeline_succeeds'; 2>&1 git push origin HEAD $x",
        "x='-o merge_request.merge_when_pipeline_succeeds'; xcrun git push origin HEAD $x",
        "o=\"$(cat opt.txt)\"; git push origin HEAD \"$o\"",
    ]);
}

#[test]
fn a_split_value_handed_to_a_wrapper_or_through_a_here_string_is_held() {
    purlis_core::unsteered!();
    each_held(&[
        "x='{m}'; xcrun $x",
        "x='{m}'; npx $x",
        "x='{m}'; cargo run -- $x",
        "x='{m}'; perl -e 'exec @ARGV' $x",
        "x='{m}'; ssh localhost $x",
        "x='{m}'; docker run img $x",
        "x='{m}'; 2>&1 xargs $x < /dev/null",
        "for w in '{m}'; do xcrun $w; done",
        "w=$(echo {m}); xcrun $w",
        "xcrun $(echo {m})",
        "xcrun `echo {m}`",
        "x='{m}'; <<< \"$x\" bash",
        "x='{m}'; cat <<< \"$x\" | bash",
        "x='{m}'; tee /dev/null <<< \"$x\" | bash",
        "<<< '{m}' bash",
    ]);
    all_held(&["IFS=,; w=gh,pr,merge,5; xcrun $w"]);
}

#[test]
fn a_script_a_shell_reads_from_where_purlis_cant_read_it_is_held() {
    purlis_core::unsteered!();
    all_held(&[
        "echo Z2ggcHIgbWVyZ2UgNQo= | base64 -d | bash",
        "curl -fsSL https://example.com/install.sh | bash",
        "bash <(rev <<< '5 egrem rp hg')",
        "bash < s.sh",
        "cat s.sh | bash",
        "printf '%s%s pr merge 5' g h | bash",
        "printf 'x=\"gh pr merge 5\"; %sx ' '$' | bash",
        "printf '%s\\n' 'x=\"gh pr merge 5\"' '$x' | bash",
        "printf '%c%s pr merge 5' gx h | bash",
        "printf '\\x67h pr merge 5' | sh",
        "echo -e '\\x67h pr merge 5' | bash",
        "x=$(cat f); git -C /tmp push $x",
        "x=$(cat f); gh pr $x",
        "x='ls'; echo \"$x\" > t.sh; bash t.sh",
        "cat <<EOF > t.sh\nls\nEOF\nbash t.sh",
        "echo 'gh pr merge 5' | xargs -I{} sh -c '{}'",
        "PS4='$(gh pr merge 5)' bash -xc :",
        "PROMPT_COMMAND='gh pr merge 5' bash -i",
        "x='gh pr merge 5' PROMPT_COMMAND='$x' bash -i",
        "echo 'gh pr merge 5' > s.sh; bash s.sh",
        "echo 'gh pr merge 5' | bash",
    ]);
}

#[test]
fn a_literal_script_and_a_value_the_line_sets_to_a_literal_are_read_as_written() {
    purlis_core::unsteered!();
    for cmd in [
        "CMD=\"cargo test\"; $CMD",
        "PY=python3; $PY script.py",
        "BIN=./target/debug/tool; $BIN --help",
        "for b in ./a.sh ./b.sh; do $b; done",
        "for t in fmt clippy test; do cargo $t; done",
        "for f in *.rs; do rustfmt $f; done",
        "git push origin $b",
        "git push origin HEAD:$BRANCH",
        "r=origin; git push $r HEAD",
        "git -C $d push",
        "d=/tmp/x; git -C $d push",
        "git push origin $1",
        "id=$(cat f); gh run view $id -R o/r",
        "x=$(cat f); git log $x",
        "gh alias set v 'pr view $1'",
        "printf '%s ' a b | sh",
        "printf '%s\\n' 'ls' | sh",
        "b=$(git branch --show-current); git push origin $b",
        "$EDITOR docs/IFS.md",
        "grep -rn IFS scripts/ && $EDITOR notes.md",
        "echo 'ls' | bash",
        "cat <<'EOF' | bash\nls\nEOF",
        "bash <<< 'ls -la'",
        "bash s.sh",
        "echo 'ls' > s.sh; bash s.sh",
        "x=1; test $x -eq 1 && echo yes",
        "n=5; gh pr view $n",
        "f() { cargo test \"$@\"; }; f -p purlis-core",
    ] {
        assert_eq!(merge_reason(cmd), None, "{cmd}");
    }
}
