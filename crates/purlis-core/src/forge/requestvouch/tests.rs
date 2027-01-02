// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const PROJECT: &str = "01J0000000000000000000000A";
const CHAT: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const OTHER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";
const HOST: &str = "github.com";
const REPO_ID: u64 = 7;
const BRANCH: &str = "task/one";
const SHA: &str = "abcdef0123456789abcdef0123456789abcdef01";

/// One line as `docs/plane-format.md` gives it, spelled out here and not by the writer.
fn line(chat: &str, verdict: &str) -> String {
    format!(
        r#"{{"project_id":"{PROJECT}","host":"{HOST}","repo_id":{REPO_ID},"branch":"{BRANCH}","sha":"{SHA}","request":12,"base_ref":"main","chat":"{chat}","verdict":"{verdict}","at":"2026-12-26T00:00:00+00:00"}}"#
    )
}

fn vouch(chat: &str, verdict: Verdict) -> Vouch {
    Vouch {
        project_id: PROJECT.into(),
        host: HOST.into(),
        repo_id: REPO_ID,
        branch: BRANCH.into(),
        sha: SHA.into(),
        request: 12,
        base_ref: "main".into(),
        chat: chat.into(),
        verdict,
        at: "2026-12-26T00:00:00+00:00".into(),
    }
}

/// A config root whose record holds exactly `text`.
fn holding(text: impl AsRef<[u8]>) -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    let file = file_in(config.path());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    config
}

fn read_at(config: &Path, sha: &str) -> Result<Vec<(String, Verdict)>, Unread> {
    let found = vouched(config, PROJECT, HOST, REPO_ID, BRANCH, sha)?;
    Ok(found.into_iter().map(|v| (v.chat, v.verdict)).collect())
}

fn read(config: &Path) -> Result<Vec<(String, Verdict)>, Unread> {
    read_at(config, SHA)
}

fn unread_at(config: &Path, line: usize) -> Result<Vec<(String, Verdict)>, Unread> {
    Err(Unread {
        path: file_in(config),
        line: Some(line),
    })
}

/// What `f` answers, and what it logged.
fn logged<T>(f: impl FnOnce() -> T) -> (T, String) {
    #[derive(Clone, Default)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl io::Write for Logged {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let kept = Logged::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer({
            let kept = kept.clone();
            move || kept.clone()
        })
        .finish();
    let answer = tracing::subscriber::with_default(subscriber, f);
    let said = String::from_utf8(kept.0.lock().unwrap().clone()).unwrap();
    (answer, said)
}

#[test]
fn an_absent_record_reads_as_empty() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(read(config.path()), Ok(vec![]));
}

#[test]
fn a_record_that_is_there_and_does_not_open_as_a_file_is_unread_and_not_empty() {
    let config = tempfile::tempdir().unwrap();
    let file = file_in(config.path());
    std::fs::create_dir_all(&file).unwrap();
    assert_eq!(
        read(config.path()),
        Err(Unread {
            path: file,
            line: None
        })
    );
}

#[test]
fn a_vouch_reads_back_with_its_chat_its_request_and_its_base() {
    let config = holding(format!("{}\n", line(CHAT, "not ready")));
    assert_eq!(
        vouched(config.path(), PROJECT, HOST, REPO_ID, BRANCH, SHA),
        Ok(vec![vouch(CHAT, Verdict::NotReady)])
    );
}

#[test]
fn a_final_line_with_no_newline_is_dropped_and_logged_and_the_rest_is_read() {
    // Dropped whether or not what was written of it would parse.
    for tail in [r#"{"project_id":"01J"#.to_owned(), line(OTHER, "not ready")] {
        let config = holding(format!("{}\n{tail}", line(CHAT, "ready")));
        let (found, log) = logged(|| read(config.path()));
        assert_eq!(found, Ok(vec![(CHAT.into(), Verdict::Ready)]));
        assert!(
            log.contains("vouches.jsonl") && log.contains("line 2"),
            "{log}"
        );
    }
}

#[test]
fn any_other_line_that_does_not_parse_makes_the_record_unread_at_that_line() {
    let good = line(CHAT, "ready");
    for bad in ["{\"project_id\":", "", "[]", "{}"] {
        let config = holding(format!("{good}\n{bad}\n{good}\n"));
        assert_eq!(read(config.path()), unread_at(config.path(), 2), "{bad:?}");
    }
    // The last line too, once its newline is written; and bytes that are no text.
    let config = holding(format!("{good}\n{good}\n{{\n"));
    assert_eq!(read(config.path()), unread_at(config.path(), 3));
    let config = holding([b"\xff\xfe\n", good.as_bytes(), b"\n"].concat());
    assert_eq!(read(config.path()), unread_at(config.path(), 1));
}

#[test]
fn a_line_that_does_not_parse_makes_the_record_unread_for_every_key() {
    let config = holding(format!("{}\nnot json\n", line(CHAT, "ready")));
    assert_eq!(
        read_at(config.path(), &"0".repeat(40)),
        unread_at(config.path(), 2)
    );
}

#[test]
fn an_unknown_field_is_ignored() {
    let more = line(CHAT, "ready").replacen('{', r#"{"later":{"a":[1]},"#, 1);
    let config = holding(format!("{more}\n"));
    assert_eq!(read(config.path()), Ok(vec![(CHAT.into(), Verdict::Ready)]));
}

#[test]
fn an_unknown_verdict_makes_the_record_unread() {
    let config = holding(format!("{}\n", line(CHAT, "maybe")));
    assert_eq!(read(config.path()), unread_at(config.path(), 1));
}

#[test]
fn a_chats_latest_verdict_is_the_one_read_in_either_order() {
    for (first, last, stands) in [
        ("ready", "not ready", Verdict::NotReady),
        ("not ready", "ready", Verdict::Ready),
    ] {
        let config = holding(format!("{}\n{}\n", line(CHAT, first), line(CHAT, last)));
        assert_eq!(read(config.path()), Ok(vec![(CHAT.into(), stands)]));
    }
}

#[test]
fn each_chat_keeps_a_verdict_of_its_own() {
    let config = holding(format!(
        "{}\n{}\n{}\n",
        line(CHAT, "ready"),
        line(OTHER, "not ready"),
        line(CHAT, "ready")
    ));
    let mut found = read(config.path()).unwrap();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            (CHAT.into(), Verdict::Ready),
            (OTHER.into(), Verdict::NotReady)
        ]
    );
}

#[test]
fn the_sha_is_compared_without_case() {
    let upper = line(CHAT, "ready").replace(SHA, &SHA.to_uppercase());
    let config = holding(format!("{upper}\n{}\n", line(OTHER, "ready")));
    let both = Ok(vec![
        (CHAT.into(), Verdict::Ready),
        (OTHER.into(), Verdict::Ready),
    ]);
    assert_eq!(read_at(config.path(), SHA), both);
    assert_eq!(read_at(config.path(), &SHA.to_uppercase()), both);
}

#[test]
fn a_vouch_counts_at_its_own_project_host_repo_branch_and_sha_only() {
    let config = holding(format!("{}\n", line(CHAT, "ready")));
    let at = |project, host, repo_id, branch, sha: &str| {
        vouched(config.path(), project, host, repo_id, branch, sha)
            .unwrap()
            .len()
    };
    assert_eq!(at(PROJECT, HOST, REPO_ID, BRANCH, SHA), 1);
    assert_eq!(at("another", HOST, REPO_ID, BRANCH, SHA), 0);
    assert_eq!(at(PROJECT, "gitlab.com", REPO_ID, BRANCH, SHA), 0);
    assert_eq!(at(PROJECT, HOST, 8, BRANCH, SHA), 0);
    assert_eq!(at(PROJECT, HOST, REPO_ID, "Task/one", SHA), 0);
    assert_eq!(at(PROJECT, HOST, REPO_ID, BRANCH, &"0".repeat(40)), 0);
}

#[test]
fn a_line_with_no_base_project_or_repo_vouches_for_nothing() {
    for (is, was_changed_to) in [
        (r#""base_ref":"main","#, ""),
        (r#""base_ref":"main""#, r#""base_ref":"""#),
        (r#""base_ref":"main""#, r#""base_ref":null"#),
        (r#""repo_id":7,"#, ""),
        (&*format!(r#""project_id":"{PROJECT}","#), ""),
    ] {
        let without = line(CHAT, "ready").replace(is, was_changed_to);
        assert_ne!(without, line(CHAT, "ready"));
        let config = holding(format!("{without}\n{}\n", line(OTHER, "ready")));
        assert_eq!(
            read(config.path()),
            Ok(vec![(OTHER.into(), Verdict::Ready)]),
            "{without}"
        );
    }
}

#[test]
fn a_recorded_vouch_is_one_line_in_the_documented_form() {
    let config = tempfile::tempdir().unwrap();
    record(config.path(), &vouch(CHAT, Verdict::Ready)).unwrap();
    record(config.path(), &vouch(OTHER, Verdict::NotReady)).unwrap();
    assert_eq!(
        std::fs::read_to_string(file_in(config.path())).unwrap(),
        format!("{}\n{}\n", line(CHAT, "ready"), line(OTHER, "not ready"))
    );
}

#[test]
fn a_vouch_recorded_after_an_interrupted_one_is_read_with_the_one_before_it() {
    for tail in [r#"{"project_id":"01J"#.to_owned(), line(CHAT, "not ready")] {
        let config = holding(format!("{}\n{tail}", line(CHAT, "ready")));
        record(config.path(), &vouch(OTHER, Verdict::NotReady)).unwrap();
        assert_eq!(
            read(config.path()),
            Ok(vec![
                (CHAT.into(), Verdict::Ready),
                (OTHER.into(), Verdict::NotReady)
            ])
        );
    }
}

#[test]
fn nothing_is_recorded_in_a_record_that_does_not_read() {
    let text = format!("not json\n{}\n", line(CHAT, "ready"));
    let config = holding(&text);
    let why = record(config.path(), &vouch(OTHER, Verdict::Ready)).unwrap_err();
    let file = file_in(config.path());
    assert_eq!(
        why.to_string(),
        format!(
            "Nothing was recorded: purlis can't read its record of vouches (`{}`, line 1). \
             Only the person can repair it; tell them to run `purlis doctor`.",
            file.display()
        )
    );
    assert_eq!(std::fs::read_to_string(file).unwrap(), text);
}

#[test]
fn a_vouch_that_could_never_count_is_not_recorded() {
    let whole = vouch(CHAT, Verdict::Ready);
    for short in [
        Vouch {
            base_ref: String::new(),
            ..whole.clone()
        },
        Vouch {
            project_id: String::new(),
            ..whole.clone()
        },
        Vouch {
            chat: String::new(),
            ..whole.clone()
        },
        Vouch {
            sha: SHA[..12].into(),
            ..whole.clone()
        },
    ] {
        let config = tempfile::tempdir().unwrap();
        let why = record(config.path(), &short).unwrap_err();
        assert!(matches!(why, NotRecorded::Incomplete(_)), "{why:?}");
        assert!(!file_in(config.path()).exists());
    }
}

#[test]
fn vouches_recorded_at_once_are_all_kept() {
    let config = tempfile::tempdir().unwrap();
    std::thread::scope(|scope| {
        for n in 0..8 {
            let config = config.path();
            scope.spawn(move || {
                record(config, &vouch(&format!("chat-{n}"), Verdict::Ready)).unwrap();
            });
        }
    });
    assert_eq!(read(config.path()).unwrap().len(), 8);
}

#[cfg(unix)]
#[test]
fn the_record_is_this_users_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let config = tempfile::tempdir().unwrap();
    record(config.path(), &vouch(CHAT, Verdict::Ready)).unwrap();
    let mode = std::fs::metadata(file_in(config.path()))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// R-073.
#[test]
fn a_vouch_the_chat_already_gave_writes_nothing_and_stands() {
    let config = tempfile::tempdir().unwrap();
    let ready = vouch(CHAT, Verdict::Ready);
    let lines = || std::fs::read_to_string(file_in(config.path())).unwrap();
    assert_eq!(record(config.path(), &ready).unwrap(), Recorded::Written);
    let once = lines();

    let again = Vouch {
        sha: SHA.to_uppercase(),
        at: "2026-12-27T00:00:00+00:00".into(),
        ..ready.clone()
    };
    assert_eq!(record(config.path(), &again).unwrap(), Recorded::Stood);
    assert_eq!(lines(), once);
    // Another chat's vouch between them changes nothing of this one's.
    let other = vouch(OTHER, Verdict::NotReady);
    assert_eq!(record(config.path(), &other).unwrap(), Recorded::Written);
    assert_eq!(record(config.path(), &again).unwrap(), Recorded::Stood);
}

/// The chat's last word is what counts, so a word it took back is written again.
#[test]
fn a_vouch_that_says_anything_else_than_the_chats_last_one_is_written() {
    let config = tempfile::tempdir().unwrap();
    let ready = vouch(CHAT, Verdict::Ready);
    let steps = [
        ready.clone(),
        vouch(CHAT, Verdict::NotReady),
        ready.clone(),
        Vouch {
            request: 13,
            ..ready.clone()
        },
        Vouch {
            base_ref: "release".into(),
            ..ready.clone()
        },
        Vouch {
            sha: "0".repeat(40),
            ..ready.clone()
        },
    ];
    for step in &steps {
        assert_eq!(record(config.path(), step).unwrap(), Recorded::Written);
    }
    assert_eq!(
        std::fs::read_to_string(file_in(config.path()))
            .unwrap()
            .lines()
            .count(),
        steps.len()
    );
}

#[test]
fn a_vouch_that_was_not_recorded_says_who_can_act() {
    assert_eq!(
        NotRecorded::Incomplete("repo").to_string(),
        "Nothing was recorded: the vouch has no usable repo. That is a fault in purlis; tell the \
         person, who can report it."
    );
    assert_eq!(
        NotRecorded::Write(io::Error::other("the disk is full")).to_string(),
        "Nothing was recorded: the disk is full. Vouch again; if it fails again, tell the person."
    );
}

/// One of them moves the record, and the other finds nothing left to move: it never takes the
/// record a vouch started since.
#[test]
fn of_two_set_asides_at_once_one_moves_the_record_and_neither_a_new_one() {
    for _ in 0..20 {
        let config = holding("not json\n");
        let start = std::sync::Barrier::new(2);
        let one = || {
            start.wait();
            let moved = set_aside(config.path()).unwrap();
            if moved.is_some() {
                record(config.path(), &vouch(CHAT, Verdict::Ready)).unwrap();
            }
            moved
        };
        let moved: Vec<PathBuf> = std::thread::scope(|scope| {
            let both = [scope.spawn(one), scope.spawn(one)];
            both.into_iter().filter_map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!(std::fs::read_to_string(&moved[0]).unwrap(), "not json\n");
        assert_eq!(
            read(config.path()),
            Ok(vec![(CHAT.to_owned(), Verdict::Ready)])
        );
    }
}

// ---- what the vouches for the head of one merge come to (#10655) ----

/// `line`, for another request or into another base.
fn line_for(chat: &str, verdict: &str, request: u64, base: &str) -> String {
    line(chat, verdict)
        .replace(r#""request":12"#, &format!(r#""request":{request}"#))
        .replace(r#""base_ref":"main""#, &format!(r#""base_ref":"{base}""#))
}

fn head() -> HeadToMerge<'static> {
    HeadToMerge {
        host: HOST,
        repo_id: REPO_ID,
        branch: BRANCH,
        sha: SHA,
        request: Some(12),
        base_ref: Some("main"),
    }
}

/// What the vouches of `lines` come to for `head`, where every chat's ready counts.
fn come_to(lines: &[String], head: &HeadToMerge<'_>) -> Vouched {
    let config = holding(
        lines
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>(),
    );
    at_merge(config.path(), Some(PROJECT), head, &|_| true)
}

fn ready(chat: &str) -> Vouched {
    Vouched::Ready(chat.to_owned())
}

fn not_ready(chat: &str) -> Vouched {
    Vouched::NotReady(chat.to_owned())
}

/// D-04: what a chat said before it gave the branch counts for nothing, so the same said again is
/// written and not taken to stand.
#[test]
fn a_vouch_that_is_void_is_written_again_and_one_that_stands_is_not() {
    let config = tempfile::tempdir().expect("a config root");
    let first = Vouch {
        project_id: PROJECT.to_owned(),
        host: "github.com".to_owned(),
        repo_id: 7,
        branch: "cut".to_owned(),
        sha: "a".repeat(40),
        request: 12,
        base_ref: "main".to_owned(),
        chat: "giver".to_owned(),
        verdict: Verdict::Ready,
        at: "2027-01-02T10:00:00Z".to_owned(),
    };
    let again = Vouch {
        at: "2027-01-02T11:00:00Z".to_owned(),
        ..first.clone()
    };
    let is_void = |vouch: &Vouch| vouch.at == first.at;
    let said = |vouch| record_past(config.path(), vouch, &is_void).expect("recorded");
    assert_eq!(said(&first), Recorded::Written);
    assert_eq!(said(&again), Recorded::Written);
    assert_eq!(said(&again), Recorded::Stood);
}

#[test]
fn a_ready_vouch_counts_at_exactly_the_commit_merged_for_its_request_and_its_base() {
    let vouched = [line(CHAT, "ready")];
    assert_eq!(come_to(&vouched, &head()), ready(CHAT));
    let upper = SHA.to_uppercase();
    let spelled = HeadToMerge {
        sha: &upper,
        ..head()
    };
    assert_eq!(come_to(&vouched, &spelled), ready(CHAT));

    let elsewhere = "0".repeat(40);
    let earlier = || Vouched::EarlierHead(SHA.to_owned());
    for (what, comes_to, other) in [
        (
            "another commit",
            earlier(),
            HeadToMerge {
                sha: &elsewhere,
                ..head()
            },
        ),
        (
            "the same commit on another request",
            Vouched::Nobody,
            HeadToMerge {
                request: Some(13),
                ..head()
            },
        ),
        (
            "a base changed since",
            Vouched::BaseChanged,
            HeadToMerge {
                base_ref: Some("release"),
                ..head()
            },
        ),
        (
            "a base spelled in another case",
            Vouched::BaseChanged,
            HeadToMerge {
                base_ref: Some("Main"),
                ..head()
            },
        ),
        (
            "no request read",
            Vouched::Nobody,
            HeadToMerge {
                request: None,
                ..head()
            },
        ),
        (
            "no base read",
            Vouched::Nobody,
            HeadToMerge {
                base_ref: None,
                ..head()
            },
        ),
        (
            "an empty base read",
            Vouched::BaseChanged,
            HeadToMerge {
                base_ref: Some(""),
                ..head()
            },
        ),
    ] {
        assert_eq!(come_to(&vouched, &other), comes_to, "{what}");
    }
    let config = holding(format!("{}\n", vouched[0]));
    let no_project = at_merge(config.path(), None, &head(), &|_| true);
    assert_eq!(no_project, Vouched::Nobody, "no project id read");
}

#[test]
fn no_vouch_and_no_record_come_to_nobody() {
    let config = tempfile::tempdir().unwrap();
    let come = at_merge(config.path(), Some(PROJECT), &head(), &|_| true);
    assert_eq!(come, Vouched::Nobody);
}

#[test]
fn a_not_ready_stands_over_another_chats_ready_in_either_order() {
    let (yes, no) = (line(CHAT, "ready"), line(OTHER, "not ready"));
    assert_eq!(
        come_to(&[yes.clone(), no.clone()], &head()),
        not_ready(OTHER)
    );
    assert_eq!(come_to(&[no, yes], &head()), not_ready(OTHER));
}

#[test]
fn a_chats_own_later_verdict_replaces_its_earlier_one() {
    let (yes, no) = (line(CHAT, "ready"), line(CHAT, "not ready"));
    assert_eq!(
        come_to(&[yes.clone(), no.clone()], &head()),
        not_ready(CHAT)
    );
    assert_eq!(come_to(&[no, yes], &head()), ready(CHAT));
}

/// A chat's word on another request, or on another base, is about that one: it neither lifts nor
/// hides what the chat said of this one.
#[test]
fn a_not_ready_is_not_hidden_by_the_same_chats_later_word_on_another_request_or_base() {
    for later in [
        line_for(CHAT, "ready", 13, "main"),
        line_for(CHAT, "ready", 12, "release"),
    ] {
        let lines = [line(CHAT, "not ready"), line(OTHER, "ready"), later.clone()];
        assert_eq!(come_to(&lines, &head()), not_ready(CHAT), "{later}");
    }
}

#[test]
fn a_line_with_no_base_withdraws_that_chats_ready_and_never_its_not_ready() {
    for base in [r#""base_ref":"","#, r#""base_ref":null,"#, ""] {
        let baseless = |verdict: &str| line(CHAT, verdict).replace(r#""base_ref":"main","#, base);
        for verdict in ["ready", "not ready"] {
            let lines = [line(CHAT, "ready"), baseless(verdict)];
            assert_eq!(come_to(&lines, &head()), Vouched::Nobody, "{lines:?}");
            let lines = [line(CHAT, "not ready"), baseless(verdict)];
            assert_eq!(come_to(&lines, &head()), not_ready(CHAT), "{lines:?}");
            // It is that chat's alone, and one said after it counts.
            let lines = [line(OTHER, "ready"), baseless(verdict)];
            assert_eq!(come_to(&lines, &head()), ready(OTHER), "{lines:?}");
            let lines = [baseless(verdict), line(CHAT, "ready")];
            assert_eq!(come_to(&lines, &head()), ready(CHAT), "{lines:?}");
        }
    }
}

#[test]
fn only_a_ready_asks_whether_its_chat_counts_now() {
    let config = holding(format!(
        "{}\n{}\n",
        line(CHAT, "ready"),
        line(OTHER, "ready")
    ));
    let come =
        |counts: &dyn Fn(&Vouch) -> bool| at_merge(config.path(), Some(PROJECT), &head(), counts);
    assert_eq!(come(&|vouch| vouch.chat == OTHER), ready(OTHER));
    assert_eq!(come(&|_| false), Vouched::Nobody);

    let config = holding(format!("{}\n", line(CHAT, "not ready")));
    let come = at_merge(config.path(), Some(PROJECT), &head(), &|vouch| {
        panic!("{} is not asked about: what it said stands", vouch.chat)
    });
    assert_eq!(come, not_ready(CHAT));
}

#[test]
fn a_record_that_does_not_read_comes_to_unread_at_its_line_whatever_else_it_holds() {
    let config = holding(format!("{}\nnot json\n", line(CHAT, "ready")));
    let come = |head: &HeadToMerge<'_>, project| at_merge(config.path(), project, head, &|_| true);
    let unread = Vouched::Unread(Unread {
        path: file_in(config.path()),
        line: Some(2),
    });
    assert_eq!(come(&head(), Some(PROJECT)), unread);
    // Also where nothing in it could have counted.
    let baseless = HeadToMerge {
        base_ref: None,
        ..head()
    };
    assert_eq!(come(&baseless, Some(PROJECT)), unread);
    assert_eq!(come(&head(), None), unread);
}

/// `line`, at the commit `sha`.
fn line_at(chat: &str, verdict: &str, sha: &str) -> String {
    line(chat, verdict).replace(SHA, sha)
}

/// #10660: which earlier head is named, where no *ready* counts for the one merged.
#[test]
fn the_last_ready_not_taken_back_for_this_request_is_the_one_an_earlier_head_names() {
    let (one, two) = ("1".repeat(40), "2".repeat(40));
    let at = |sha: &str| Vouched::EarlierHead(sha.to_owned());
    for (what, lines, comes_to) in [
        (
            "the later of two",
            vec![line_at(CHAT, "ready", &one), line_at(CHAT, "ready", &two)],
            at(&two),
        ),
        (
            "the later was taken back",
            vec![
                line_at(CHAT, "ready", &one),
                line_at(CHAT, "ready", &two),
                line_at(CHAT, "not ready", &two),
            ],
            at(&one),
        ),
        (
            "never a ready",
            vec![line_at(CHAT, "not ready", &one)],
            Vouched::Nobody,
        ),
        (
            "another request's",
            vec![line_at(CHAT, "ready", &one).replace(r#""request":12"#, r#""request":13"#)],
            Vouched::Nobody,
        ),
        (
            "a not ready at the head itself stands above it",
            vec![line_at(CHAT, "ready", &one), line(CHAT, "not ready")],
            not_ready(CHAT),
        ),
    ] {
        assert_eq!(come_to(&lines, &head()), comes_to, "{what}");
    }
}

/// On Windows a writer's lock refuses every other handle's read, and it is let go in moments.
#[test]
fn a_read_a_writer_stops_is_tried_again_for_a_while_and_any_other_failure_is_not() {
    let is_locked = |why: &io::Error| why.to_string() == "locked";
    // A file whose first `times` reads fail, and how often it was read.
    let read_after = |times: usize, held: &dyn Fn(&io::Error) -> bool, within: Duration| {
        let tries = std::cell::Cell::new(0);
        let read = read_past_a_writer(
            &|| {
                tries.set(tries.get() + 1);
                if tries.get() > times {
                    Ok(b"read".to_vec())
                } else {
                    Err(io::Error::other("locked"))
                }
            },
            held,
            within,
        );
        (read.map_err(|why| why.to_string()), tries.get())
    };
    let long = Duration::from_secs(60);
    assert_eq!(read_after(2, &is_locked, long), (Ok(b"read".to_vec()), 3));
    // Held for longer than the wait, it is said to be unreadable.
    let (read, _) = read_after(usize::MAX, &is_locked, Duration::from_millis(30));
    assert_eq!(read, Err("locked".to_owned()));
    assert_eq!(
        read_after(1, &|_| false, long),
        (Err("locked".to_owned()), 1),
        "not tried again"
    );
}
