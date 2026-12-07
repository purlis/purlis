// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A shell-filled field value on a call whose method and endpoint are both written out, and
//! whose endpoint is no merge or ref-moving one, makes no merge (#8361):
//! `gh api -X PATCH repos/o/r/issues/12 -f "milestone=$m"` sets a milestone and nothing else.
//!
//! The value must stay one word. Unquoted, `milestone=$m` is split by the shell, and `m` holding
//! `1 -X PUT` adds a method (gh's last `-X` wins) or any other flag, so the call is not the one
//! written; that form stays held, and its refusal names the quoted form that works. A variable
//! in the endpoint, the method or a field's name, and any call on a pulls, merges, git refs or
//! branch-protection path, stay held as before.

use purlis_core::floorguard::{merge_reason, release_floor_reason};
use purlis_core::mergehold;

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

fn passes(cmds: &[&str]) {
    for cmd in cmds {
        assert_eq!(mergehold::held(cmd), None, "held: {cmd}");
        assert_eq!(merge_reason(cmd), None, "a merge to the floor: {cmd}");
    }
}

#[test]
fn a_quoted_shell_filled_milestone_on_an_issue_patch_passes() {
    purlis_core::unsteered!();
    passes(&[
        "gh api -X PATCH repos/o/r/issues/12 -f \"milestone=$m\"",
        "gh api -X PATCH repos/o/r/issues/12 -F \"milestone=$m\"",
        "gh api -X PATCH repos/o/r/issues/12 -f milestone=\"$m\"",
        "gh api -X PATCH repos/o/r/issues/12 --field \"milestone=$m\"",
        "gh api -X PATCH repos/o/r/issues/12 --raw-field \"milestone=$m\"",
        "gh api --method PATCH repos/o/r/issues/12 -F \"milestone=$(gh api repos/o/r/milestones --jq '.[0].number')\"",
        "gh api -X POST repos/o/r/issues/12/labels -f \"labels[]=$L\"",
        "gh api -X POST repos/o/r/issues/12/comments -f \"body=$B\"",
        "m=55; gh api -X PATCH repos/o/r/issues/12 -F \"milestone=$m\"",
    ]);
}

#[test]
fn an_unquoted_shell_filled_field_value_stays_held_because_it_may_split_into_a_method() {
    purlis_core::unsteered!();
    // `m='1 -X DELETE'` makes `-f milestone=1 -X DELETE`: the call's method is no longer the one
    // written, and the same split can add any flag.
    held(&[
        "gh api -X PATCH repos/o/r/issues/12 -f milestone=$m",
        "gh api -X PATCH repos/o/r/issues/12 -F milestone=$m",
        "gh api -X PATCH repos/o/r/issues/12 --field milestone=$m",
        "gh api -X PATCH repos/o/r/issues/12 -fmilestone=$m",
        "gh api -X PATCH repos/o/r/issues/12 -f milestone=$(cat m)",
    ]);
}

#[test]
fn the_refusal_of_an_unquoted_field_value_names_the_quoted_form() {
    purlis_core::unsteered!();
    for (cmd, way) in [
        (
            "gh api -X PATCH repos/o/r/issues/12 -f milestone=$m",
            "`-f \"milestone=$m\"`",
        ),
        (
            "gh api -X PATCH repos/o/r/issues/12 --field milestone=$m",
            "`--field \"milestone=$m\"`",
        ),
        (
            "gh api -X PATCH repos/o/r/issues/12 -F=milestone=$m",
            "`-F \"milestone=$m\"`",
        ),
    ] {
        let said = merge_reason(cmd).expect("held");
        assert!(said.contains(way), "{way} not in: {said}");
    }
}

/// Quoting the field is named only where the whole call would then pass (#8418): beside another
/// held word, or on a merge path, the quoted form is held all the same, so naming it would send
/// the chat round in a circle. Each refusal still names the quoted form where it does pass.
#[test]
fn the_quoted_form_is_named_only_where_the_whole_call_would_then_pass() {
    purlis_core::unsteered!();
    let wrong: Vec<(&str, String)> = [
        (
            "gh api -X PATCH repos/o/r/issues/12 -f milestone=$m -f title=$T",
            "gh api -X PATCH repos/o/r/issues/12 -f \"milestone=$m\" -f title=$T",
        ),
        (
            "gh api -X PATCH repos/o/r/issues/12 -f milestone=$m --raw-field title=$(cat t)",
            "gh api -X PATCH repos/o/r/issues/12 -f \"milestone=$m\" --raw-field title=$(cat t)",
        ),
        (
            "gh api -X PUT repos/o/r/pulls/5/merge -f sha=$S",
            "gh api -X PUT repos/o/r/pulls/5/merge -f \"sha=$S\"",
        ),
        (
            "gh api -X PATCH repos/o/r/pulls/5 -f base=$B",
            "gh api -X PATCH repos/o/r/pulls/5 -f \"base=$B\"",
        ),
        (
            "gh api -X PATCH repos/o/r/git/refs/heads/main -f sha=$S",
            "gh api -X PATCH repos/o/r/git/refs/heads/main -f \"sha=$S\"",
        ),
    ]
    .into_iter()
    .filter_map(|(cmd, quoted)| {
        // The form a refusal could name is held: it is no way out.
        assert!(merge_reason(quoted).is_some(), "not held: {quoted}");
        let said = merge_reason(cmd).expect("held");
        (said.contains("Quote the field whole") || said.contains("double-quoted"))
            .then_some((cmd, said))
    })
    .collect();
    assert!(
        wrong.is_empty(),
        "names a quoted form that is held: {wrong:#?}"
    );
    // Where quoting is no way out, the refusal says to write the value out.
    let said = merge_reason("gh api -X PATCH repos/o/r/issues/12 -f milestone=$m -f title=$T")
        .expect("held");
    assert!(said.contains("Write the value out"), "{said}");
}

#[test]
fn a_shell_filled_endpoint_method_or_field_name_stays_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api -X PATCH \"repos/o/r/issues/$n\" -f \"milestone=$m\"",
        "gh api -X PATCH repos/o/r/issues/$n -f milestone=5",
        "gh api -X \"$M\" repos/o/r/issues/12 -f \"milestone=$m\"",
        "gh api -X PATCH repos/o \"-f$K=5\"",
        "gh api -X PATCH repos/o/r -f \"$K=true\"",
    ]);
}

#[test]
fn a_quoted_shell_filled_value_on_a_merge_or_ref_path_stays_held() {
    purlis_core::unsteered!();
    held(&[
        "gh api -X PUT repos/o/r/pulls/5/merge -f \"commit_title=$T\"",
        "gh api -X PATCH repos/o/r/pulls/5 -f \"base=$B\"",
        "gh api -X POST repos/o/r/merges -f \"head=$H\" -f base=main",
        "gh api -X PATCH repos/o/r/git/refs/heads/main -f \"sha=$S\"",
        "gh api -X PUT repos/o/r/branches/main/protection -f \"x=$V\"",
    ]);
}
