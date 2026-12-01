// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A merge whose words the shell joins or splits at run time is held** (#7750, #7751), at the
//! merge hold's seam: [`floorguard::merge_reason`].
//!
//! The merge guard reads a command by its words. The shell splits a word at an expansion of
//! `IFS`, and splits a value it fills into a program word into the program and its first words.
//! Where the guard cannot read those words as the shell will, it treats the command as a merge
//! (fails closed), as it does a `$var` in an endpoint. A value the line cannot set (the
//! environment the command started with) is read as before, so `$EDITOR notes.md` and
//! `cargo test $ARGS` pass.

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
