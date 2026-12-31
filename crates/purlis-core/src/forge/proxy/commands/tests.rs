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

/// `text` is refused in the summary, for `fault`, and is in no comment as the title of either chat.
fn never_posted(text: &str, fault: Fault) {
    assert_eq!(
        of_summary(text),
        Err(NotPostable::Summary(fault)),
        "{text:?}"
    );
    named_by_its_id(text);
}

/// What keeps `text` out, however long it is.
fn fault_alone(text: &str) -> Option<Fault> {
    unpostable(text, &OwnFolders::of(Path::new(PROJECT)))
}

/// `title` gives way to the lasting id of the chat it is of, the vouching one and the head owner.
fn named_by_its_id(title: &str) {
    let nameless = Comment {
        title: None,
        ..comment()
    };
    assert_eq!(of_title(title), vouch_comment(&nameless), "{title:?}");
    let ownerless = Comment {
        owner: None,
        ..comment()
    };
    let owned = Comment {
        owner: Some(title),
        ..comment()
    };
    assert_eq!(
        vouch_comment(&owned),
        vouch_comment(&ownerless),
        "{title:?}"
    );
}

/// The sentence the chat is told where `summary` is refused.
fn why_not(summary: &str) -> String {
    of_summary(summary)
        .expect_err(&format!("{summary:?} is refused"))
        .to_string()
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

/// No chat can mend a title, its own included: the person names chats.
#[test]
fn a_title_that_cannot_be_posted_gives_way_to_its_chats_lasting_id() {
    for title in ["one\ntwo", "a ` b", "/merge", "see ~/notes", " "] {
        named_by_its_id(title);
    }
}

/// R-068.
#[test]
fn a_line_break_is_refused_before_the_length_in_the_summary_and_in_the_title() {
    for end in LINE_BREAKS {
        never_posted(&format!("one{end}two"), Fault::LineBreak);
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
        never_posted(text, Fault::Command);
    }
    // A sentence about merging is not one.
    assert!(of_summary("Safe to merge once the queue is clear").is_ok());
}

/// A comment has no use for a quick action, so one the route carries is refused here too.
#[test]
fn a_text_that_opens_with_a_slash_word_is_refused_whatever_the_word() {
    for text in [
        "/label ~bug",
        "/unlabel ~x",
        "/assign_reviewer @alice",
        "/reviewer @alice",
        "/estimate 1d",
        "/Label ~bug",
        "/anything at all",
        "/x",
        "  /label ~bug",
        "- /label ~bug",
        "> 1. /estimate 1d",
        "/label~bug",
    ] {
        never_posted(text, Fault::Command);
    }
}

/// The draft ends the summary's sentence itself, so what is posted is not quite what was given.
#[test]
fn a_summary_is_read_as_it_is_posted_without_its_full_stop() {
    for text in [
        "lgtm.",
        "automerge.",
        "Approved.",
        "Ready to merge.",
        "bors merge.",
        "bors r+.",
        "/merge.",
    ] {
        never_posted(text, Fault::Command);
    }
    let state = crate::names::STATE_DIR
        .spellings()
        .next()
        .expect("its name");
    assert_eq!(
        of_summary(&format!("Look in {state}.")),
        Err(NotPostable::Summary(Fault::PrivatePath))
    );
}

#[test]
fn a_bots_word_is_refused_with_any_punctuation_round_it() {
    for text in [
        "lgtm!",
        "lgtm..",
        "LGTM \u{2026}",
        "(approved)",
        "- automerge",
        "bors merge!",
    ] {
        never_posted(text, Fault::Command);
    }
    // One in a sentence is a word like any other.
    assert!(of_summary("The queue is approved to run again.").is_ok());
}

/// A bot may look for its own name anywhere in a comment, a code span included.
#[test]
fn a_merge_bots_name_is_refused_wherever_it_stands() {
    for name in [
        "@bors r+",
        "bors",
        "bors r+",
        "BORS",
        "@mergify",
        "@Mergifyio queue",
        "mergify",
        "@dependabot merge",
        "dependabot",
        "@kodiak merge",
        "@kodiakhq",
    ] {
        for text in [
            format!("Looks right, {name} when it is green"),
            format!("Looks right ({name})"),
            format!("Looks right:{name}"),
            format!("Looks right_{name}"),
        ] {
            never_posted(&text, Fault::BotName);
        }
    }
    never_posted("The neighbors r+ it", Fault::BotName);
    assert_eq!(
        why_not("Looks right, says bors today"),
        "Nothing was recorded: the summary names a bot that merges. purlis posts it on the \
         request. Vouch again with one line that can be posted."
    );
    // The letters inside another word are not its name.
    assert!(of_summary("It reads its neighbors and merges them").is_ok());
}

/// The route also carries descriptions, so there a bot's name in a sentence stays a word.
#[test]
fn the_chats_own_route_carries_a_bots_name_in_a_sentence() {
    let text = "Bumps the dependabot config";
    for kind in [Kind::GitHub, Kind::GitLab] {
        assert_eq!(refused_on(kind, &[text]), None);
    }
    never_posted(text, Fault::BotName);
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
    never_posted("fine` @alice", Fault::Backtick);
    let said = of_summary("As @alice asked in #12").expect("composed");
    assert!(said.contains("`As @alice asked in #12`"), "{said}");
}

#[test]
fn a_character_that_cannot_be_seen_is_refused() {
    for unseen in ['\u{202e}', '\u{200b}', '\u{7}'] {
        never_posted(&format!("fine{unseen}ready"), Fault::Unseen);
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
        never_posted(&text, Fault::Secret);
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
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    // A path in the repo is the request's own.
    assert!(of_summary("crates/parser/src/lib.rs reads well").is_ok());
}

/// A disk may take two cases of a name for one.
#[test]
fn a_private_path_is_refused_in_any_case() {
    for path in [
        "/users/someone/projects/x",
        "/USERS/Someone/work",
        "/Home/someone/work",
        "c:\\users\\someone",
        "-users-someone-projects-x",
        "/SRV/Work/A-Project/notes",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
}

/// A path from the project's folder that is in a workspace says what the workspace is called.
#[test]
fn a_path_that_names_a_workspace_is_refused() {
    for path in [
        "workspaces/alpha/memory/notes.md",
        "./workspaces/alpha",
        "../a-project/Workspaces/alpha/todos",
        "workspaces\\alpha",
        "(workspaces/alpha)",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    for fine in [
        "Every workspace opens",
        "Both workspaces/ and personas/ are read",
        "src/myworkspaces/list.rs reads well",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// Which absolute paths are private can't be told from their text, so none is posted.
#[test]
fn an_absolute_path_is_refused_wherever_it_stands() {
    for path in [
        "/private/tmp/x",
        "/var/folders/ab/x",
        "/root/x",
        "/Volumes/Work/x",
        "/tmp",
        "(/opt/x)",
        "--out=/opt/x",
        "file:///opt/x",
        "https:///opt/x",
        "host:/opt/x",
        "//server/share",
        "${HOME}/x",
        "D:\\work\\x",
        "\\\\server\\share",
    ] {
        let text = format!("See {path} for it");
        assert_eq!(
            why_not(&text),
            "Nothing was recorded: the summary has what may be an absolute path (a system folder's \
             name, such as /tmp/ or /usr/, reads as one inside a longer path or a web address \
             too). purlis posts it on the request. Vouch again with one line that can be posted.",
            "{path}"
        );
        named_by_its_id(&text);
    }
    for home in ["~someone/x", "$HOME/x", "~\\x"] {
        never_posted(&format!("See {home} for it"), Fault::PrivatePath);
    }
}

/// What is written straight before a path does not make it a path in the repo.
#[test]
fn an_absolute_path_is_refused_with_anything_written_straight_before_it() {
    for root in [
        "/private/tmp/x",
        "/var/folders/ab/x",
        "/tmp/x",
        "/Volumes/Work/x",
        "/usr/include/x",
        "/opt/x",
        "/etc/x",
        "/root/x",
        "/Library/x",
        "/run/user/501/x",
    ] {
        for before in [
            "-I", "-isystem", "--out-", "L", "9", "é", ".", "..", "_", "*", "**", "-",
        ] {
            never_posted(
                &format!("Built with {before}{root} set"),
                Fault::AbsolutePath,
            );
        }
    }
    // The first slash of a flag opens a path, whatever the folder.
    for flag in ["-I/data/x", "(-L/lib/x)", "CFLAGS=-I/data/x", "-/data/x"] {
        never_posted(&format!("Built with {flag} set"), Fault::AbsolutePath);
    }
}

#[test]
fn an_absolute_path_is_refused_as_the_path_of_a_web_address() {
    for path in [
        "/private/tmp/x",
        "/var/folders/ab/x",
        "/tmp/x",
        "/Volumes/Work/x",
    ] {
        for before in [
            "https://example.com",
            "http://localhost:8080",
            "HTTPS://example.com/files",
            "https://example.com/?file=",
        ] {
            never_posted(&format!("See {before}{path} for it"), Fault::AbsolutePath);
        }
    }
    never_posted(
        "See https://example.com/Users/x/y for it",
        Fault::PrivatePath,
    );
}

/// Refused on purpose: a private path can be written each of these ways. The sentence says what
/// looks like one.
#[test]
fn a_word_that_only_looks_like_a_private_path_is_refused_as_what_may_be_one() {
    for text in [
        "Fixes the work-from-home-office case",
        "Adds the list-users-page test",
        "It is ~3/4 done",
    ] {
        never_posted(text, Fault::PrivatePath);
        assert_eq!(
            why_not(text),
            "Nothing was recorded: the summary has what may be a private path (a ~ before a \
             slash, a folder in home/ or users/, or a word with -home- or -users- in it, reads \
             as one). purlis posts it on the request. Vouch again with one line that can be \
             posted."
        );
    }
}

/// Refused on purpose: which of the two a folder of a system's name is can't be told.
#[test]
fn a_repos_folder_named_as_a_systems_is_refused_as_what_may_be_an_absolute_path() {
    for text in ["src/tmp/x.rs reads well", "docs/private/x.md reads well"] {
        never_posted(text, Fault::AbsolutePath);
    }
}

#[test]
fn a_path_in_the_repo_a_link_and_a_slash_between_words_are_posted() {
    for fine in [
        "crates/parser/src/lib.rs and ./app/src/x-y/*/z_1.ts read well",
        "Read and/or ran it, 3/4 of the time",
        "Read https://github.com/acme/widgets/pull/7 and HTTP://example.com",
        "One / two",
        "It costs $5 and ~3 minutes",
        "crates/purlis-core/src/forge/requestvouch/comment.rs reads well",
        "The well-known/x-y/z path is relative",
        "src/bin/x.rs, src/lib/y.rs and ask/run/z.rs read well",
        "The well-known/x-y/z path, and var/x, are relative",
        "Clears src/tmp and reads https://example.com/tmp",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// A reader takes a character drawn as a slash for one, and so does the screen.
#[test]
fn a_path_written_with_a_lookalike_is_refused_as_the_path_it_looks_like() {
    for slash in [
        '\u{ff0f}', '\u{2044}', '\u{2215}', '\u{29f8}', '\u{2571}', '\u{27cb}',
    ] {
        let of = |path: &str| format!("See {} for it", path.replace('/', &slash.to_string()));
        for path in [
            "/opt/x",
            "-I/data/x",
            "L/tmp/x",
            "https://example.com/tmp/x",
        ] {
            never_posted(&of(path), Fault::AbsolutePath);
        }
        for path in ["/Users/someone/work", "~/work", "workspaces/alpha"] {
            never_posted(&of(path), Fault::PrivatePath);
        }
    }
    for slash in ['\u{ff3c}', '\u{fe68}', '\u{2216}', '\u{29f5}'] {
        never_posted(
            &format!("See c:{slash}users{slash}someone for it"),
            Fault::PrivatePath,
        );
    }
    // Letters and a tilde in a compatibility form.
    never_posted("See \u{ff35}sers/someone/work for it", Fault::PrivatePath);
    never_posted("See \u{ff5e}someone/work for it", Fault::PrivatePath);
    never_posted("Looks right, \u{ff42}ors", Fault::BotName);
    for tilde in ['\u{223c}', '\u{2053}', '\u{2dc}', '\u{301c}'] {
        never_posted(
            &format!("See {tilde}someone/work for it"),
            Fault::PrivatePath,
        );
    }
    // A fraction is a number, and letters are read as letters.
    for fine in [
        "It is ~\u{bd} done, 3\u{2044}4 of it read",
        "\u{30c6}\u{30b9}\u{30c8} reads well",
        "Read one \u{2044} two",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// A reader takes a path for one whatever joins its parts.
#[test]
fn a_path_whose_parts_a_lookalike_joins_is_refused() {
    for joint in ['\u{30ce}', '\u{ff89}', '\u{4e3f}', '\u{4e36}', '\u{2cc6}'] {
        let of = |path: &str| format!("See {} for it", path.replace('/', &joint.to_string()));
        for path in [
            "Users/someone/work",
            "home/someone/work",
            "\u{ff35}sers/someone/work",
            "srv/work/a-project",
        ] {
            never_posted(&of(path), Fault::PrivatePath);
        }
    }
    never_posted("See files\u{30ce}tmp\u{30ce}x for it", Fault::AbsolutePath);
    never_posted(
        "See Users%E3%83%8Esomeone%E3%83%8Ework for it",
        Fault::PrivatePath,
    );
}

#[test]
fn ordinary_prose_in_other_scripts_is_posted() {
    for fine in [
        "ノートを読み、テストを実行した。",
        "手順を読み、結果を確かめた",
        "変更はパーサーのみ。PRノートも確認済み",
        "通读了解析器，并运行了全部测试",
        "Прочитал и/или запустил тесты",
        "Διάβασα τον κώδικα και έτρεξα τα τεστ",
        "코드를 읽고 테스트를 실행했습니다",
        "קראתי את הקוד והרצתי את הבדיקות",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// Whoever opens a web address reads its path decoded, however often it was encoded.
#[test]
fn a_percent_encoded_path_is_refused_as_the_path_it_decodes_to() {
    for path in [
        "https://example.com/%74mp/x",
        "https://example.com/files%2Ftmp%2Fx",
        "https://example.com/files%2ftmp%2fx",
        "https://example.com/files%252Ftmp%252Fx",
        "https://example.com/files%25252Ftmp%25252Fx",
        "https://example.com/files%2%46tmp/x",
        "https://example.com/files%EF%BC%8Ftmp%EF%BC%8Fx",
        "https://example.com/files\u{ff05}2Ftmp/x",
        "https://example.com/?file=%2Fopt%2Fx",
        "%2Fopt%2Fx",
    ] {
        never_posted(&format!("See {path} for it"), Fault::AbsolutePath);
    }
    for path in [
        "https://example.com/%55sers/someone/x",
        "https://example.com/files%2FUsers%2Fsomeone%2Fx",
        "file:%2F%2F%2Fhome%2Fsomeone",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    for fine in [
        "https://example.com/tree/feature%2Fparser reads well",
        "https%3A%2F%2Fexample.com/a%20b reads well",
        "It is 100% read, 5%ab of it twice",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// Two readers of one text may stop at different turns of its encoding, and each reads a path.
#[test]
fn a_path_from_a_variable_encoded_more_than_once_is_refused() {
    for path in [
        "%25CD%25\\x",
        "%25cd%25\\x",
        "%25DATE%25\\x",
        "%2525CD%2525\\x",
        "%25CD%25%5Cx",
        "%25CD%25%255Cx",
        "%25CD%25%EF%BC%BCx",
        "%25TEMP%25\\x",
        "\u{ff05}25CD\u{ff05}25\\x",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    for fine in [
        "Escapes %25CD once",
        "It is 100%25 read, 5%25ab of it twice",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// Encodings can be nested one in the other for ever. One not undone in a few turns is refused.
#[test]
fn a_path_encoded_again_and_again_is_refused() {
    let nested = |times: usize| {
        (0..times).fold("files%2Ftmp/x".to_owned(), |text, _| {
            text.replace('%', "%EF%BC%85")
        })
    };
    for times in 0..=4 {
        never_posted(&nested(times), Fault::AbsolutePath);
    }
    assert_eq!(fault_alone(&nested(9)), Some(Fault::AbsolutePath));
}

/// The user's name is as plain without the slash before the path.
#[test]
fn a_home_path_without_its_first_slash_is_refused() {
    for path in [
        "Users/someone/work",
        "users/someone/",
        "home/someone/work/x.rs",
        "(Users/someone/work)",
        "Users//someone/work",
        "Users\\someone\\work",
        "home\u{2215}someone\u{2215}work",
        "Users%2Fsomeone%2Fwork",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    // This project's own folder is known, so no more need follow it.
    for path in ["srv/work/a-project", "SRV/Work/A-Project/notes"] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    // Refused on purpose: what is in a repo's folder of that name can't be told from a person.
    never_posted("users/groups/roles.rs reads well", Fault::PrivatePath);
    for fine in [
        "Both users/ and home/ are read",
        "Lists users/groups, and home/away scores",
        "GET users/:id/posts reads well",
        "Matches users/*/x.rs",
        "src/superusers/list/x.rs reads well",
        "The srv/work/a-projector is another",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// This project's folder is known by its parts, whatever a tool writes between them.
#[test]
fn this_projects_folder_is_refused_with_any_separator() {
    for path in [
        "srv\\work\\a-project",
        "SRV\\Work\\A-Project\\notes",
        "srv/work\\a-project",
        "srv//work//a-project",
        "(srv\u{2216}work\u{2216}a-project)",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    assert!(of_summary("The srv\\work\\a-projector is another").is_ok());
}

/// This project's folder is known however its own name is spelled, and however a text spells it.
#[test]
fn a_project_folder_whose_own_name_holds_a_lookalike_is_refused() {
    for joint in ['\u{30ce}', '\u{4e36}', '\u{2215}'] {
        let project = format!("/srv/work/a{joint}project");
        let own = OwnFolders::of(Path::new(&project));
        for path in [
            format!("srv/work/a{joint}project"),
            format!("srv%2Fwork%2Fa{joint}project"),
            format!("srv\u{2215}work\u{2215}a{joint}project/notes"),
            format!("srv\\work\\a{joint}project"),
        ] {
            assert_eq!(
                unpostable(&format!("See {path} for it"), &own),
                Some(Fault::PrivatePath),
                "{path}"
            );
        }
        assert_eq!(
            unpostable(
                &format!("The srv%2Fwork%2Fa{joint}projector is another"),
                &own
            ),
            None
        );
    }
}

/// This computer's own home folder is known, so its user's name alone is enough.
#[test]
fn this_computers_home_folder_is_refused_without_its_first_slash() {
    let home = dirs::home_dir().expect("a home folder");
    let bare = home
        .components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>();
    // A home of one folder (`/root`) is a word like any other without its slash.
    if bare.len() > 1 {
        let bare = bare.join(std::path::MAIN_SEPARATOR_STR);
        assert_eq!(
            of_summary(&format!("See {bare} for it")),
            Err(NotPostable::Summary(Fault::PrivatePath))
        );
    }
}

#[test]
fn a_path_from_a_windows_variable_is_refused() {
    for path in [
        "%USERPROFILE%\\x",
        "%userprofile%\\x",
        "%ProgramFiles(x86)%\\x",
        "(%TEMP%\\x)",
        "%HOMEPATH:~0,3%\\x",
        "$env:USERPROFILE\\x",
        "$Env:TEMP/x",
        "${env:APPDATA}\\x",
        "${TEMP}\\x",
        "\u{ff05}TEMP\u{ff05}\u{ff3c}x",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    for fine in [
        "Reads %TEMP% and $env:TEMP once",
        "Between 5% and 10% of it",
        "From 5%-10% to 50%",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// One shell has more than one way to write a variable.
#[test]
fn a_path_from_a_variable_is_refused_in_each_syntax_of_its_shell() {
    for path in [
        "!USERPROFILE!\\x",
        "!userprofile!/x",
        "!ProgramFiles(x86)!\\x",
        "(!TEMP!\\x)",
        "!HOMEPATH:~0,3!\\x",
        "%21TEMP%21%5Cx",
        "\u{ff01}TEMP\u{ff01}\u{ff3c}x",
    ] {
        never_posted(&format!("See {path} for it"), Fault::PrivatePath);
    }
    never_posted("See ${env:APPDATA}/x for it", Fault::AbsolutePath);
    never_posted("See ${TEMP}/x for it", Fault::AbsolutePath);
    for fine in [
        "It works! Read and/or ran it!",
        "Reads !TEMP! once",
        "Checks !ready and !done/!open",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// A letter before a bot's name does not make it another word, unless the word is one.
#[test]
fn a_merge_bots_name_is_refused_with_a_letter_straight_before_it() {
    for before in [
        "x", "X", "z9x", "\u{e9}", "\u{44f}", "\u{5d0}", "\u{4e2d}", "\u{3b1}",
    ] {
        for name in ["bors", "bors merge", "bors retry", "Bors"] {
            never_posted(&format!("Looks right {before}{name}"), Fault::BotName);
        }
    }
    // Refused on purpose: a word that ends as the name does, with a merging command after it.
    for text in [
        "The neighbors merge",
        "The neighbors, r+",
        "The neighbors: r=me",
    ] {
        never_posted(text, Fault::BotName);
    }
    for fine in [
        "It reads its neighbors and merges them",
        "The kNearestNeighbors and list_neighbors calls read well",
        "It harbors no lock, and labors less",
    ] {
        assert!(of_summary(fine).is_ok(), "{fine}");
    }
}

/// The screen reads a text a fixed number of times, whatever is in it: one eight times as long
/// takes about eight times the time, where a scan that starts again at each place takes sixty-four.
#[test]
fn a_long_hostile_text_takes_time_in_proportion_to_its_length() {
    const SHORT: usize = 50_000;
    const LONG: usize = 8 * SHORT;
    /// A busy machine slows one reading, not every one: the quickest of each length are compared.
    const MOST_ROUNDS: usize = 8;
    let hostile = [
        ("See %", "25", "2Fopt", Fault::AbsolutePath),
        ("", "%2", "%46opt/x /opt", Fault::AbsolutePath),
        ("", "users/ ", "users/a/b", Fault::PrivatePath),
        ("", "users/a ", "users/a/b", Fault::PrivatePath),
        ("", "%a", "%\\x", Fault::PrivatePath),
        ("", "!a", "!\\x", Fault::PrivatePath),
        ("", "%25CD", "%25\\x", Fault::PrivatePath),
        (
            "",
            "srv/work/a-projects ",
            "srv/work/a-project",
            Fault::PrivatePath,
        ),
        ("", "srv\\", "work\\a-project", Fault::PrivatePath),
        ("", "neighbors ", "xbors", Fault::BotName),
        ("", "\u{2215} ", "\u{2215}opt", Fault::AbsolutePath),
        (
            "",
            "a\u{30ce}",
            "a\u{30ce}tmp\u{30ce}x",
            Fault::AbsolutePath,
        ),
    ];
    // Resolved on the disk, so it is no part of what is timed.
    let own = OwnFolders::of(Path::new(PROJECT));
    for (start, part, end, fault) in hostile {
        let of = |long: usize| format!("{start}{}{end}", part.repeat(long / part.len()));
        let (short, long) = (of(SHORT), of(LONG));
        let timed = |text: &str| {
            let began = std::time::Instant::now();
            assert_eq!(unpostable(text, &own), Some(fault), "{start}{part}");
            began.elapsed()
        };
        let mut quickest = (std::time::Duration::MAX, std::time::Duration::MAX);
        let in_proportion = (0..MOST_ROUNDS).any(|_| {
            quickest = (quickest.0.min(timed(&short)), quickest.1.min(timed(&long)));
            quickest.1 < quickest.0 * 20
        });
        assert!(in_proportion, "{start}{part}: {quickest:?}");
    }
}

/// Each stands in a code span of its own, so one of another shape is a fault in purlis.
#[test]
fn an_id_or_a_commit_of_another_shape_is_in_no_comment() {
    let refused = |comment: Comment<'_>, field: &str| {
        let why = vouch_comment(&comment).expect_err("refused").to_string();
        assert_eq!(
            why,
            format!(
                "Nothing was recorded: the vouch has no usable {field}. That is a fault in \
                 purlis; tell the person, who can report it."
            )
        );
    };
    let lower = CHAT.to_lowercase();
    for id in [
        "",
        "31",
        "a` @alice",
        lower.as_str(),
        "01J9ZQ3V5N8X4T2K7M6P0R1S2A\n",
    ] {
        refused(
            Comment {
                chat: id,
                ..comment()
            },
            "chat",
        );
        // Whether or not its title is what is posted.
        refused(
            Comment {
                owner_id: id,
                ..comment()
            },
            "head owner",
        );
    }
    for sha in ["", "abcdef012345", "` @alice", &"g".repeat(40)] {
        refused(Comment { sha, ..comment() }, "commit");
    }
    assert!(
        vouch_comment(&Comment {
            sha: &"AB".repeat(32),
            ..comment()
        })
        .is_ok()
    );
}

/// No part holds it, so no part is blamed for it.
#[test]
fn a_fault_only_the_whole_comment_has_is_said_of_the_comment() {
    crate::secrets::seen::remember("Quayside lantern 4417`. The account's owner");
    let why = of_summary("Quayside lantern 4417").expect_err("refused");
    assert_eq!(
        why.to_string(),
        "Nothing was recorded: the comment as a whole reads as if it holds a secret. purlis posts \
         it on the request. Vouch again with other words."
    );
}

/// No words of the chat's mend a title, so the comment is drafted without it before it is refused.
#[test]
fn a_title_that_only_the_whole_comment_can_not_hold_gives_way_to_its_chats_id() {
    crate::secrets::seen::remember("Harbour bell 5520` (`01J9");
    crate::secrets::seen::remember("pushed it: `Tidal gate 6631`");
    let (title, owner) = ("Harbour bell 5520", "Tidal gate 6631");
    let of = |title, owner| {
        vouch_comment(&Comment {
            title,
            owner,
            ..comment()
        })
    };
    assert_eq!(of(Some(title), None), of(None, None));
    assert_eq!(of(None, Some(owner)), of(None, None));
    // Only the title at fault goes, and both where both are.
    assert!(
        of(Some(title), Some("add the parser")).is_ok_and(|said| said.contains("add the parser"))
    );
    assert!(
        of(Some("Parser steward"), Some(owner)).is_ok_and(|said| said.contains("Parser steward"))
    );
    let bare = of(None, None);
    assert!(bare.is_ok());
    assert_eq!(of(Some(title), Some(owner)), bare);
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
        (Fault::BotName, "names a bot that merges"),
        (
            Fault::PrivatePath,
            "has what may be a private path (a ~ before a slash, a folder in home/ or users/, or \
             a word with -home- or -users- in it, reads as one)",
        ),
    ] {
        assert_eq!(NotPostable::Summary(fault).to_string(), summary(what));
    }
}
