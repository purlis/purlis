// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The comment a vouch posts, word for word, and what keeps one from being composed (#10648).

use std::path::Path;

use super::*;
use crate::forge::requestvouch::Verdict;

const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const OWNER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";
const SHA: &str = "abcdef0123456789abcdef0123456789abcdef01";
const PROJECT: &str = "/srv/work/a-project";

fn comment() -> Comment<'static> {
    Comment {
        chat: CHAT,
        title: Some("Parser steward"),
        owner: Some("add the parser"),
        owner_id: OWNER,
        verdict: Verdict::Ready,
        sha: SHA,
        summary: "Read it through and ran its tests.",
        project: Path::new(PROJECT),
    }
}

fn of_summary(summary: &str) -> Result<String, NotPostable> {
    vouch_comment(&Comment {
        summary,
        ..comment()
    })
}

fn of_title(title: &str) -> Result<String, NotPostable> {
    vouch_comment(&Comment {
        title: Some(title),
        ..comment()
    })
}

/// `text` is refused in the summary and in the vouching chat's title, for `fault`.
fn refused_in_both(text: &str, fault: Fault) {
    assert_eq!(
        of_summary(text),
        Err(NotPostable::Summary(fault)),
        "{text:?}"
    );
    assert_eq!(of_title(text), Err(NotPostable::Title(fault)), "{text:?}");
}

/// R-074.
#[test]
fn the_two_drafts_are_these_word_for_word() {
    assert_eq!(
        vouch_comment(&comment()).as_deref(),
        Ok(
            "purlis: the chat `Parser steward` (`01J9ZQ3V5N8X4T2K7M6P0R1S2A`) said this request \
             is ready at `abcdef012345`. The chat that pushed it: `add the parser`. `Read it \
             through and ran its tests`. The account's owner has not reviewed it. This mirrors \
             purlis's record; purlis's own record decides, not this comment."
        )
    );
    assert_eq!(
        vouch_comment(&Comment {
            verdict: Verdict::NotReady,
            summary: "The lexer test fails",
            ..comment()
        })
        .as_deref(),
        Ok(
            "purlis: the chat `Parser steward` (`01J9ZQ3V5N8X4T2K7M6P0R1S2A`) said this request \
             is not ready at `abcdef012345`. The chat that pushed it: `add the parser`. `The \
             lexer test fails`. The account's owner has not reviewed it. This mirrors purlis's \
             record; purlis's own record decides, not this comment."
        )
    );
}

#[test]
fn a_chat_with_no_title_is_named_by_its_lasting_id_alone() {
    let said = vouch_comment(&Comment {
        title: None,
        owner: None,
        ..comment()
    })
    .expect("composed");
    assert!(
        said.starts_with(&format!("purlis: the chat `{CHAT}` said this request")),
        "{said}"
    );
    assert!(
        said.contains(&format!("The chat that pushed it: `{OWNER}`. ")),
        "{said}"
    );
}

/// The vouching chat can't mend the title of the chat that pushed the head.
#[test]
fn a_head_owners_title_that_cannot_be_posted_gives_way_to_its_lasting_id() {
    for title in ["one\ntwo", "a ` b", "/merge", "see ~/notes", " "] {
        let said = vouch_comment(&Comment {
            owner: Some(title),
            ..comment()
        })
        .expect("composed");
        assert!(
            said.contains(&format!("The chat that pushed it: `{OWNER}`. ")),
            "{said}"
        );
        assert!(!said.contains(title.trim()) || title == " ", "{said}");
    }
}

/// R-068.
#[test]
fn a_line_break_is_refused_before_the_length_in_the_summary_and_in_the_title() {
    for end in LINE_BREAKS {
        refused_in_both(&format!("one{end}two"), Fault::LineBreak);
        let long = format!("{}{end}", "a".repeat(MOST_SUMMARY + 1));
        assert_eq!(
            of_summary(&long),
            Err(NotPostable::Summary(Fault::LineBreak))
        );
    }
}

#[test]
fn a_summary_is_at_most_500_characters() {
    // Characters, not bytes.
    assert!(of_summary(&"é".repeat(500)).is_ok());
    assert_eq!(
        of_summary(&"é".repeat(501)),
        Err(NotPostable::Summary(Fault::TooLong(501)))
    );
    assert_eq!(of_summary("  "), Err(NotPostable::Summary(Fault::Empty)));
}

/// R-069: whichever forge the request is on, what either would act on is refused.
#[test]
fn a_quick_action_or_a_bots_command_is_refused_whichever_forge_it_is_for() {
    for text in [
        "/merge",
        "/close",
        "/milestone %next",
        "- /assign @alice",
        "bors r+",
        "@mergifyio queue",
        "@dependabot merge",
        // A label a bot merges on, as the whole of it.
        "lgtm",
        "Ready to merge",
        "automerge",
    ] {
        refused_in_both(text, Fault::Command);
    }
    // A sentence about merging is not one.
    assert!(of_summary("Safe to merge once the queue is clear").is_ok());
}

/// The proxy and the composer read a text by one function, so neither can drift from the other.
#[test]
fn a_text_is_refused_on_each_forge_as_the_route_refuses_it() {
    assert_eq!(
        refused_on(Kind::GitHub, &["fine", "bors r+"]),
        Some(Refusal::MergeCommand)
    );
    assert_eq!(
        refused_on(Kind::GitLab, &["/close", "bors r+"]),
        Some(Refusal::MergeCommand)
    );
    assert_eq!(
        refused_on(Kind::GitLab, &["fine", "/close"]),
        Some(Refusal::QuickAction)
    );
    assert_eq!(refused_on(Kind::GitHub, &["/close"]), None);
    assert_eq!(refused_on(Kind::GitLab, &["fine"]), None);
}

/// A backtick would end the code span that keeps `@alice` from being told of the comment.
#[test]
fn a_backtick_is_refused_and_a_name_is_kept_in_its_code_span() {
    refused_in_both("fine` @alice", Fault::Backtick);
    let said = of_summary("As @alice asked in #12").expect("composed");
    assert!(said.contains("`As @alice asked in #12`"), "{said}");
}

#[test]
fn a_character_that_cannot_be_seen_is_refused() {
    for unseen in ['\u{202e}', '\u{200b}', '\u{7}'] {
        refused_in_both(&format!("fine{unseen}ready"), Fault::Unseen);
    }
}

/// The comment may be on a public request.
#[test]
fn a_secret_is_never_in_a_comment_nor_in_why_there_is_none() {
    // Each built from parts, so this file holds none.
    let token = ["gh", "p_", "Ab3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
    let key = ["AK", "IA", "IOSFODNN7EXAMPLE"].concat();
    let from_a_vault = "plain-looking vault value 4417";
    crate::secrets::seen::remember(from_a_vault);
    for secret in [token.as_str(), key.as_str(), from_a_vault] {
        let text = format!("Ran it with {secret} set");
        refused_in_both(&text, Fault::Secret);
        let why = of_summary(&text).expect_err("refused").to_string();
        assert!(!why.contains(secret), "{why}");
        // A head owner's title that holds one is not posted either.
        let said = vouch_comment(&Comment {
            owner: Some(&text),
            ..comment()
        })
        .expect("composed");
        assert!(!said.contains(secret), "{said}");
    }
}

#[test]
fn a_private_path_is_never_in_a_comment() {
    let state = crate::names::STATE_DIR
        .spellings()
        .next()
        .expect("its name");
    for path in [
        format!("{PROJECT}/workspaces/alpha"),
        "/Users/someone/work".to_owned(),
        "/home/someone/work".to_owned(),
        "~/work/notes.md".to_owned(),
        format!("{state}/vaults/db.json"),
    ] {
        refused_in_both(&format!("See {path} for it"), Fault::PrivatePath);
    }
    // A path in the repo is the request's own.
    assert!(of_summary("crates/parser/src/lib.rs reads well").is_ok());
}

/// The project may be opened through a link: its folder as the disk spells it is as private.
#[cfg(unix)]
#[test]
fn a_projects_path_is_refused_through_a_link_and_as_the_disk_spells_it() {
    let dir = tempfile::tempdir().expect("a folder");
    let real = std::fs::canonicalize(dir.path())
        .expect("its path")
        .join("real");
    std::fs::create_dir(&real).expect("a project");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("a link");
    for path in [&real, &link] {
        let summary = format!("See {}/notes", path.display());
        let said = vouch_comment(&Comment {
            summary: &summary,
            project: &link,
            ..comment()
        });
        assert_eq!(said, Err(NotPostable::Summary(Fault::PrivatePath)));
    }
}

#[test]
fn each_refusal_says_what_is_wrong_and_who_can_mend_it() {
    let summary = |what: &str| {
        format!(
            "Nothing was recorded: the summary {what}. purlis posts it on the request. Vouch \
             again with one line that can be posted."
        )
    };
    for (fault, what) in [
        (Fault::Empty, "is empty"),
        (Fault::LineBreak, "has a line break"),
        (
            Fault::TooLong(612),
            "is 612 characters long, and 500 is the most",
        ),
        (Fault::Backtick, "has a backtick"),
        (Fault::Unseen, "has a character that can't be seen"),
        (Fault::Command, "has a command or a label a bot may act on"),
        (Fault::Secret, "reads as if it holds a secret"),
        (Fault::PrivatePath, "names a private path on this computer"),
    ] {
        assert_eq!(NotPostable::Summary(fault).to_string(), summary(what));
    }
    assert_eq!(
        NotPostable::Title(Fault::LineBreak).to_string(),
        "Nothing was recorded: this chat's title has a line break. purlis posts it on the \
         request. The person can rename this chat; then vouch again."
    );
}
