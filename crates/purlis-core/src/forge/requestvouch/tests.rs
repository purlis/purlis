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
