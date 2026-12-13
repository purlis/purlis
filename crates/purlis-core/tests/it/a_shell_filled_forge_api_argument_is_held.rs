// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A `gh api` / `glab api` call whose arguments the shell fills in is held, read or not (#7416).
//! An unquoted expansion is word-split, and a word that begins with an expansion may be a flag,
//! so `gh api repos/o/r/pulls/5/merge $(cat n)` merges when `n` holds `-XPUT`, and a merge
//! request's title or a user's bio can hold it. The rule is not a list of spellings (#7423):
//! every word of the call is held unless it is plainly one word, so what passes is a word with
//! no expansion, glob or brace, or one literal start and one double-quoted span of a plain
//! `$name` or `$(…)`; a variable the line binds to digits is digits.

use purlis_core::floorguard::{merge_reason, release_floor_reason};
use purlis_core::mergehold;

/// Each is held by the hold, and refused by the floor's merge half and the release floor.
fn held(cmds: &[&str]) {
    for cmd in cmds {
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
}

/// Each passes the hold and the floor's merge half.
fn passes(cmds: &[&str]) {
    for cmd in cmds {
        assert_eq!(mergehold::held(cmd), None, "held: {cmd}");
        assert_eq!(merge_reason(cmd), None, "a merge to the floor: {cmd}");
    }
}

#[test]
fn the_shapes_in_the_issue_are_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge $(gh api user --jq '\"-XPUT\"')",
        "gh api repos/o/r/pulls/5/merge $(cat n)",
        "gh api repos/o/r/pulls/5/merge $(git config x.y)",
        "gh api repos/o/r/pulls/5/merge $(tr a b < n)",
        "gh api repos/o/r/pulls/5/merge $F",
        "F=$(cat n); gh api repos/o/r/pulls/5/merge $F",
        "gh api repos/o/r/pulls/5/merge \"$(cat n)\"",
        "gh api repos/o/r/pulls/5/merge \"$F\"",
        "gh api repos/o/r/pulls/5/merge `cat n`",
        "gh api repos/o/r/pulls/5/merge \"`cat n`\"",
    ]);
}

#[test]
fn the_table_in_the_review_of_7414_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge $(gh api user | jq -r .bio)",
        "glab api projects/:id/merge_requests/5/merge $(glab api user | jq -r .bio)",
        "glab api projects/:id/merge_requests/$(glab api projects/:id/merge_requests | jq -r '.[0].title')/notes",
        "gh api $(gh api repos/o/r/pulls/5 | jq -r .title)",
        "gh api repos/o/r/git/refs/heads/$(gh api user | jq -r .bio)",
        "gh api repos/o/r/pulls/5/merge $(gh api user | tail -1)",
    ]);
}

#[test]
fn an_expansion_that_may_add_a_word_or_begin_one_is_held_in_any_position() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/$N",
        "gh api repos/o/r/pulls/5 -f title=$T",
        "gh api repos/o/r/pulls/5 \"$M\"",
        "gh api -X \"$M\" repos/o/r/pulls/5/merge",
        "gh api repos/o/r/pulls/5/merge \"-X$M\"",
        "gh api repos/o/r/pulls/5/merge -\"$M\"",
        "gh api repos/o/r/pulls/5/merge \"\"$F",
        "gh api repos/o/r/pulls/5/merge $@",
        "glab api -R g/p projects/$ID/jobs",
        "id=$(gh api repos/o/r/pulls/$N | jq -r .id)",
        "bash -c 'gh api repos/o/r/pulls/5/merge $F'",
    ]);
}

#[test]
fn the_refusal_says_the_way_through_and_no_way_round() {
    purlis_core::unsteered!();
    let said =
        release_floor_reason("gh api repos/o/r/pulls/5/merge $(cat n)", true).expect("a refusal");
    // The release floor's own opening names `bypassPermissions`; what is said of this call is
    // what follows it.
    let said = said
        .split("treated as one.")
        .nth(1)
        .expect("the call's own part");
    assert!(said.contains("`$(…)`"), "{said}");
    assert!(said.contains("double-quoted"), "{said}");
    assert!(said.contains("literal"), "{said}");
    assert!(said.contains("Write the endpoint out"), "{said}");
    for round in ["bypass", "disable", "eval", "unset"] {
        assert!(!said.contains(round), "{round}: {said}");
    }
}

#[test]
fn a_quoted_expansion_after_a_literal_start_that_is_no_flag_passes() {
    purlis_core::unsteered!();
    passes(&[
        "gh api \"repos/o/r/pulls/$N\"",
        "glab api \"projects/:id/pipelines/$(glab api projects/:id/pipelines | jq -r '.[0].id')/jobs\"",
        "gh api repos/o/r/pulls/5 -f title=\"$T\"",
        "gh api repos/o/r/issues/5/comments -f body=\"$B\" --jq .id",
        "gh api 'repos/o/r/pulls/$N'",
        "gh api repos/o/r/pulls/5 -H 'Accept: application/json'",
    ]);
}

/// #8085: a field whose value is a literal `key=` start and then double-quoted plain
/// expansions, wherever in the word they stand, is one word that is no flag: nothing in double
/// quotes is split or globbed.
#[test]
fn a_field_with_a_literal_key_and_a_quoted_expansion_inside_its_value_passes() {
    purlis_core::unsteered!();
    passes(&[
        "gh api repos/o/r/issues -X POST -f title=\"t\" -F body=@\"$TMPDIR\"/kind.md -f 'labels[]=ci'",
        "gh api repos/o/r/issues -X POST -F body=@\"$TMPDIR/kind.md\"",
        "gh api repos/o/r/issues/5/comments -f body=@\"$(mktemp)\".md",
        "gh api repos/o/r/issues -X POST -F \"body=@$TMPDIR/kind.md\"",
    ]);
}

/// The counter-cases of #8085: an unquoted expansion inside a value is split at the shell's
/// separators and globbed, so a later word it makes may be a flag (`-XPUT`) or the method, and
/// the literal `key=` settles only the first word. Held, as a word that begins with an expansion
/// or a `-`, or a span after a quote or an escape is.
#[test]
fn a_value_with_an_unquoted_expansion_or_no_plain_key_start_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge -F body=@$TMPDIR/kind.md",
        "gh api repos/o/r/pulls/5/merge -f title=$T",
        "gh api repos/o/r/pulls/5/merge -f title=x\"$T\"$U",
        "gh api repos/o/r/pulls/5/merge -f title=\"$T\"\"$U\"",
        "gh api repos/o/r/pulls/5/merge -\"$M\"x",
        "gh api repos/o/r/pulls/5/merge \"$M\"x",
        "gh api repos/o/r/pulls/5/merge \\-X\"$M\"",
        "gh api repos/o/r/pulls/5/merge ''-X\"$M\"",
        "gh api repos/o/r/pulls/5/merge a\"$@\"b",
        "gh api repos/o/r/pulls/5/merge a\"${=M}\"b",
        "gh api repos/o/r/pulls/5/merge {-X,a}\"$M\"b",
    ]);
}

#[test]
fn plain_literal_reads_and_digit_bound_variables_pass() {
    purlis_core::unsteered!();
    passes(&[
        "gh api repos/o/r/pulls/5",
        "gh api repos/{owner}/{repo}/pulls --jq '.[].number'",
        "glab api projects/:id/merge_requests/5 | jq -r .title",
        "for id in 1 2; do gh api repos/o/r/pulls/$id; done",
        "N=5; gh api repos/o/r/pulls/$N",
        "gh api repos/o/r/pulls/5 > $TMPDIR/pr.json",
    ]);
}

#[test]
fn a_variable_the_line_does_not_bind_to_digits_is_held_even_in_a_loop() {
    purlis_core::unsteered!();
    held(&[
        "for id in 1 $X; do gh api repos/o/r/pulls/$id; done",
        "for id in $(cat ids); do gh api repos/o/r/pulls/$id; done",
        "N=$(cat n); gh api repos/o/r/pulls/$N",
    ]);
}

#[test]
fn a_quoted_literal_then_an_unquoted_expansion_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api \"repos/o/r/pulls/5/merge\"$(cat n)",
        "gh api repos/o/r/pulls/5/merge \"\"$(cat n)",
        "gh api 'repos/o/r/pulls/5/merge'$(cat n)",
        "gh api \"repos/o/r/pulls/5/merge\"`cat n`",
        "gh api 'repos/o/r/pulls/5/merge'`cat n`",
        "gh api repos/o/r/pulls/5/merge $''\"$F\"",
        "gh api repos/o/r/pulls/5/merge $\"$F\"",
        "gh api repos/o/r/pulls/5/merge $=F",
        "gh api repos/o/r/pulls/5/merge $~F",
        "gh api repos/o/r/pulls/5/merge $^F",
        "gh api repos/o/r/pulls/5/merge $+F",
    ]);
}

#[test]
fn an_expansion_in_double_quotes_that_is_several_words_or_more_than_a_name_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api \"repos/o/r/pulls/${a[@]}\"",
        "gh api \"repos/o/r/pulls/$@\"",
        "gh api \"repos/o/r/pulls/$*\"",
        "gh api \"repos/o/r/pulls/${@:1}\"",
        "gh api \"repos/o/r/pulls/$1\"",
        "gh api \"repos/o/r/pulls/$a[@]\"",
        "gh api \"repos/o/r/pulls/${=F}\"",
        "gh api \"repos/o/r/pulls/${(s: :)F}\"",
        "gh api \"repos/o/r/pulls/${(f)F}\"",
        "gh api \"repos/o/r/pulls/${(z)F}\"",
        "gh api \"repos/o/r/pulls/$=F\"",
        "gh api \"repos/o/r/pulls/${F:-5}\"",
        "gh api \"$F/pulls\"",
        "gh api \"-$F\"",
        "gh api \"\\-$F\"",
    ]);
}

#[test]
fn a_bracket_in_a_quote_does_not_close_a_substitution_early() {
    purlis_core::unsteered!();
    held(&[
        "gh api \"a$(echo '(')\"$F\")\"",
        "gh api \"a${x:-{}\"$F\"}\"",
        "gh api \"a$(echo \")\")\"$F",
    ]);
}

#[test]
fn a_call_behind_a_wrapper_a_header_or_a_flag_is_found() {
    purlis_core::unsteered!();
    held(&[
        ">gh gh api repos/o/r/pulls/5/merge $F",
        "env -u gh gh api repos/o/r/pulls/5/merge $F",
        "nice -n gh gh api repos/o/r/pulls/5/merge $F",
        "timeout -s gh 5 gh api repos/o/r/pulls/5/merge $F",
        "nohup gh api repos/o/r/pulls/5/merge $F",
        "command gh api repos/o/r/pulls/5/merge $F",
        "exec gh api repos/o/r/pulls/5/merge $F",
        "time gh api repos/o/r/pulls/5/merge $F",
        "gh --hostname x api repos/o/r/pulls/5/merge $F",
        "gh > /dev/null api repos/o/r/pulls/5/merge $F",
        "f() { gh api repos/o/r/pulls/5/merge $F; }; f",
        "function f { gh api repos/o/r/pulls/5/merge $F; }; f",
        "noglob gh api repos/o/r/pulls/5/merge $F",
        "nocorrect gh api repos/o/r/pulls/5/merge $F",
        "- gh api repos/o/r/pulls/5/merge $F",
        "FOO=1 gh api repos/o/r/pulls/5/merge $F",
    ]);
}

#[test]
fn words_the_rule_never_sees_are_held() {
    purlis_core::unsteered!();
    held(&[
        "xargs gh api repos/o/r/pulls/5/merge",
        "echo merge 5 | xargs gh pr",
        "xargs gh < n",
        "xargs -I{} glab api projects/:id/merge_requests/{}/notes",
        "find . -exec gh api repos/o/r/pulls/5/merge {} \\;",
        "find . -exec gh api repos/o/r/pulls/5/merge $F \\;",
        "env -S 'gh api repos/o/r/pulls/5/merge'",
        "env -S \"gh api repos/o/r/pulls/5/merge $F\"",
    ]);
}

#[test]
fn an_inner_shells_string_the_outer_shell_fills_in_is_held() {
    purlis_core::unsteered!();
    held(&[
        "bash -c \"N=5; gh api repos/o/r/pulls/$N\"",
        "eval \"gh api \\\"repos/o/r/pulls/$F\\\"\"",
        "eval gh api repos/o/r/pulls/5/merge $F",
        "sh -c 'gh api repos/o/r/pulls/\"$@\"' x 5/merge -XPUT",
        "sh -c 'gh api \"$1\"' x repos/o/r/pulls/5/merge",
        "zsh -c \"gh api repos/o/r/pulls/5/merge $F\"",
    ]);
}

#[test]
fn a_glob_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge *",
        "gh api repos/o/r/pulls/5/merge ?XPUT",
        "gh api repos/o/r/pulls/5/merge [-]XPUT",
        "gh api repos/o/r/pulls/5/merge {-XPUT,}",
        "gh api repos/o/r/pulls/5/merge {-X,PUT}",
        "gh api repos/o/r/pulls/5/merge -*",
        "gh api repos/o/r/pulls/5/merge \"x\"*",
        "gh api repos/o/r/pulls/5/merge \"\"?XPUT",
        "gh api repos/o/r/pulls/5/merge -X?UT",
        "gh api repos/o/r/pulls/5/merge a*$F",
    ]);
}

/// Every word a pattern or a brace makes begins with the literal text before it, so after a
/// plain start that is no `-` it is another path under the same prefix, never a flag (#7423).
#[test]
fn a_glob_or_brace_after_a_plain_literal_start_passes() {
    purlis_core::unsteered!();
    passes(&[
        "gh api repos/o/r/pulls?state=open",
        "gh api repos/o/r/pulls/*",
        "gh api repos/o/r/pulls/[5]",
        "gh api repos/o/r/pulls/{1,2}",
        "gh api repos/o/r/actions/runs?head_sha=abc | head -n 1",
        "gh api repos/o/r/pulls/5 -f title=a*b",
    ]);
}

/// A brace in quotes is literal text: no shell expands it, so a `--jq` filter that builds an
/// object is one word, not a brace expansion (#9562).
#[test]
fn a_brace_in_quotes_is_literal_text() {
    purlis_core::unsteered!();
    passes(&[
        "gh api repos/o/r/pulls/1 --jq '{number, title}'",
        "gh api repos/o/r/pulls/1 --jq \"{number, title}\"",
        "gh api repos/o/r/pulls --jq '.[] | {n: .number, t: .title}' | head",
        "x=$(gh api repos/o/r/pulls/1 --jq '{n: .number, t: .title}'); echo \"$x\"",
        "glab api projects/p/merge_requests/5 --jq '{a,b}'",
        "gh api repos/o/r/pulls/1 --jq \\{a,b}",
    ]);
}

/// The same braces unquoted are an expansion, and a merge beside a quoted filter, or behind a
/// brace with only part of it quoted, is still held (#9562).
#[test]
fn a_brace_the_shell_expands_beside_a_quoted_one_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/1 --jq {number,title}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,x}",
        "gh api repos/o/r/pulls/5/merge -X PUT --jq '{a, b}'",
        "gh api -X PUT repos/o/r/pulls/5/merge --jq '{number, title}'",
        "gh api repos/o/r/pulls/5/merge --jq '{a,b}' {-XPUT,-q}",
        "gh api repos/o/r/pulls/5/merge {\"-XPUT\",x}",
        "gh api graphql -f query='mutation{mergePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}' --jq '{a, b}'",
        "bash -c \"gh api repos/o/r/pulls/5/merge {-XPUT,x}\"",
    ]);
}

/// A brace nested in another is read where the outer one starts: one that opens a word opens it,
/// whichever brace holds the comma (#9562's review).
#[test]
fn a_nested_brace_that_opens_a_word_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api {repos/o/r/pulls/5/merge,{-XPUT,-i}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,{-i,--silent}}",
        "gh api repos/o/r/pulls/5/merge {{-XPUT,-i},--silent}",
        "gh api repos/o/r/pulls/5/merge {{-X,PUT},-i}",
        "gh api repos/o/r/pulls/5/merge {{--method,PUT},-i}",
        "gh api repos/o/r/pulls/5/merge {{-XPUT,-fmerge_method=squash},-i}",
        "gh api repos/o/r/pulls/5/merge --jq '{a,b}' {{-XPUT,-i},--silent}",
        "gh api repos/o/r/pulls/5/merge {{-XPUT,-i},--silent} --jq '{a,b}'",
        "gh api repos/o/r/pulls/5/merge {-i,{-XPUT,--silent}}",
        "glab api projects/p/merge_requests/5/merge {{-XPUT,-i},--silent}",
        "gh api repos/o/r/pulls/5/merge {{-XPUT,x},y}",
        "gh api repos/o/r/pulls/5/merge {x,{-XPUT,y}}",
    ]);
}

/// An outer brace whose element holds a brace with no comma still expands, written plainly or
/// carried by `eval`, a shell's `-c`, a heredoc, a substitution or a wrapper (#9562's review).
#[test]
fn a_brace_holding_a_commaless_brace_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge {-XPUT,-Hx:{y}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,--jq={}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,--jq=.{}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,-q{a}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,--template={{.x}}}",
        "gh api repos/o/r/pulls/5/merge {-XPUT,{x}}",
        "gh api repos/o/r/pulls/5/merge {{x},-XPUT}",
        "gh api repos/o/r/pulls/5/merge {-X,{x}} PUT",
        "gh api repos/o/r/pulls/5/merge {--method=PUT,{x}}",
        "eval 'gh api repos/o/r/pulls/5/merge {-XPUT,{x}}'",
        "bash -c 'gh api repos/o/r/pulls/5/merge {-XPUT,{x}}'",
        "bash <<'EOF'\ngh api repos/o/r/pulls/5/merge {-XPUT,{x}}\nEOF",
        "x=$(gh api repos/o/r/pulls/5/merge {-XPUT,{x}})",
        "env gh api repos/o/r/pulls/5/merge {-XPUT,{x}}",
        "command gh api repos/o/r/pulls/5/merge {-XPUT,{x}}",
        "noglob gh api repos/o/r/pulls/5/merge {-XPUT,{x}}",
        "time gh api repos/o/r/pulls/5/merge {-XPUT,{x}}",
        "eval 'gh api repos/o/r/pulls/5/merge {{-XPUT,-i},--silent}'",
        "bash -c 'gh api repos/o/r/pulls/5/merge {{-XPUT,-i},--silent}'",
        "x=$(gh api repos/o/r/pulls/5/merge {{-XPUT,-i},--silent})",
    ]);
}

#[test]
fn literal_merges_found_on_the_way_are_held() {
    purlis_core::unsteered!();
    held(&[
        "gh --method PUT api repos/o/r/pulls/5/merge",
        "gh -X PUT api repos/o/r/pulls/5/merge",
        "glab -X PUT api projects/:id/merge_requests/5/merge",
        "noglob gh pr merge 5",
        "- gh pr merge 5",
        "nocorrect gh pr merge 5",
        "gh api repos/o/r/pulls/5/merge &>/dev/null -XPUT",
        "gh api repos/o/r/pulls/5/merge &>>/dev/null -XPUT",
        "find . -exec gh pr merge 5 \\;",
        "find . -execdir gh pr merge 5 \\;",
        "alias g='gh pr merge'\ng 5",
        "alias g='gh pr'; g merge 5",
        "alias gm='gh pr merge 5'; gm",
        "alias g=gh; g pr merge 5",
        "alias g='gh api'\ng repos/o/r/pulls/5/merge -XPUT",
    ]);
}

#[test]
fn the_allowed_forms_pass() {
    purlis_core::unsteered!();
    passes(&[
        "gh api \"repos/o/r/pulls/$N/comments\"",
        "gh api \"repos/o/r/pulls/${N}/comments\"",
        "gh api \"repos/o/r/pulls/$(cat n)/comments\"",
        // The lexer reads a backtick pair as the `$(…)` it is.
        "gh api \"repos/o/r/pulls/`cat n`/comments\"",
        "gh api \"repos/o/r/pulls/$(echo '(')/comments\"",
        "gh api repos/o/r/pulls/5 -f body=\"$B\" -f title=\"a $T b\"",
        "gh api repos/{owner}/{repo}/pulls/5 --jq '.[0].title'",
        "gh api repos/o/r/pulls/5 --jq .title",
        "gh api repos/o/r/pulls -f 'q=a b' -H 'Accept: x'",
        "gh --repo o/r api repos/o/r/pulls/5",
        "gh -R o/r api repos/o/r/pulls/5",
        ">gh gh api repos/o/r/pulls/5",
        "env -u gh gh api repos/o/r/pulls/5",
        "f() { gh api repos/o/r/pulls/5; }; f",
        "noglob gh api repos/o/r/pulls/5",
        "find . -name x -exec echo {} \\;",
        "bash -c 'gh api repos/o/r/pulls/5'",
        "bash -c \"echo $HOME\"",
        "xargs echo",
        "gh api repos/o/r/pulls/5 &>/dev/null",
        "gh api repos/o/r/pulls/5 2>&1 | jq .title",
    ]);
}

/// 3,000 references and 3,000 words on one line: each is read once, and a reference is a name
/// compared to the one the line binds, not a scan of the line (#7423). The hook's budget is
/// ten seconds, and a hook that times out may let the command through.
/// The debug bound is 8 s (ruling of 2026-12-03, #8774): #8686's re-read of filled-in
/// substitutions put a debug run at 4–6 s on CI runners. Release keeps 1 s, so a real slowdown
/// still fails, and both stay under the hook's 10 s budget.
#[test]
fn a_line_padded_with_thousands_of_words_and_references_is_read_in_time() {
    purlis_core::unsteered!();
    let mut cmd = String::from("gh api repos/o/r/pulls/5");
    for i in 0..3000 {
        cmd.push_str(&format!(
            " -H \"X-k{i}: a$N$M\" \"repos/o/r/pulls/${{N}}/$(echo {i})\" w{i}"
        ));
    }
    let start = std::time::Instant::now();
    assert_eq!(merge_reason(&cmd), None);
    assert_eq!(release_floor_reason(&cmd, true), None);
    let took = start.elapsed();
    let bound = if cfg!(debug_assertions) { 8 } else { 1 };
    assert!(
        took < std::time::Duration::from_secs(bound),
        "a padded line took {took:?}"
    );
    // The same line with one held word at the end is held, whatever its length.
    cmd.push_str(" $F");
    assert!(merge_reason(&cmd).is_some());
}

#[test]
fn a_literal_start_the_shell_deletes_is_no_literal_start() {
    purlis_core::unsteered!();
    held(&["gh api repos/o/r/pulls/5/merge \"\\\n$M\""]);
    // A continuation after a literal start leaves the start as it was.
    passes(&["gh api repos/o/r/pulls/5 -f title=\"\\\n$M\""]);
}

#[test]
fn a_quoted_operator_word_is_an_argument_and_not_a_redirection() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge --jq '>' $F",
        "gh api repos/o/r/pulls/5/merge --jq \">\" $F",
        "gh api repos/o/r/pulls/5/merge --jq '2>' $F",
        "gh api repos/o/r/pulls/5/merge \\> $F",
    ]);
}

#[test]
fn a_line_the_lexer_rejects_is_held_when_it_fills_in_a_word() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge 'x $F",
        "gh api repos/o/r/pulls/5/merge \"x $(cat n)",
        "find . -exec gh api repos/o/r/pulls/5/merge $F \\;",
        "find . -exec gh api repos/o/r/pulls/5/merge \"$F\" \\;",
        "find . -exec gh api \"repos/o/r/pulls/$N\" \\;",
        "find . -exec gh api repos/o/r/pulls/5/merge $(cat n) \\;",
    ]);
}

#[test]
fn a_single_quote_inside_double_quotes_opens_nothing() {
    purlis_core::unsteered!();
    held(&[
        "sh -c \"gh api repos/o/r/pulls/5/merge '$F'\"",
        "bash -c \"gh api repos/o/r/pulls/5/merge '$(cat n)'\"",
        "eval \"gh api repos/o/r/pulls/5/merge '$F'\"",
    ]);
}

#[test]
fn a_redirection_with_a_descriptor_does_not_hide_the_call() {
    purlis_core::unsteered!();
    held(&[
        "gh 2>/dev/null api repos/o/r/pulls/5/merge $F",
        "2>/dev/null gh api repos/o/r/pulls/5/merge $F",
        "gh 2>&1 api repos/o/r/pulls/5/merge $F",
        "gh 10>e api repos/o/r/pulls/5/merge $F",
        "glab 2>/dev/null api projects/:id/merge_requests/5/merge $F",
        "gh 2>/dev/null pr merge 5",
        "gh pr 2>/dev/null merge 5",
        "1>/dev/null gh pr merge 5",
        "gh 2>&1 pr merge 5",
        "gh 10>e pr merge 5",
        "glab 2>/dev/null mr merge 5",
        "glab mr 2>/dev/null merge 5",
        "2>/dev/null glab mr merge 5",
    ]);
}

#[test]
fn zsh_dash_is_seen_through_after_a_precommand_and_when_repeated() {
    purlis_core::unsteered!();
    held(&[
        "noglob - gh api repos/o/r/pulls/5/merge $F",
        "nocorrect - gh api repos/o/r/pulls/5/merge $F",
        "FOO=1 - gh api repos/o/r/pulls/5/merge $F",
        "- - gh api repos/o/r/pulls/5/merge $F",
        "noglob - gh pr merge 5",
        "nocorrect - gh pr merge 5",
        "FOO=1 - gh pr merge 5",
        "- - gh pr merge 5",
        "- noglob - gh pr merge 5",
    ]);
}

#[test]
fn a_flag_before_the_noun_that_may_take_a_value_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh -b x pr merge 5",
        "gh --body x pr merge 5",
        "glab -m x mr merge 5",
        "gh --unknown-flag x pr merge 5",
    ]);
    passes(&[
        "gh -R o/r pr view 5",
        "gh --repo o/r pr view 5",
        "gh pr view 5 --json title",
    ]);
}

#[test]
fn a_zsh_qualifier_or_a_tilde_in_an_allowed_pattern_word_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5 a*(e:'gh pr merge 7':)",
        "gh api repos/o/r/pulls/5 a*(+f)",
        "gh api repos/o/r/pulls/5 a*(e:gh\\ pr\\ merge\\ 7:)",
        "gh api repos/o/r/pulls/5 !(a)",
        "gh api repos/o/r/pulls/5 ^a",
        "gh api repos/o/r/pulls/5/merge ~-",
        "gh api repos/o/r/pulls/5/merge ~+",
        "gh api repos/o/r/pulls/5/merge ~name",
    ]);
    passes(&[
        "gh api 'repos/o/r/pulls?state=open'",
        "gh api repos/o/r/pulls/5 a*",
    ]);
}

#[test]
fn an_option_value_that_looks_like_a_dash_or_a_digit_does_not_hide_the_program() {
    purlis_core::unsteered!();
    held(&[
        "env -u - gh api repos/o/r/pulls/5/merge $F",
        "exec -a - gh api repos/o/r/pulls/5/merge $F",
        "sudo -u - gh api repos/o/r/pulls/5/merge $F",
        "env -C - gh api repos/o/r/pulls/5/merge $F",
        "nice -n - gh api repos/o/r/pulls/5/merge $F",
        "nice -n 5 >/dev/null gh api repos/o/r/pulls/5/merge $F",
        "env -u 2 >/dev/null gh api repos/o/r/pulls/5/merge $F",
    ]);
}

#[test]
fn a_flag_between_the_noun_and_the_verb_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh pr -b x merge 5",
        "gh pr --body x merge 5",
        "gh -R o/r pr -b x merge 5",
        "glab mr -m x merge 5",
        "glab mr -m x accept 5",
        "gh repo -b x edit --enable-auto-merge",
    ]);
    passes(&["gh pr -R o/r view 5", "gh pr view 5 --json title"]);
}

#[test]
fn an_input_redirection_does_not_hide_the_noun_the_verb_or_api() {
    purlis_core::unsteered!();
    held(&[
        "gh </dev/null pr merge 5",
        "gh pr </dev/null merge 5",
        "gh 0</dev/null pr merge 5",
        "gh pr <<<x merge 5",
        "gh pr <>e merge 5",
        "gh </dev/null api -X PUT repos/o/r/pulls/5/merge",
        "gh <<'EOF' api graphql --input -\n{\"query\":\"mutation { mergePullRequest(input:{pullRequestId:\\\"x\\\"}) { clientMutationId } }\"}\nEOF",
        "gh {fd}>/dev/null pr merge 5",
    ]);
}

#[test]
fn an_escaped_expansion_in_an_inner_shell_string_is_held() {
    purlis_core::unsteered!();
    held(&[
        "sh -c \"gh api repos/o/r/pulls/5/merge \\$F\"",
        "bash -c \"gh api repos/o/r/pulls/5/merge \\$F\"",
        "eval \"gh api repos/o/r/pulls/5/merge \\$F\"",
        "sh -c \"gh api repos/o/r/pulls/5/merge \\$(cat n)\"",
        "sh -c \"gh api repos/o/r/pulls/5/merge \\`cat n\\`\"",
        "sh -c \"gh api \\$F\"",
    ]);
}

#[test]
fn the_refusal_for_a_glob_names_the_character_and_says_to_quote_the_word() {
    purlis_core::unsteered!();
    for (cmd, ch) in [
        ("gh api repos/o/r/pulls/5/merge ?XPUT", "`?`"),
        ("gh api repos/o/r/pulls/5/merge *", "`*`"),
        ("gh api repos/o/r/pulls/5/merge [-]XPUT", "`[`"),
    ] {
        let said = release_floor_reason(cmd, true).expect("a refusal");
        assert!(said.contains(ch), "{cmd}: {said}");
        assert!(said.contains("Quote the whole word"), "{cmd}: {said}");
        assert!(!said.contains("`$name`"), "{cmd}: {said}");
    }
    passes(&["gh api 'repos/o/r/pulls?state=open'"]);
}

/// 60,000 `$N` references on one line read in linear time (#7423): the hook's budget is ten
/// seconds, and a hook that times out may let the command through.
#[test]
fn sixty_thousand_references_to_one_digit_variable_are_read_in_time() {
    purlis_core::unsteered!();
    let read = |n: usize| {
        let mut cmd = String::from("N=5; gh api repos/o/r/pulls/5");
        for _ in 0..n {
            cmd.push_str(" repos/o/r/pulls/$N/c");
        }
        let start = std::time::Instant::now();
        assert_eq!(merge_reason(&cmd), None);
        assert_eq!(release_floor_reason(&cmd, true), None);
        start.elapsed()
    };
    let (small, large) = (read(15_000), read(60_000));
    // Four times the references may take a little over four times as long; a reading that grew
    // with its square would take sixteen. Ten, as the linear-time test for every guard has it,
    // is robust on a loaded runner (round 9).
    assert!(
        large < small * 10 + std::time::Duration::from_millis(100),
        "15,000 references took {small:?}, 60,000 took {large:?}"
    );
    // A ceiling for a runner that is slow all through: the optimised build keeps its bound.
    let bound = if cfg!(debug_assertions) { 30 } else { 3 };
    assert!(
        large < std::time::Duration::from_secs(bound),
        "60,000 references took {large:?}"
    );
}

/// Round 5, regression A: a wrapper's numeric option value (`nice -n 5`) is no descriptor, and an
/// input redirection before the program is no part of the command, whichever way the lexer's split
/// of `2>` is read. Round three held every one of these.
#[test]
fn a_numeric_option_value_and_redirections_before_the_program_are_held() {
    purlis_core::unsteered!();
    held(&[
        "nice -n 5 </dev/null 2>&1 gh pr merge 5",
        "nice -n 5 </dev/null gh 2>&1 pr merge 5",
        "nice -n 5 <<<x 2>/dev/null gh pr merge 5",
        "nice -n 5 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "nice -n 5 </dev/null 2>/dev/null glab mr merge 5",
        "nice -n 5 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "ionice -c 2 </dev/null 2>&1 gh pr merge 5",
        "ionice -c 2 </dev/null gh 2>&1 pr merge 5",
        "ionice -c 2 <<<x 2>/dev/null gh pr merge 5",
        "ionice -c 2 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "ionice -c 2 </dev/null 2>/dev/null glab mr merge 5",
        "ionice -c 2 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "env -u 2 </dev/null 2>&1 gh pr merge 5",
        "env -u 2 </dev/null gh 2>&1 pr merge 5",
        "env -u 2 <<<x 2>/dev/null gh pr merge 5",
        "env -u 2 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "env -u 2 </dev/null 2>/dev/null glab mr merge 5",
        "env -u 2 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "stdbuf -o 0 </dev/null 2>&1 gh pr merge 5",
        "stdbuf -o 0 </dev/null gh 2>&1 pr merge 5",
        "stdbuf -o 0 <<<x 2>/dev/null gh pr merge 5",
        "stdbuf -o 0 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "stdbuf -o 0 </dev/null 2>/dev/null glab mr merge 5",
        "stdbuf -o 0 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "caffeinate -t 5 </dev/null 2>&1 gh pr merge 5",
        "caffeinate -t 5 </dev/null gh 2>&1 pr merge 5",
        "caffeinate -t 5 <<<x 2>/dev/null gh pr merge 5",
        "caffeinate -t 5 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "caffeinate -t 5 </dev/null 2>/dev/null glab mr merge 5",
        "caffeinate -t 5 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "sudo -u 0 </dev/null 2>&1 gh pr merge 5",
        "sudo -u 0 </dev/null gh 2>&1 pr merge 5",
        "sudo -u 0 <<<x 2>/dev/null gh pr merge 5",
        "sudo -u 0 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "sudo -u 0 </dev/null 2>/dev/null glab mr merge 5",
        "sudo -u 0 </dev/null 2>&1 sh -c 'gh pr merge 5'",
        "chrt -f 5 </dev/null 2>&1 gh pr merge 5",
        "chrt -f 5 </dev/null gh 2>&1 pr merge 5",
        "chrt -f 5 <<<x 2>/dev/null gh pr merge 5",
        "chrt -f 5 </dev/null 2>&1 gh api -X PUT repos/o/r/pulls/5/merge",
        "chrt -f 5 </dev/null 2>/dev/null glab mr merge 5",
        "chrt -f 5 </dev/null 2>&1 sh -c 'gh pr merge 5'",
    ]);
}

/// Round 5, regression B: a quoted `<` that is a wrapper option's value is a word, not an operator
/// that takes the program for its target.
#[test]
fn a_quoted_operator_as_a_wrappers_option_value_is_a_word_and_held() {
    purlis_core::unsteered!();
    held(&[
        "env -u '<' gh >/dev/null pr merge 5",
        "env -u '<' gh 2>&1 pr merge 5",
        "env -u '<<<' gh >/dev/null pr merge 5",
        "exec -a '<' gh >/dev/null pr merge 5",
        "sudo -u '<' gh 2>/dev/null pr merge 5",
        "env -C '<' gh 2>/dev/null pr merge 5",
        "env -u '<' gh >/dev/null api -X PUT repos/o/r/pulls/5/merge",
        "env -u '<' sh >/dev/null -c 'gh pr merge 5'",
        "- env -u '<' gh pr merge 5",
    ]);
}

/// Round 5, sibling 1: the value of `-R o/r` is no noun or verb, so a redirection before the verb
/// is stripped wherever it stands.
#[test]
fn a_redirection_after_the_repo_flag_stands_in_no_word_count() {
    purlis_core::unsteered!();
    held(&[
        "gh -R o/r pr </dev/null merge 5",
        "gh pr -R o/r </dev/null merge 5",
        "gh pr --repo o/r <<<x merge 5",
        "gh pr -R o/r {fd}</dev/null merge 5",
        "glab mr -R o/r </dev/null merge 5",
        "glab -R o/r mr </dev/null merge 5",
    ]);
}

/// Round 5, sibling 2: the words are counted from where the program really is, past every option
/// value of the wrappers in front of it.
#[test]
fn a_wrapper_with_several_option_values_places_the_program_where_it_is() {
    purlis_core::unsteered!();
    held(&[
        "env -u A -u B gh </dev/null pr merge 5",
        "sudo -u root -g wheel gh </dev/null pr merge 5",
        "timeout -s KILL 5 gh </dev/null pr merge 5",
        "env -C /tmp -u A gh </dev/null pr merge 5",
        "env -u A -u B gh </dev/null api -X PUT repos/o/r/pulls/5/merge",
        "env -u A -u B gh <<'EOF' api graphql --input -\n{\"query\":\"mutation { mergePullRequest(input:{pullRequestId:\\\"x\\\"}) { clientMutationId } }\"}\nEOF",
        "sudo -u root -g wheel gh <<'EOF' api graphql --input -\n{\"query\":\"mutation { mergePullRequest(input:{pullRequestId:\\\"x\\\"}) { clientMutationId } }\"}\nEOF",
        "timeout -s KILL 5 gh <<'EOF' api graphql --input -\n{\"query\":\"mutation { mergePullRequest(input:{pullRequestId:\\\"x\\\"}) { clientMutationId } }\"}\nEOF",
        "env -C /tmp -u A gh <<'EOF' api graphql --input -\n{\"query\":\"mutation { mergePullRequest(input:{pullRequestId:\\\"x\\\"}) { clientMutationId } }\"}\nEOF",
    ]);
}

/// Round 5, sibling 3: a redirection is no alias name or expansion, and a `-` reads the stdin it
/// feeds.
#[test]
fn an_alias_set_with_a_redirection_or_stdin_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh alias set </dev/null m 'pr merge'",
        "gh alias set m <<<x 'pr merge'",
        "gh alias set m - <<<'pr merge'",
        "gh alias set m - <<'EOF'\npr merge\nEOF",
    ]);
}

/// Round 5, sibling 4: one segment can have a `-` that is zsh's precommand and another that is a
/// value, a digit that is a value and another that is a descriptor.
#[test]
fn a_dash_or_a_digit_that_is_an_option_value_and_a_redirection_together_are_held() {
    purlis_core::unsteered!();
    held(&[
        "env -u - gh 2>/dev/null pr merge 5",
        "env -u - gh >/dev/null pr merge 5",
        "env -u - gh pr 2>/dev/null merge 5",
        "env -u - gh 2>/dev/null api -X PUT repos/o/r/pulls/5/merge",
        "- env -u - gh pr merge 5",
        "nice -n 5 >/dev/null gh 2>/dev/null pr merge 5",
        "nice -n 5 >/dev/null gh 2>/dev/null api repos/o/r/pulls/5/merge $F",
        "- env -u - gh api repos/o/r/pulls/5/merge $F",
    ]);
}

/// Round 5, sibling 5: a program word that is `=gh`, an expansion, or behind a wrapper or an
/// assignment is a forge CLI that could run `api`; zsh expands `=gh` before `env` or `sudo` runs it.
#[test]
fn a_forge_program_the_reader_does_not_place_is_held_before_a_shell_filled_api_argument() {
    purlis_core::unsteered!();
    held(&[
        "=gh api repos/o/r/pulls/5/merge $F",
        "=glab api projects/:id/merge_requests/5/merge $F",
        "$G api repos/o/r/pulls/5/merge $F",
        "${GH:-gh} api repos/o/r/pulls/5/merge $F",
        "\"$(which gh)\" api repos/o/r/pulls/5/merge $F",
        "env $G api repos/o/r/pulls/5/merge $F",
        "command $G api repos/o/r/pulls/5/merge $F",
        "noglob $G api repos/o/r/pulls/5/merge $F",
        "X=1 $G api repos/o/r/pulls/5/merge $F",
        "env =gh api repos/o/r/pulls/5/merge $F",
        "env =gh pr merge 5",
        "sudo =gh pr merge 5",
        "=gh pr merge 5",
    ]);
}

/// Round 5, sibling 6: inside backticks the shell turns `\$` into `$`, in a command, an assignment
/// and an unquoted heredoc body.
#[test]
fn a_backtick_substitution_turns_an_escaped_dollar_into_an_expansion() {
    purlis_core::unsteered!();
    held(&[
        "echo `gh api repos/o/r/pulls/5/merge \\$F`",
        "x=`gh api repos/o/r/pulls/5/merge \\$F`",
        "cat <<EOF\n`gh api repos/o/r/pulls/5/merge \\$F`\nEOF",
        "cat <<EOF\nx=`gh api repos/o/r/pulls/5/merge \\$F`\nEOF",
    ]);
}

/// Round 5: the readings made to hold the shapes above hold nothing that reads.
#[test]
fn the_reads_the_round_five_readings_could_swallow_still_pass() {
    purlis_core::unsteered!();
    passes(&[
        "gh pr view 5",
        "gh pr list --state open",
        "gh api repos/o/r/pulls/5",
        "gh api \"repos/o/r/pulls?state=open\"",
        "gh api repos/o/r/pulls?state=open",
        "gh run view 123 --log",
        "gh pr checks 5",
        "glab mr view 5",
        "gh api repos/o/r/actions/runs --jq '.workflow_runs[0].id'",
        "gh pr -R o/r view 5",
        "bash -c \"gh pr view \\$N\"",
        "gh pr view 5 2>/dev/null",
        "gh pr view 5 2>&1 | head",
        "gh pr list 2>&1 | head",
        "$EDITOR file",
        "nice -n 5 </dev/null 2>&1 gh pr view 5",
        "env -u - gh 2>/dev/null pr view 5",
        "env -u '<' gh >/dev/null pr view 5",
        "env -u A -u B gh </dev/null pr view 5",
        "gh pr -R o/r </dev/null view 5",
        "env =gh pr view 5",
        "=gh pr view 5",
        "echo `gh api repos/o/r/pulls/5`",
        "sudo =gh pr list",
    ]);
}

// Round 6: one exact reading. The lexer keeps whether a word was quoted and whether it is glued to
// the one before it, so a redirection is read as the shell reads it, once, and what cannot be
// placed exactly is held.

/// Round 6, regressions from round 4 to round 5: a descriptor and a value are told apart by the
/// source, not guessed.
#[test]
fn a_digit_or_dash_that_is_a_value_next_to_a_descriptor_is_told_apart_by_the_source() {
    purlis_core::unsteered!();
    held(&[
        "timeout 3</dev/null 5 env -u '<' gh pr merge 5",
        "sudo -u a </dev/null -g b env -u '<' gh pr merge 5",
        "sudo -u a -g 3<f b nice -n 5 <>f gh pr merge 5",
        "watch -n 5 gh <<< 'a b' api repos/o/r/pulls/5/merge $F",
        "watch -n 5 gh <<<'a b' alias set --shell m 'gh pr merge'",
    ]);
}

/// Round 6, regressions from round 3 to round 4: a named descriptor, and a redirection with its
/// target, stand between the wrapper and its program.
#[test]
fn a_named_descriptor_between_a_wrapper_and_its_program_is_stripped() {
    purlis_core::unsteered!();
    held(&[
        "sudo -u a nice -n 5 >f {fd}>g gh pr merge 5",
        "if true; then nice -n 5 >f {fd}>g gh pr merge 5; fi",
        "exec -a x caffeinate -t 5 >&2 {fd}>f gh api repos/o/r/pulls/5/merge -X PUT",
    ]);
}

/// Round 6, siblings: after a leading keyword, behind several wrappers, with a quoted operator or a
/// descriptor on either side of a value.
#[test]
fn a_redirection_after_a_keyword_or_a_wrapper_chain_is_stripped_exactly() {
    purlis_core::unsteered!();
    held(&[
        "if true; then nice -n 5 >/dev/null 2>&1 gh pr merge 5; fi",
        "for p in 1 2; do nice -n 5 >/dev/null 2>&1 gh pr merge $p; done",
        "! nice -n 5 >/dev/null 2>&1 gh pr merge 5",
        "sudo -u a nice -n 5 >/dev/null 2>&1 gh pr merge 5",
        "timeout 30 nice -n 5 >/dev/null 2>&1 gh pr merge 5",
        "env -u A -u '>' gh >/dev/null pr merge 5",
        "sudo -u a -g '>' gh >/dev/null pr merge 5",
        "env -u 2>/dev/null '>' gh pr merge 5",
        "timeout </dev/null 5 env -u '<' gh pr merge 5",
        "env -u X 2>&- watch -n 5 <&0 glab mr merge 5 || true",
        "while true; do nice -n 5 2>/dev/null gh pr merge 5; done",
        "until false; do nice -n 5 2>/dev/null gh pr merge 5; done",
        "time nice -n 5 2>/dev/null gh pr merge 5",
    ]);
}

/// Round 6: a backtick the shell reads is found by the lexer's quoting, not by a scan of the text.
#[test]
fn a_quoted_backtick_flips_nothing_and_a_doubled_backslash_escapes_itself() {
    purlis_core::unsteered!();
    held(&[
        "echo '`' `gh api repos/o/r/pulls/5/merge \\$F`",
        "echo \\\\`gh api repos/o/r/pulls/5/merge \\$F`",
    ]);
    passes(&[
        "echo '`' `gh api repos/o/r/pulls/5`",
        "echo \\\\`gh api repos/o/r/pulls/5`",
    ]);
}

/// Round 6, rule B: where the words in front of a forge CLI cannot be placed exactly, the call is
/// held, and the refusal says what to do.
#[test]
fn a_prefix_that_cannot_be_walked_exactly_is_held_and_says_what_to_do() {
    purlis_core::unsteered!();
    held(&[
        // A wrapper flag no table lists may take the next word as its value.
        "env --nonesuch gh pr view 5",
        "nice --nonesuch x gh pr merge 5",
        // A wrapper no table knows.
        "unbuffer gh pr view 5",
        "busybox gh pr view 5",
        "env --nonesuch echo gh",
    ]);
    let said = release_floor_reason("env --nonesuch gh pr view 5", true).expect("a refusal");
    assert!(
        said.contains("could not tell which word runs here")
            && said.contains("put gh first in the command"),
        "{said}"
    );
    // A plain read at the start of a segment is untouched, and so is a program that only names gh.
    passes(&[
        "gh pr view 5",
        "echo gh pr merge 5",
        "git log --grep gh",
        "env -u X echo gh",
    ]);
}

/// Round 6: the reads of the brief, quoted or not, with redirections, in a loop and in a
/// substitution, still pass.
#[test]
fn the_plain_reads_of_every_round_still_pass() {
    purlis_core::unsteered!();
    passes(&[
        "gh pr view 5",
        "gh pr list --state open",
        "gh api repos/o/r/pulls/5",
        "gh api \"repos/o/r/pulls?state=open\"",
        "gh api repos/o/r/pulls?state=open",
        "gh run view 123 --log",
        "gh pr checks 5",
        "glab mr view 5",
        "gh api repos/o/r/actions/runs --jq '.workflow_runs[0].id'",
        "gh pr -R o/r view 5",
        "bash -c \"gh pr view \\$N\"",
        "gh pr view 5 2>/dev/null",
        "gh pr view 5 2>&1 | head",
        "s=$(gh api repos/o/r/pulls/5 --jq .head.sha)",
        "for p in 1 2; do gh api repos/o/r/pulls/$p --jq .title; done",
        "gh api \"repos/o/r/commits/$s/check-runs?per_page=100\" --jq '.check_runs[]|.name'",
        "nice -n 5 </dev/null 2>&1 gh pr view 5",
        "env -u - gh 2>/dev/null pr view 5",
        "env -u '<' gh >/dev/null pr view 5",
        "timeout 3</dev/null 5 env -u '<' gh pr view 5",
        "sudo -u a </dev/null -g b env -u '<' gh pr view 5",
        "if true; then nice -n 5 >/dev/null 2>&1 gh pr view 5; fi",
        "watch -n 5 gh pr view 5",
    ]);
}

/// How long the verdicts of one line take.
fn time_of(cmd: &str) -> std::time::Duration {
    let start = std::time::Instant::now();
    let _ = merge_reason(cmd);
    let _ = release_floor_reason(cmd, true);
    let _ = mergehold::held(cmd);
    start.elapsed()
}

/// Round 5 read each line sixteen ways, and `env -u - 3<f 5 >f - ` twelve times took seconds.
/// One exact reading is one pass: the line is read in time proportional to its length, nested in
/// substitutions and in an inner shell's string too.
#[test]
fn a_run_of_values_and_descriptors_is_read_in_time_proportional_to_its_length() {
    purlis_core::unsteered!();
    let bound = if cfg!(debug_assertions) {
        std::time::Duration::from_secs(4)
    } else {
        std::time::Duration::from_secs(1)
    };
    for n in [4, 8, 12, 16, 32, 64] {
        let run = "env -u - 3<f 5 >f - ".repeat(n);
        let plain = format!("{run}gh pr view 5");
        let nested = format!("echo $(echo $({run}gh pr view 5))");
        let inner = format!("bash -c '{run}gh pr view 5'");
        let merging = format!("{run}gh pr merge 5");
        for cmd in [&plain, &nested, &inner] {
            let took = time_of(cmd);
            assert!(took < bound, "n = {n}: {took:?} for {} chars", cmd.len());
        }
        assert!(time_of(&merging) < bound, "n = {n}: a merge took too long");
        // The wrappers in front of a call that could merge are read in the same time.
        let held_line = format!("{}gh pr merge 5", "nice -n 5 >f {fd}>g ".repeat(n));
        assert!(
            time_of(&held_line) < bound,
            "n = {n}: wrappers took too long"
        );
        assert!(merge_reason(&held_line).is_some(), "not held at n = {n}");
    }
}

/// zsh reads a `..` inside an unquoted brace as a range even where the dots are quoted or
/// escaped, or a double-quoted expansion gives them, and a range from a character to itself is
/// that character, so the word may be a flag. bash keeps each literal; the hold reads the line
/// as either shell may (#9562's second review).
#[test]
fn a_brace_whose_range_dots_are_quoted_or_escaped_is_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api repos/o/r/pulls/5/merge {-'..'-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-.\\.-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-\\.\\.-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-'.'.-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-.'.'-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-'.''.'-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-\".\".-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-'..'-}X PUT",
        "gh api repos/o/r/pulls/5/merge {-'..'-}-method=PUT",
        "gh api repos/o/r/pulls/5/merge {-'..'-}XPUT --jq '{a,b}'",
        "gh api repos/o/r/pulls/5/merge {-'..'-}{X'..'X}PUT",
        "gh api repos/o/r/pulls/5/merge ''{-'..'-}XPUT",
        "gh api repos/o/r/pulls/5/m{e'..'e}rge {-'..'-}XPUT",
        "x=..; gh api repos/o/r/pulls/5/merge {-\"$x\"-}XPUT",
        "glab api projects/p/merge_requests/5/merge {-'..'-}XPUT",
        "x=$(gh api repos/o/r/pulls/5/merge {-'..'-}XPUT)",
        "eval 'gh api repos/o/r/pulls/5/merge {-'\\''..'\\''-}XPUT'",
        "zsh -c \"gh api repos/o/r/pulls/5/merge {-'..'-}XPUT\"",
        "zsh -c 'gh api repos/o/r/pulls/5/merge {-.\\.-}XPUT'",
        "bash -c \"gh api repos/o/r/pulls/5/merge {-'..'-}XPUT\"",
        "zsh <<'EOF'\ngh api repos/o/r/pulls/5/merge {-'..'-}XPUT\nEOF",
        "env gh api repos/o/r/pulls/5/merge {-'..'-}XPUT",
        "command gh api repos/o/r/pulls/5/merge {-'..'-}XPUT",
        "noglob gh api repos/o/r/pulls/5/merge {-'..'-}XPUT",
        "time gh api repos/o/r/pulls/5/merge {-'..'-}XPUT",
    ]);
}

/// A quoted comma, a quoted brace, and quoted dots outside a brace or that make no `..` are
/// literal text in both shells.
#[test]
fn a_quoted_comma_or_dots_outside_a_brace_stay_literal() {
    purlis_core::unsteered!();
    passes(&[
        "gh api 'repos/o/r/compare/main..feature'",
        "gh api repos/o/r/compare/'main...feature' --jq '.commits[].sha'",
        "gh api repos/o/r/pulls/5/merge '{'-..-}XPUT",
        "gh api repos/o/r/pulls/5/merge {-..-'}'XPUT",
        "gh api repos/o/r/pulls/5/merge '{-..-}'XPUT",
        "gh api repos/o/r/pulls/5/merge {-XPUT','x}",
        "gh api repos/o/r/pulls/5/merge {-'.x.'-}XPUT",
    ]);
}

/// With zsh's `BRACE_CCL` on, a brace with no comma expands to its characters, so `{-}` is a
/// `-` and `{m}erge` is `merge`. A line that names the option in any spelling, or sets zsh
/// options at all, may turn it on, there or in a zsh it runs: there a brace with no comma is
/// read as an expansion (#9562's second review).
#[test]
fn a_commaless_brace_is_held_where_the_line_may_turn_brace_ccl_on() {
    purlis_core::unsteered!();
    held(&[
        "setopt braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt braceccl; gh api repos/o/r/pulls/5/merge {-}{X}{P}{U}{T}",
        "setopt braceccl; gh api repos/o/r/pulls/5/merge {-}X PUT",
        "setopt braceccl; gh api repos/o/r/pulls/5/merge {-}-method=PUT",
        "setopt braceccl; gh api repos/o/r/pulls/5/{m}erge -X PUT",
        "setopt braceccl; gh api -X PUT repos/o/r/pulls/5/{m}erge",
        "set -o braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt brace_ccl; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt BRACECCL; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt 'brace''ccl'; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "options[braceccl]=on; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "emulate zsh -o braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt $o; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt braceccl\ngh api repos/o/r/pulls/5/merge {-}XPUT",
        "zsh -o braceccl -c 'gh api repos/o/r/pulls/5/merge {-}XPUT'",
        "zsh --braceccl -c 'gh api repos/o/r/pulls/5/merge {-}XPUT'",
        "zsh -c 'setopt braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT'",
        "eval 'setopt braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT'",
        "setopt braceccl; x=$(gh api repos/o/r/pulls/5/merge {-}XPUT)",
        "setopt braceccl; env gh api repos/o/r/pulls/5/merge {-}XPUT",
        "zsh -o braceccl <<'EOF'\ngh api repos/o/r/pulls/5/merge {-}XPUT\nEOF",
        "setopt braceccl; glab api projects/p/merge_requests/5/merge {-}XPUT",
    ]);
}

/// Where the line does not touch zsh's options, a brace with no comma is a placeholder or text
/// as before, and a quoted one stays literal with the option on.
#[test]
fn a_commaless_brace_passes_where_brace_ccl_stays_off() {
    purlis_core::unsteered!();
    passes(&[
        "gh api repos/{owner}/{repo}/pulls",
        "gh api -X PATCH repos/{owner}/{repo}/pulls/5 -f title=x",
        "gh api graphql -F owner={owner} -f query='query{viewer{login}}'",
        "setopt braceccl; gh api repos/o/r/pulls --jq '{a}'",
        "setopt braceccl; gh api repos/{owner}/{repo}/pulls",
    ]);
}

/// A body, a message or a filter that names a setter of zsh's options is data to the program it
/// is handed to, and turns nothing on: a call that fills in `{owner}` beside one passes
/// (#9584's review). A setter's own word, or a line that may run that data in the shell itself,
/// still turns the reading on.
#[test]
fn a_data_programs_words_leave_brace_ccl_off() {
    purlis_core::unsteered!();
    passes(&[
        "gh api -X POST repos/{owner}/{repo}/issues/5/comments -f body='Run setopt extendedglob first'",
        "gh api -X PATCH repos/{owner}/{repo}/pulls/5 -f body=\"We emulate the old behaviour\"",
        "gh api repos/{owner}/{repo}/issues -f title='BRACE_CCL is a zsh option' -f body=x",
        "gh api --paginate repos/{owner}/{repo}/issues -F per_page=100 --jq '.options[0]'",
        "gh api -X PUT repos/{owner}/{repo}/contents/a.md -f message='set -o | grep vi' -f content=aGk= -f branch=x",
        "x=$(gh api repos/{owner}/{repo}/pulls/5 -f body='unsetopt nomatch' --jq .number); echo \"$x\"",
        "gh api repos/{owner}/{repo}/issues/5/labels -f 'labels[]=bug' -f note='options = none'",
        "gh api -X POST repos/{owner}/{repo}/issues/5/comments -F body=@b.md && echo 'Run setopt x'",
    ]);
    held(&[
        "eval \"echo 'setopt braceccl'\"; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "gh() { setopt \"$@\"; }; gh braceccl; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "alias g=setopt; g braceccl\ngh api repos/o/r/pulls/5/merge {-}XPUT",
        "setopt $(jq -rn '\"braceccl\"'); gh api repos/o/r/pulls/5/merge {-}XPUT",
        ". <(jq -rn '\"setopt braceccl\"'); gh api repos/o/r/pulls/5/merge {-}XPUT",
        "gh api x -f b='setopt braceccl' --jq .b | source /dev/stdin; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "printf -v 'options[braceccl]' on; gh api repos/o/r/pulls/5/merge {-}XPUT",
        "echo 'setopt braceccl' > f; . ./f; gh api repos/o/r/pulls/5/merge {-}XPUT",
    ]);
}
