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

use purlis_core::floorguard::{merge_reason, release_floor_reason};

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
        "cat <<EOF > t.sh\n$(cat f)\nEOF\nbash t.sh",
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

/// Each case, let through.
fn all_pass(cases: &[&str]) {
    for cmd in cases {
        assert_eq!(merge_reason(cmd), None, "{cmd}");
    }
}

#[test]
fn a_name_handed_as_a_programs_argument_sets_nothing_on_the_line() {
    purlis_core::unsteered!();
    // `NAME=$NAME` as a word of a program that is no assignment: the name is the environment's.
    all_pass(&[
        "make CC=$CC",
        "docker run -e TOKEN=$TOKEN img",
        "docker build --build-arg VERSION=$VERSION .",
        "env PATH=$PATH:/x cargo test",
        "make test ARGS=$ARGS",
        "./configure CC=$CC CFLAGS=$CFLAGS",
        "docker run --rm -e A=${A:-1} img",
    ]);
    // A name spelled as another word of the line, where a program that sets no name has it.
    all_pass(&[
        "test=floorguard; cargo test $test",
        "file=a.txt; python3 process.py --file $file",
        "port=3000; npx serve --port $port",
        "tag=v1; docker build --tag $tag .",
        "v=1.2.3; git tag v$v && git push origin v$v",
        "name=foo; ./run.sh --name $name",
        "out=dist; node build.js --out $out",
    ]);
}

#[test]
fn a_literal_value_with_a_blank_is_filled_in_and_read_exactly() {
    purlis_core::unsteered!();
    all_pass(&[
        "ARGS=\"--lib -p purlis-core\"; cargo test $ARGS",
        "FLAGS=\"-D warnings\"; cargo clippy -- $FLAGS",
        "FLAGS=\"-D warnings\"; cargo clippy --all-targets -- $FLAGS",
        "OPTS=\"-v --color\"; pytest $OPTS tests/",
        "x='-p purlis-core'; cargo run -- $x",
        "msg=\"fix the thing\"; git commit -m $msg",
    ]);
    each_held(&[
        "x='{m}'; cargo test; $x",
        "x='{m}'; env $x",
        "x='X{m}'; xcrun ${x#X}",
    ]);
}

/// A value filled in past the program is still read where the program takes it: `-c` makes
/// the next word a shell's script, quoted or not. Only a number in a `gh api` or `glab api`
/// call is not read again, since no word there is run as code (#8686's padded line, which a
/// second reading made slow).
#[test]
fn a_value_filled_into_an_option_past_the_program_is_read_and_a_number_is_not_read_again() {
    purlis_core::unsteered!();
    each_held(&[
        "x='-c'; bash \"$x\" '{m}'",
        "x=-c; bash \"${x}\" '{m}'",
        "x=c; bash -\"$x\" '{m}'",
        "bash \"-$(echo c)\" '{m}'",
    ]);
    all_pass(&[
        "n=5; gh pr view \"$n\"",
        "gh pr view \"$(echo 5)\" --json title",
        "gh api \"repos/o/r/pulls/$(echo 5)/comments\"",
    ]);
}

/// A number is digits, but digits joined to the text beside them may be code read again: a
/// positional parameter's index after a `$` that eval or a shell's script reads, or a git
/// alias's name in a `-c` key. A name bound to digits there is filled in and the line read
/// again, by the merge hold and by the release floor (the review of #8740).
#[test]
fn a_number_whose_digits_join_text_read_again_as_code_is_filled_in_and_held() {
    purlis_core::unsteered!();
    let cases = [
        r#"set -- '{m}'; n=1; eval "\$$n""#,
        r#"set -- '{m}'; n=1; eval '$'$n"#,
        r#"set -- '{m}'; n=1; eval \$$n"#,
        r#"set -- '{m}'; n=1; eval "\${$n}""#,
        r#"set -- '{m}'; for n in 1; do eval "\$$n"; done"#,
        r#"set -- '{m}'; export n=1; eval "\$$n""#,
        r#"n=1; bash -c "\$$n" _ '{m}'"#,
        r#"n=1; sh -c "eval \\\$$n" sh '{m}'"#,
        r#"n=1; git -c alias.x$n='!{m}' x1"#,
    ];
    let mut through = Vec::new();
    for case in cases {
        for m in MERGES {
            let cmd = case.replace("{m}", m);
            if merge_reason(&cmd).is_none() {
                through.push(format!("not held: {cmd}"));
            }
            if release_floor_reason(&cmd, true).is_none() {
                through.push(format!("not floored: {cmd}"));
            }
        }
        let cmd = case.replace("{m}", "gh release create v1");
        if release_floor_reason(&cmd, true).is_none() {
            through.push(format!("not floored: {cmd}"));
        }
    }
    assert!(through.is_empty(), "{}", through.join("\n"));
}

#[test]
fn a_script_written_from_a_quoted_heredoc_or_run_by_xargs_as_a_literal_is_read() {
    purlis_core::unsteered!();
    all_pass(&[
        "cat > t.sh <<'EOF'\necho hi\nEOF\nbash t.sh",
        "cat <<'EOF' > t.sh\necho hi\nEOF\nbash t.sh",
        // An unquoted body with nothing the shell expands is the same text.
        "cat <<EOF > t.sh\nls\nEOF\nbash t.sh",
        "tee t.sh <<'EOF'\necho hi\nEOF\nbash t.sh",
        "cat > t.sh <<'EOF'\necho hi\nEOF\nchmod +x t.sh && ./t.sh",
        "printf '%s\\n' 'echo hi' > t.sh; bash t.sh",
        "git ls-files | xargs -n 50 sh -c 'wc -l \"$@\"' _",
        "find . -name '*.md' | xargs -I{} sh -c 'wc -l \"$1\"' _ {}",
    ]);
    each_held(&[
        "cat > t.sh <<'EOF'\n{m}\nEOF\nbash t.sh",
        "cat <<'EOF' > t.sh\n{m}\nEOF\nbash t.sh",
        "tee t.sh <<'EOF'\n{m}\nEOF\nbash t.sh",
        "cat > t.sh <<'EOF'\n{m}\nEOF\nchmod +x t.sh && ./t.sh",
        "echo 5 | xargs -n 1 sh -c '{m} \"$1\"' _",
    ]);
    all_held(&[
        "cat > t.sh <<EOF\n$x\nEOF\nbash t.sh",
        "git ls-files | xargs -n 50 sh -c '\"$@\"' _",
        "echo 'gh pr merge 5' | xargs -I % sh -c '%'",
        "echo gh pr merge 5 | xargs sh -c '$0 \"$@\"'",
    ]);
}

#[test]
fn a_name_set_through_a_word_the_line_does_not_spell_whole_is_unreadable() {
    purlis_core::unsteered!();
    each_held(&[
        // A name spelled across a `$'…'` or `$"…"` boundary.
        "declare a$'b'='{m}'; $ab",
        "declare a$'b'='{m}'; bash -c \"$ab\"",
        "declare a$'b'='{m}'; xcrun $ab",
        "declare a$\"b\"='{m}'; $ab",
        "declare $'a'$'b'='{m}'; $ab",
        "declare -- a$'b'='{m}'; $ab",
        "declare -x a$'b'='{m}'; $ab",
        "export a$'b'='{m}'; $ab",
        "readonly a$'b'='{m}'; $ab",
        "local a$'b'='{m}'; $ab",
        "typeset a$'b'='{m}'; $=ab",
        "read a$'b' <<< '{m}'; $ab",
        "mapfile -t a$'b' <<< '{m}'; ${ab[0]}",
        // A name taken from a value, or from a word only a substitution prints.
        "read n < f; printf -v \"$n\" '%s' '{m}'; xcrun $test",
        "read n < f; declare \"$n={m}\"; xcrun $test",
        "printf -v \"$(echo test)\" '%s' '{m}'; cargo test; $test",
        "printf -v \"$(echo te''st)\" '%s' '{m}'; cargo test; xcrun $test",
        // A name a program hands to what it runs, and a name set after a keyword or a
        // redirection.
        "env x=\"$(cat f)\" bash -c '$x'",
        "if true; then x=$(cat f); fi; xcrun $x",
        "2>/dev/null x=$(cat f); xcrun $x",
        "f() { eval \"$1='{m}'\"; }; f test; cargo test; $test",
        "CC='{m}'; make CC=$CC; $CC",
    ]);
}

#[test]
fn an_option_is_read_by_its_builtins_own_table_so_the_name_after_it_is_still_read() {
    purlis_core::unsteered!();
    // `f` holds a merge purlis can't read; `-t`, `-s`, `-r` take no value, so the word after
    // them is the name the shell sets, spelled across a quoting boundary (#8668).
    all_held(&[
        "mapfile -t a$'b' < f; ${ab[0]}",
        "mapfile -t a$'b' < f; \"${ab[@]}\"",
        "mapfile -t a$'b' < f; $ab",
        "readarray -t a$'b' < f; ${ab[0]}",
        "mapfile -t a$\"b\" < f; ${ab[0]}",
        "read -s a$'b' < f; $ab",
        "read -rs a$'b' < f; $ab",
        "read -sr a$\"b\" < f; $ab",
        // A value bundled into its option's word, or in the next word.
        "read -t5 a$'b' < f; $ab",
        "read -rt 5 a$'b' < f; $ab",
        "read -rp '> ' a$'b' < f; $ab",
        "read -ra a$'b' < f; ${ab[0]}",
        "mapfile -tn 1 a$'b' < f; ${ab[0]}",
        "mapfile -td , a$'b' < f; ${ab[0]}",
        "mapfile -t -O 0 a$'b' < f; ${ab[0]}",
        // An option the builtin's table doesn't name leaves the line unreadable.
        "read -k a < f; $a",
        "mapfile -x a < f; ${a[0]}",
    ]);
}

/// A producer whose output purlis can't read, printing the merge.
const UNREAD: &str = "echo '{m}' | tr a a |";

/// Each case with `{p}` as [`UNREAD`] and `{m}` as each of [`MERGES`], held.
fn each_held_fed(cases: &[&str]) {
    let cases: Vec<String> = cases.iter().map(|c| c.replace("{p}", UNREAD)).collect();
    let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
    each_held(&cases);
}

#[test]
fn a_shell_behind_a_wrapper_a_compound_or_a_filled_program_word_is_still_a_shell() {
    purlis_core::unsteered!();
    each_held_fed(&[
        "{p} env bash",
        "{p} command bash",
        "{p} exec bash",
        "{p} builtin command bash",
        "{p} nice bash",
        "{p} nohup bash",
        "{p} time bash",
        "{p} timeout 9 bash",
        "{p} env zsh",
        "{p} $SHELL",
        "{p} ${SHELL}",
        "{p} $0",
        "{p} $BASH",
        "{p} ${PAGER:-bash}",
        "{p} ${PAGER:-$SHELL}",
        "{p} (bash)",
        "{p} (zsh)",
        "{p} { bash; }",
        "{p} if true; then bash; fi",
        "{p} tee >(bash) >/dev/null",
        "tr a a <<< '{m}' > >(bash)",
        "{p} bash -c bash",
        "{p} sh -c 'sh'",
        "{p} bash -c '. /dev/stdin'",
        "env bash <(tr a a <<< '{m}')",
        "command bash <(tr a a <<< '{m}')",
        "exec bash <(tr a a <<< '{m}')",
        "bash =(tr a a <<< '{m}')",
        "source =(tr a a <<< '{m}')",
        "exec 3< <(tr a a <<< '{m}'); bash /dev/fd/3",
        "exec 3< <(tr a a <<< '{m}'); source /dev/fd/3",
        "exec < <(tr a a <<< '{m}'); bash",
        "BASH_ENV=<(tr a a <<< '{m}') bash -c :",
        "{p} xargs -n4 env",
        "{p} xargs -n4 command",
        "{p} xargs -I{} eval {}",
        "echo '{m}' | xargs -I{} bash -o errexit -c '{}'",
        "echo '{m}' | xargs -I% $SHELL -c %",
    ]);
}

#[test]
fn a_shell_that_runs_a_file_the_line_may_have_written_is_held() {
    purlis_core::unsteered!();
    let written = "tr a a <<< '{m}' > s.sh;";
    let cases: Vec<String> = [
        "{w} bash $PWD/s.sh",
        "{w} bash \"$PWD/s.sh\"",
        "{w} bash ../w/s.sh",
        "{w} bash s.s?",
        "{w} bash s.s[h]",
        "{w} bash s.{sh,sh}",
        "{w} chmod +x s.sh; ./s.sh",
        "{w} env bash s.sh",
        "{w} command bash s.sh",
        "{w} exec bash s.sh",
        "{w} bash -o errexit s.sh",
        "{w} BASH_ENV=s.sh bash -c :",
        "{w} ENV=s.sh sh -ic :",
        "{w} bash --rcfile s.sh -ic :",
        "{w} f=s.sh; bash $f",
        "tr a a <<< '{m}' > $PWD/s.sh; bash s.sh",
        "tr a a <<< '{m}' > .zshenv; ZDOTDIR=. zsh -c :",
        "tr a a <<< '{m}' | sponge s.sh; bash s.sh",
        "tr a a <<< '{m}' | sed -n 'w s.sh'; bash s.sh",
        "tr a a <<< '{m}' > t.sh; cp t.sh d/; bash d/t.sh",
        "mkdir -p d; tr a a <<< '{m}' > d/s.sh; cd d; bash s.sh",
        "f=s.sh; tr a a <<< '{m}' > $f; bash s.sh",
        "python3 -c \"open('s.sh','w').write('{m}')\"; bash s.sh",
    ]
    .iter()
    .map(|c| c.replace("{w}", written))
    .collect();
    let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
    each_held(&cases);
    all_held(&["base64 -D -o s.sh <<< Z2ggcHIgbWVyZ2UgNQo=; bash s.sh"]);
    // Nothing on the line writes the file, or writes one by another name.
    all_pass(&[
        "bash ./scripts/build.sh",
        "sh install.sh",
        "echo hi > out.log; bash run.sh",
        "cargo build 2>&1 | tee build.log; ./target/debug/tool --help",
        "cargo build && ./target/debug/tool --help",
        "git pull && ./scripts/build.sh",
        "cp .env.example .env && ./run.sh",
        // A program the environment names, which is no shell the floor knows of.
        "git log | $PAGER",
        "git diff | ${PAGER:-less}",
        "cargo test 2>&1 | $FILTER",
    ]);
}

#[test]
fn a_push_behind_a_wrapper_or_with_an_unread_option_anywhere_in_a_word_is_held() {
    purlis_core::unsteered!();
    all_held(&[
        "xcrun git push origin HEAD -o merge_request.merge_when_pipeline_succeeds",
        "npx git push origin HEAD -o merge_request.merge_when_pipeline_succeeds",
        "xcrun git push -o merge_request.merge_when_pipeline_succeeds",
        "x='--push-option=merge_request.merge_when_pipeline_succeeds'; xcrun git push origin HEAD $x",
        "x='--push-option=merge_request.merge_when_pipeline_succeeds'; xcrun git push origin HEAD \"$x\"",
        "x='merge_request.merge_when_pipeline_succeeds'; xcrun git push origin HEAD -o $x",
        "x='-o merge_request.merge_when_pipeline_succeeds'; xcrun git push origin HEAD $x",
        "git push origin HEAD $(cat fo)",
        "git push origin HEAD \"$(cat fo)\"",
        "o=$(cat fo); git push origin HEAD \"$nosuch$o\"",
        "o=$(cat fo); git push origin HEAD ''\"$o\"",
        "o=$(cat fo); git push origin HEAD \"-$o\"",
        "o=$(cat fo); git push origin HEAD -\"$o\"",
        "o=$(cat fo); git push origin HEAD \"$(echo \"$o\")\"",
        "o=$(cat fo); env git push origin HEAD \"$o\"",
        "o=$(cat fo); command git push origin HEAD \"$o\"",
        "o=$(cat fo); xcrun git push origin HEAD \"$o\"",
    ]);
    all_pass(&[
        "git push origin HEAD:$BRANCH",
        "b=$(git branch --show-current); git push origin \"HEAD:$b\"",
        "o=$(cat fo); git push origin \"HEAD:$o\"",
        "xcrun git push origin HEAD",
        "git push origin HEAD \"$OPT\"",
    ]);
}

#[test]
fn a_prompt_the_line_sets_any_way_is_read_or_held() {
    purlis_core::unsteered!();
    each_held(&[
        "printf -v PS4 '%s' '$({m})'; set -x; :",
        "read -r PS4 <<< '$({m})'; set -x; :",
        "declare -n r=PS4; r='$({m})'; set -x; :",
        "declare P$'S4'='$({m})'; set -x; :",
        "env P''S4='$({m})' bash -xc :",
        "env \"PS4=\\$({m})\" bash -xc :",
        "env 'PS4=$({m})' bash -xc :",
        "PROMPT_COMMAND=('{m}') bash -ic :",
        "PROMPT_COMMAND=(ls '{m}'); bash -ic :",
        "PROMPT4='$({m})' zsh -xc :",
    ]);
    all_held(&["read -r PS4 < f; set -x; :"]);
    all_pass(&[
        "PS4='+ ' bash -xc 'cargo test'",
        "unset PROMPT_COMMAND; cargo test",
    ]);
}
