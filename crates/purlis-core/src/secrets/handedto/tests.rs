// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

// Every value here is an obvious fake; none is or was a credential.

/// Chat `chat`'s id, as a ULID of its own: what every seal of what it was handed covers (#7129).
fn id(chat: u32) -> String {
    format!("01K6CHAT{chat:018}")
}

fn known(name: &str, value: &str) -> Vec<Known> {
    Known::of(name, value).expect("a key for the process")
}

#[test]
fn a_value_on_a_screen_is_shown_as_its_entry_s_named_mask() {
    let screen = "$ deploy\r\ntoken is FAKE-VAULT-VALUE-0001, done\r\n";

    let masked = masked(screen, &known("github-token", "FAKE-VAULT-VALUE-0001")).unwrap();

    assert_eq!(
        masked,
        "$ deploy\r\ntoken is ‹secret: github-token›, done\r\n"
    );
}

#[test]
fn a_value_a_colour_change_runs_through_is_masked_and_the_colour_kept() {
    // The snapshot writes a soft-wrapped line as one run of cells, and a pen change between
    // two of them as a sequence: the value is still one word on the screen.
    let screen = "key: FAKE-VAULT-\x1b[1mVALUE-0002\x1b[0m\r\n";

    let masked = masked(screen, &known("db-password", "FAKE-VAULT-VALUE-0002")).unwrap();

    assert_eq!(masked, "key: ‹secret: db-password›\x1b[1m\x1b[0m\r\n");
}

#[test]
fn a_value_broken_by_a_hard_line_break_is_two_words_and_is_not_masked() {
    let screen = "FAKE-VAULT-\r\nVALUE-0003\r\n";

    let masked = masked(screen, &known("api-key", "FAKE-VAULT-VALUE-0003")).unwrap();

    assert_eq!(masked, screen);
}

#[test]
fn a_value_of_several_lines_printed_by_cat_is_masked_whole() {
    // `cat` of a credential file: the terminal shows each of its lines on a row of its own, each
    // row ended as a terminal ends one, with a carriage return.
    let value = "FAKE-LINE-ONE-0012\nFAKE-LINE-TWO-0012\n";
    let screen = "$ cat kubeconfig\r\nFAKE-LINE-ONE-0012\r\nFAKE-LINE-TWO-0012\r\n$ ";

    let masked = masked(screen, &known("kubeconfig", value)).unwrap();

    assert_eq!(masked, "$ cat kubeconfig\r\n‹secret: kubeconfig›\r\n$ ");
}

#[test]
fn a_value_of_several_lines_cat_printed_is_masked_in_the_terminal_s_own_snapshot() {
    use crate::engine::{AlacrittyEngine, Engine, Size};
    let value = "FAKE-LINE-ONE-0014\nFAKE-LINE-TWO-0014\n";
    let mut terminal = AlacrittyEngine::new(
        Size {
            columns: 80,
            rows: 10,
        },
        100,
    );
    // What `cat` wrote, as the terminal's line discipline hands it on (ONLCR).
    terminal.advance(b"$ cat kubeconfig\r\n");
    terminal.advance(value.replace('\n', "\r\n").as_bytes());
    let snapshot = String::from_utf8(terminal.snapshot()).expect("text");

    let masked = masked(&snapshot, &known("kubeconfig", value)).unwrap();

    assert!(!masked.contains("FAKE-LINE"), "{masked:?}");
    assert!(masked.contains("‹secret: kubeconfig›"), "{masked:?}");
}

#[test]
fn each_line_of_a_value_of_several_lines_is_masked_where_it_is_shown_alone() {
    // A harness that indents what a command printed breaks the value up: each line is still
    // the value's, and is masked where it stands.
    let value = "FAKE-LINE-ONE-0013\r\n  FAKE-LINE-TWO-0013\r\n";
    let screen = "  │ FAKE-LINE-TWO-0013\r\n  │ FAKE-LINE-ONE-0013\r\n";

    let masked = masked(screen, &known("service-account", value)).unwrap();

    assert_eq!(
        masked,
        "  │ ‹secret: service-account›\r\n  │ ‹secret: service-account›\r\n"
    );
}

#[test]
fn every_occurrence_is_masked_and_text_around_is_untouched() {
    let screen = "a FAKE-VALUE-0004 b FAKE-VALUE-0004 c ‹é›";

    let masked = masked(screen, &known("k", "FAKE-VALUE-0004")).unwrap();

    assert_eq!(masked, "a ‹secret: k› b ‹secret: k› c ‹é›");
}

#[test]
fn two_values_that_overlap_are_masked_whole_each_named_in_the_order_they_start() {
    let mut both = known("first", "FAKE-AAAA-BBBB");
    both.extend(known("second", "BBBB-CCCC-FAKE"));
    let screen = "[FAKE-AAAA-BBBB-CCCC-FAKE]";

    let masked = masked(screen, &both).unwrap();

    assert_eq!(masked, "[‹secret: first›‹secret: second›]");
}

#[test]
fn a_value_read_from_a_file_with_a_trailing_newline_is_masked_as_printed() {
    let screen = "pw=FAKE-FILE-VALUE-0005\r\n";

    let masked = masked(screen, &known("pw", "FAKE-FILE-VALUE-0005\n")).unwrap();

    assert_eq!(masked, "pw=‹secret: pw›\r\n");
}

#[test]
fn a_value_shorter_than_four_bytes_is_not_masked() {
    assert!(known("pin", "abc").is_empty());
    assert_eq!(masked("abc abc", &known("pin", "abc")).unwrap(), "abc abc");
}

#[test]
fn a_value_inside_an_osc_title_sequence_is_masked_in_the_title_text_too() {
    // A window title is text the terminal shows, and a kept screen should not carry it.
    let screen = "\x1b]0;FAKE-TITLE-VALUE-06\x07ok";

    let masked = masked(screen, &known("t", "FAKE-TITLE-VALUE-06")).unwrap();

    assert!(!masked.contains("FAKE-TITLE-VALUE-06"), "{masked:?}");
}

/// A project folder of its own: what a chat was handed is named on disk under it.
fn a_project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let root = std::fs::canonicalize(dir.path()).expect("canonical");
    (dir, root)
}

#[test]
fn what_a_chat_was_handed_masks_its_screen_and_no_other_chat_s() {
    let (_dir, root) = a_project();
    let (_other_dir, another) = a_project();
    remember(
        &root,
        41,
        Some(&id(41)),
        &Entry::new("team", "github-token"),
        "FAKE-HANDED-VALUE-0007",
    )
    .unwrap();

    assert_eq!(
        masked_for(&root, 41, "x FAKE-HANDED-VALUE-0007").unwrap(),
        "x ‹secret: github-token›"
    );
    assert_eq!(
        masked_for(&root, 42, "x FAKE-HANDED-VALUE-0007").unwrap(),
        "x FAKE-HANDED-VALUE-0007"
    );
    assert_eq!(
        masked_for(&another, 41, "x FAKE-HANDED-VALUE-0007").unwrap(),
        "x FAKE-HANDED-VALUE-0007"
    );
}

#[test]
fn a_chat_forgotten_as_it_closes_masks_nothing_and_leaves_no_names_on_disk() {
    let (_dir, root) = a_project();
    remember(
        &root,
        43,
        Some(&id(43)),
        &Entry::new("team", "k"),
        "FAKE-HANDED-VALUE-0008",
    )
    .unwrap();
    assert!(file(&root, 43).exists(), "named as it was handed");

    forget(&root, 43, Some(&id(43)));

    assert_eq!(
        masked_for(&root, 43, "FAKE-HANDED-VALUE-0008").unwrap(),
        "FAKE-HANDED-VALUE-0008"
    );
    assert!(!file(&root, 43).exists());
}

#[test]
fn what_a_chat_was_handed_is_named_on_disk_by_vault_and_key_and_never_its_value() {
    let (_dir, root) = a_project();
    remember(
        &root,
        44,
        Some(&id(44)),
        &Entry::new("team", "db-password"),
        "FAKE-HANDED-VALUE-0009",
    )
    .unwrap();
    remember(
        &root,
        44,
        Some(&id(44)),
        &Entry::new("team", "db-password"),
        "FAKE-HANDED-VALUE-0009",
    )
    .unwrap();

    let written = std::fs::read_to_string(file(&root, 44)).expect("named");

    assert_eq!(written.lines().count(), 1, "{written}");
    assert!(
        written.starts_with(&format!(
            "{{\"chat\":\"{}\",\"vault\":\"team\",\"key\":\"db-password\",\"nonce\":\"",
            id(44)
        )),
        "{written}"
    );
    assert!(written.contains(",\"shown\":[{\"bytes\":22,"), "{written}");
    assert!(!written.contains("FAKE-HANDED-VALUE-0009"), "{written}");
}

/// What a crashed window's process named on disk for chat `chat`, handed `value` as `entry`,
/// which this process never handed anything.
fn named_by_a_crashed_window(root: &Path, chat: u32, entry: Entry, value: &str) {
    remember(root, chat, Some(&id(chat)), &entry, value).expect("named");
    as_a_crash_leaves_it(root, chat);
}

#[test]
fn after_a_crash_a_value_named_on_disk_is_found_and_masked_with_no_vault_read() {
    let (_dir, root) = a_project();
    // No vault is registered: a launch finds the value by its line alone (#6907).
    named_by_a_crashed_window(
        &root,
        45,
        Entry::new("team", "api-key"),
        "FAKE-HANDED-VALUE-0010",
    );

    assert_eq!(
        masked_for(
            &root,
            45,
            "x FAKE-HANDED-VALUE-0010 and FAKE-HANDED-VALUE-0010"
        )
        .as_deref(),
        Some("x ‹secret: api-key› and ‹secret: api-key›")
    );
    assert_eq!(
        masked_for(&root, 45, "x FAKE-HANDED-VALUE-0011").as_deref(),
        Some("x FAKE-HANDED-VALUE-0011"),
        "a value of the same length that is not the one handed"
    );
}

#[test]
fn after_a_crash_a_value_of_several_lines_is_found_whole_and_line_by_line() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(
        &root,
        46,
        Entry::new("team", "cert"),
        "FAKE-CERT-LINE-0032\nFAKE-CERT-LINE-0033\n",
    );

    assert_eq!(
        masked_for(&root, 46, "FAKE-CERT-LINE-0032\r\nFAKE-CERT-LINE-0033\r\n").as_deref(),
        Some("‹secret: cert›\r\n")
    );
    assert_eq!(
        masked_for(&root, 46, "  FAKE-CERT-LINE-0033 alone").as_deref(),
        Some("  ‹secret: cert› alone")
    );
}

#[test]
fn an_entry_this_process_knows_is_masked_by_what_it_knows() {
    let (_dir, root) = a_project();
    remember(
        &root,
        47,
        Some(&id(47)),
        &Entry::new("team", "k"),
        "FAKE-HANDED-VALUE-0011",
    )
    .unwrap();

    assert_eq!(
        masked_for(&root, 47, "FAKE-HANDED-VALUE-0011").as_deref(),
        Some("‹secret: k›")
    );
}

#[test]
fn names_left_30_days_are_swept_at_the_project_s_open_and_younger_ones_kept() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(&root, 48, Entry::new("team", "k"), "FAKE-HANDED-VALUE-0027");
    let now = std::time::SystemTime::now();

    on_open(
        &root,
        now + crate::retention::KEEP_FOR - std::time::Duration::from_secs(60),
        Some(&[]),
    );
    assert!(file(&root, 48).exists());

    on_open(
        &root,
        now + crate::retention::KEEP_FOR + std::time::Duration::from_secs(60),
        Some(&[]),
    );
    assert!(!file(&root, 48).exists());
}

#[test]
fn names_of_a_chat_the_plane_brings_back_are_kept_however_old() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(&root, 52, Entry::new("team", "k"), "FAKE-HANDED-VALUE-0028");
    let later = std::time::SystemTime::now()
        + crate::retention::KEEP_FOR
        + std::time::Duration::from_secs(60);

    on_open(&root, later, Some(&[52]));
    assert!(file(&root, 52).exists(), "a chat still open");

    on_open(&root, later, None);
    assert!(file(&root, 52).exists(), "no record says which are open");
}

#[test]
fn names_on_disk_that_do_not_read_leave_the_screen_unmaskable() {
    let (_dir, root) = a_project();
    named_lines_by_a_crashed_window(
        &root,
        53,
        "{\"vault\":\"team\",\"key\":\"k\"}\nnot a line\n",
    );
    assert_eq!(
        masked_for(&root, 53, "x"),
        None,
        "a line that does not parse"
    );

    std::fs::create_dir_all(file(&root, 54)).expect("a folder where the file goes");
    assert_eq!(
        masked_for(&root, 54, "x"),
        None,
        "a file that does not read"
    );
}

#[test]
fn a_value_whose_entry_cannot_be_named_on_disk_is_said_and_named_at_the_next_hand_out() {
    let (_dir, root) = a_project();
    std::fs::create_dir_all(file(&root, 55)).expect("a folder where the file goes");

    assert!(
        remember(
            &root,
            55,
            Some(&id(55)),
            &Entry::new("team", "k"),
            "FAKE-HANDED-VALUE-0024"
        )
        .is_err()
    );

    std::fs::remove_dir(file(&root, 55)).expect("gone");
    remember(
        &root,
        55,
        Some(&id(55)),
        &Entry::new("team", "k"),
        "FAKE-HANDED-VALUE-0024",
    )
    .unwrap();
    let written = std::fs::read_to_string(file(&root, 55)).expect("named");
    assert!(
        written.contains("\"vault\":\"team\",\"key\":\"k\",\"nonce\":\""),
        "{written}"
    );
    assert!(written.contains(",\"shown\":[{\"bytes\":22,"), "{written}");
}

#[test]
fn after_a_crash_an_entry_named_with_no_seal_of_purlis_s_leaves_the_screen_unmaskable() {
    let (_dir, root) = a_project();
    named_lines_by_a_crashed_window(&root, 57, "{\"vault\":\"team\",\"key\":\"k\"}\n");
    assert_eq!(masked_for(&root, 57, "x"), None, "no seal");

    named_lines_by_a_crashed_window(
        &root,
        57,
        &format!(
            "{{\"vault\":\"team\",\"key\":\"k\",\"shown\":[],\"seal\":\"{}\"}}\n",
            "0".repeat(64)
        ),
    );
    assert_eq!(
        masked_for(&root, 57, "x"),
        None,
        "a seal purlis did not make"
    );
}

#[test]
fn after_a_crash_a_line_changed_since_purlis_sealed_it_leaves_the_screen_unmaskable() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(
        &root,
        56,
        Entry::new("team", "api-key"),
        "FAKE-HANDED-VALUE-0029",
    );
    let written = std::fs::read_to_string(file(&root, 56)).expect("named");
    let mut line: serde_json::Value = serde_json::from_str(written.trim()).expect("a line");
    // A way it is shown taken out: the value would then go unmasked.
    line["shown"] = serde_json::json!([]);
    named_lines_by_a_crashed_window(&root, 56, &format!("{line}\n"));

    assert_eq!(masked_for(&root, 56, "x FAKE-HANDED-VALUE-0029"), None);
}

/// What a crashed window's process named on disk for chat `chat`: `lines`, as it wrote them.
fn named_lines_by_a_crashed_window(root: &Path, chat: u32, lines: &str) {
    std::fs::create_dir_all(dir(root)).expect("made");
    std::fs::write(file(root, chat), lines).expect("written");
}

#[test]
fn after_a_crash_a_value_handed_escaped_in_a_dotenv_file_is_masked_as_it_was_escaped() {
    let (_dir, root) = a_project();
    let cert = "FAKE-CERT-0016\nFAKE-CERT-0017";
    named_by_a_crashed_window(
        &root,
        49,
        Entry::new("team", "cert").in_form(Form::DotenvEscaped),
        &super::super::dotenv::escaped(cert),
    );

    assert_eq!(
        masked_for(&root, 49, "CERT=FAKE-CERT-0016\\nFAKE-CERT-0017\r\n").as_deref(),
        Some("CERT=‹secret: cert›\r\n")
    );
}

#[test]
fn after_a_crash_a_value_made_once_is_masked_as_it_was_handed() {
    let (_dir, root) = a_project();
    // A one-time code no launch could make again (#6907).
    named_by_a_crashed_window(
        &root,
        51,
        Entry::new("team", "totp").in_form(Form::Unrepeatable),
        "123456",
    );

    assert_eq!(
        masked_for(&root, 51, "code 123456").as_deref(),
        Some("code ‹secret: totp›")
    );
}

#[test]
fn what_is_named_on_disk_holds_no_value_and_no_two_of_its_prints_share_a_base() {
    let (_dir, root) = a_project();
    let value = "FAKE-HANDED-VALUE-0034\n";
    let named = Named::of(&root, &id(1), None, Entry::new("team", "k"), value).expect("sealed");
    let line = serde_json::to_string(&named).expect("a line");
    assert!(!line.contains("FAKE-HANDED"), "{line}");

    let ctx = super::super::Ctx::new(&root, super::super::Env::from_process());
    let sought = named.sought(&ctx).expect("sealed by purlis");
    // As handed, and trimmed: one is the other with a line feed after it, and under one base
    // their two prints would say what the base is.
    assert_eq!(sought.len(), 2);
    assert_ne!(sought[0].base.base, sought[1].base.base);
}

#[test]
fn a_print_rolled_along_a_text_is_the_print_of_each_window_taken_alone() {
    let printed = Print::of_the_process().expect("a key for the process");
    let text = b"\x00\xffFAKE-ROLLING-0025 and on\x00";

    for length in [1, 4, 9, text.len()] {
        let rolled: Vec<u64> = printed.rolled(text, length).collect();
        let alone: Vec<u64> = text.windows(length).map(|run| printed.of(run)).collect();
        assert_eq!(rolled, alone, "windows of {length}");
    }
    assert_eq!(printed.rolled(text, text.len() + 1).count(), 0);
}

#[test]
fn a_screen_that_would_take_too_long_to_look_at_is_not_maskable() {
    let mut many = Vec::new();
    for length in 0..65 {
        many.extend(known("k", &"F".repeat(4 + length)));
    }
    let screen = "x".repeat(MATCH_STEPS_AT_MOST / 64);

    assert_eq!(masked(&screen, &many), None);
    assert!(masked("a screen of any length less", &many).is_some());
}

/// Two chats that hold one number, and a hand-out of each.
const CHAT_A: &str = "01K6CHATA00000000000000058";
const CHAT_B: &str = "01K6CHATB00000000000000058";

fn handed_to(root: &Path, number: u32, chat: &str, key: &str, value: &str) {
    remember(root, number, Some(chat), &Entry::new("team", key), value).expect("named");
}

/// The keys named on disk for chat `number`, in order.
fn keys_named(root: &Path, number: u32) -> Vec<String> {
    let lines = named(root, number).expect("read");
    lines.into_iter().map(|line| line.entry.key).collect()
}

#[test]
fn a_value_named_for_another_chat_of_the_same_number_is_masked_too() {
    // #7129, #10618: chat A, number 58, left its names on disk; chat B holds 58 too.
    let (_dir, root) = a_project();
    handed_to(&root, 58, CHAT_A, "old-key", "FAKE-HANDED-VALUE-0035");
    as_a_crash_leaves_it(&root, 58);
    handed_to(&root, 58, CHAT_B, "new-key", "FAKE-HANDED-VALUE-0036");
    as_a_crash_leaves_it(&root, 58);

    assert_eq!(keys_named(&root, 58), ["old-key", "new-key"]);
    assert_eq!(
        masked_for(&root, 58, "FAKE-HANDED-VALUE-0035 FAKE-HANDED-VALUE-0036").as_deref(),
        Some("‹secret: old-key› ‹secret: new-key›")
    );
}

#[test]
fn a_chat_closed_takes_off_its_own_names_and_no_other_chat_s_of_its_number() {
    let (_dir, root) = a_project();
    // By a window, then by the home: each forgets the chat it closed.
    let closes: [fn(&Path, &str); 2] = [
        |root, chat| forget(root, 59, Some(chat)),
        |root, chat| forget_run(root, 59, chat, Some("its run")),
    ];
    for close in closes {
        handed_to(&root, 59, CHAT_A, "a-key", "FAKE-HANDED-VALUE-0037");
        as_a_crash_leaves_it(&root, 59);
        handed_to(&root, 59, CHAT_B, "b-key", "FAKE-HANDED-VALUE-0047");
        as_a_crash_leaves_it(&root, 59);

        close(&root, CHAT_A);
        assert_eq!(keys_named(&root, 59), ["b-key"]);
        close(&root, CHAT_B);
        assert!(!file(&root, 59).exists());
    }
}

#[test]
fn the_end_of_an_earlier_run_forgets_nothing_of_the_run_that_has_its_number() {
    // #10618: the chat was started again under its number while its earlier run was ending.
    let (_dir, root) = a_project();
    let chat = id(65);
    let shown = "x FAKE-HANDED-VALUE-0048 FAKE-HANDED-VALUE-0049";
    let masked = Some("x ‹secret: first-key› ‹secret: next-key›");
    begins(&root, 65, &chat, Some("first"));
    handed_to(&root, 65, &chat, "first-key", "FAKE-HANDED-VALUE-0048");
    begins(&root, 65, &chat, Some("next"));
    handed_to(&root, 65, &chat, "next-key", "FAKE-HANDED-VALUE-0049");

    forget_run(&root, 65, &chat, Some("first"));
    assert_eq!(masked_for(&root, 65, shown).as_deref(), masked);
    assert_eq!(keys_named(&root, 65), ["first-key", "next-key"]);

    forget_run(&root, 65, &chat, Some("next"));
    assert_eq!(masked_for(&root, 65, shown).as_deref(), Some(shown));
    assert!(!file(&root, 65).exists());
}

#[test]
fn the_end_of_a_run_takes_off_no_line_a_window_named_for_the_next_one() {
    // #10618: two runs of one chat, under one number.
    let (_dir, root) = a_project();
    let chat = id(67);
    let shown = "FAKE-HANDED-VALUE-0051 FAKE-HANDED-VALUE-0052 FAKE-HANDED-VALUE-0053";
    // The home's, then the window's, each in a process of its own.
    handed_to(&root, 67, &chat, "older-key", "FAKE-HANDED-VALUE-0051");
    begins(&root, 67, &chat, Some("run 1"));
    handed_to(&root, 67, &chat, "first-key", "FAKE-HANDED-VALUE-0052");
    as_a_crash_leaves_it(&root, 67);
    begins(&root, 67, &chat, Some("run 2"));
    handed_to(&root, 67, &chat, "next-key", "FAKE-HANDED-VALUE-0053");
    as_a_crash_leaves_it(&root, 67);

    begins(&root, 67, &chat, Some("run 1"));
    forget_run(&root, 67, &chat, Some("run 1"));

    // What run 1 was handed is gone, and so is the line that names no run.
    assert_eq!(keys_named(&root, 67), ["next-key"]);
    assert_eq!(
        masked_for(&root, 67, shown).as_deref(),
        Some("FAKE-HANDED-VALUE-0051 FAKE-HANDED-VALUE-0052 ‹secret: next-key›")
    );
}

const A_NEW_ONE: Failed = Failed {
    its_own: true,
    goes_on: false,
};
const A_RESUME: Failed = Failed {
    its_own: true,
    goes_on: true,
};
const A_LAUNCH: Failed = Failed {
    its_own: false,
    goes_on: true,
};

/// #10618: run 1 was closed and is slow to stop, and the start that was to go on with its
/// conversation failed before it had.
#[test]
fn a_run_that_ends_after_its_resume_failed_leaves_its_lines_to_the_next() {
    for (number, failed) in [(72, A_RESUME), (73, A_LAUNCH)] {
        let (_dir, root) = a_project();
        let chat = id(number);
        begins(&root, number, &chat, Some("run 1"));
        handed_to(&root, number, &chat, "first-key", "FAKE-HANDED-VALUE-0059");
        begins(&root, number, &chat, Some("run 2"));
        did_not_begin(&root, number, &chat, Some("run 2"), failed);

        forget_run(&root, number, &chat, Some("run 1"));
        assert_eq!(keys_named(&root, number), ["first-key"], "{failed:?}");

        begins(&root, number, &chat, Some("run 3"));
        forget_run(&root, number, &chat, Some("run 3"));
        assert!(!file(&root, number).exists(), "{failed:?}");
    }
}

#[test]
fn a_start_that_failed_leaves_the_number_to_the_run_before_it() {
    // #10618: what the failed one was handed goes at once, and the earlier run's with its end.
    let (_dir, root) = a_project();
    let chat = id(68);
    begins(&root, 68, &chat, Some("run 1"));
    handed_to(&root, 68, &chat, "first-key", "FAKE-HANDED-VALUE-0054");
    begins(&root, 68, &chat, Some("run 2"));
    handed_to(&root, 68, &chat, "first-key", "FAKE-HANDED-VALUE-0054");
    handed_to(&root, 68, &chat, "next-key", "FAKE-HANDED-VALUE-0055");
    assert_eq!(
        keys_named(&root, 68),
        ["first-key", "first-key", "next-key"],
        "one value handed in two runs is named for each"
    );

    did_not_begin(&root, 68, &chat, Some("run 2"), A_NEW_ONE);
    assert_eq!(keys_named(&root, 68), ["first-key"]);

    forget_run(&root, 68, &chat, Some("run 1"));
    assert!(!file(&root, 68).exists());
}

#[test]
fn the_end_of_a_later_run_takes_off_what_the_runs_before_it_were_handed() {
    // #10618: run 2 was to go on with run 1's conversation and failed, and run 3 did.
    let (_dir, root) = a_project();
    let chat = id(71);
    begins(&root, 71, &chat, Some("run 1"));
    handed_to(&root, 71, &chat, "first-key", "FAKE-HANDED-VALUE-0058");
    begins(&root, 71, &chat, Some("run 2"));
    did_not_begin(&root, 71, &chat, Some("run 2"), A_RESUME);
    begins(&root, 71, &chat, Some("run 3"));
    assert_eq!(keys_named(&root, 71), ["first-key"]);

    forget_run(&root, 71, &chat, Some("run 3"));

    assert!(!file(&root, 71).exists());
}

#[test]
fn what_a_window_handed_with_its_own_launch_stays_where_that_did_not_start() {
    let (_dir, root) = a_project();
    let chat = id(69);
    begins(&root, 69, &chat, Some("run 1"));
    handed_to(&root, 69, &chat, "its-key", "FAKE-HANDED-VALUE-0056");

    did_not_begin(&root, 69, &chat, Some("run 1"), A_LAUNCH);

    assert_eq!(keys_named(&root, 69), ["its-key"]);
}

#[test]
fn a_line_whose_run_was_changed_leaves_the_screen_unmaskable() {
    let (_dir, root) = a_project();
    let chat = id(70);
    begins(&root, 70, &chat, Some("run 1"));
    handed_to(&root, 70, &chat, "k", "FAKE-HANDED-VALUE-0057");
    as_a_crash_leaves_it(&root, 70);
    let line = std::fs::read_to_string(file(&root, 70)).expect("named");

    for other in ["\"run\":\"run 2\",", ""] {
        let changed = line.replace("\"run\":\"run 1\",", other);
        assert_ne!(changed, line);
        named_lines_by_a_crashed_window(&root, 70, &changed);
        assert_eq!(masked_for(&root, 70, "x FAKE-HANDED-VALUE-0057"), None);
    }
}

#[test]
fn a_line_that_cannot_be_told_stays_as_its_chat_closes() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(&root, 66, Entry::new("team", "k"), "FAKE-HANDED-VALUE-0050");
    let mut line = std::fs::read_to_string(file(&root, 66)).expect("named");
    line = line.replace("\"k\"", "\"another\"");
    named_lines_by_a_crashed_window(&root, 66, &line);

    forget(&root, 66, Some(&id(66)));

    assert_eq!(keys_named(&root, 66), ["another"]);
}

/// The plane of the project at `root`, whose key seals what its chats were handed.
fn plane_of(root: &Path) -> super::super::Ctx {
    super::super::Ctx::new(root, super::super::Env::from_process())
}

#[test]
fn a_line_of_the_earlier_shape_beside_a_new_hand_out_leaves_the_screen_unmaskable() {
    // A line as #6847 wrote it: the entry and one seal of its value, no chat and no prints. A
    // live chat reattached after a crash is handed another value: the old line is not one it
    // can find its value by, nor one it can prove another chat's, so the screen is not kept.
    let (_dir, root) = a_project();
    let ctx = plane_of(&root);
    let old = super::super::fingerprint::seal(
        &ctx,
        "a value handed to a chat",
        &["team", "old-key", "FAKE-HANDED-VALUE-0038"],
    )
    .expect("a plane key");
    named_lines_by_a_crashed_window(
        &root,
        60,
        &format!("{{\"vault\":\"team\",\"key\":\"old-key\",\"seal\":\"{old}\"}}\n"),
    );

    remember(
        &root,
        60,
        Some(&id(60)),
        &Entry::new("team", "new-key"),
        "FAKE-HANDED-VALUE-0039",
    )
    .expect("named");

    assert_eq!(masked_for(&root, 60, "x FAKE-HANDED-VALUE-0038"), None);
    let written = std::fs::read_to_string(file(&root, 60)).expect("named");
    assert!(written.contains("\"old-key\""), "kept: {written}");
}

#[test]
fn a_line_sealed_under_a_key_made_again_beside_a_new_hand_out_leaves_the_screen_unmaskable() {
    let (_dir, root) = a_project();
    named_by_a_crashed_window(
        &root,
        61,
        Entry::new("team", "old-key"),
        "FAKE-HANDED-VALUE-0040",
    );
    std::fs::remove_file(super::super::fingerprint::key_path(&plane_of(&root)))
        .expect("the plane key gone");

    remember(
        &root,
        61,
        Some(&id(61)),
        &Entry::new("team", "new-key"),
        "FAKE-HANDED-VALUE-0041",
    )
    .expect("named under a new key");

    assert_eq!(masked_for(&root, 61, "x FAKE-HANDED-VALUE-0040"), None);
    let written = std::fs::read_to_string(file(&root, 61)).expect("named");
    assert!(written.contains("\"old-key\""), "kept: {written}");
}

#[test]
fn two_forms_of_one_value_handed_as_one_entry_are_printed_by_bases_of_their_own() {
    // One entry handed as read and escaped for a dotenv file: two lines whose values are
    // related, so under one base their prints would give it away.
    let (_dir, root) = a_project();
    let value = "FAKE-CERT-0042\nFAKE-CERT-0043";
    let entry = Entry::new("team", "cert");
    let as_read = Named::of(&root, &id(62), None, entry.clone(), value).expect("sealed");
    let escaped = Named::of(
        &root,
        &id(62),
        None,
        entry.in_form(Form::DotenvEscaped),
        &super::super::dotenv::escaped(value),
    )
    .expect("sealed");

    let ctx = plane_of(&root);
    let as_read = as_read.sought(&ctx).expect("sealed by purlis");
    let escaped = escaped.sought(&ctx).expect("sealed by purlis");
    assert_ne!(as_read[0].base.base, escaped[0].base.base);
}

#[test]
fn one_value_handed_twice_as_one_entry_is_printed_by_bases_of_their_own() {
    let (_dir, root) = a_project();
    let entry = Entry::new("team", "k");
    let handed = || {
        Named::of(
            &root,
            &id(63),
            None,
            entry.clone(),
            "FAKE-HANDED-VALUE-0044",
        )
    };
    let (first, again) = (handed().expect("sealed"), handed().expect("sealed"));

    let ctx = plane_of(&root);
    let first = first.sought(&ctx).expect("sealed by purlis");
    let again = again.sought(&ctx).expect("sealed by purlis");
    assert_ne!(first[0].base.base, again[0].base.base);
}

/// A line for chat `chat` naming entry `key`, its seals made up: one no plane key holds, as a
/// writer that cannot be told from another names it.
fn a_line_made_up(chat: &str, key: &str) -> Named {
    Named {
        chat: Some(chat.to_owned()),
        run: None,
        entry: Entry::new("team", key),
        nonce: a_nonce().expect("a nonce"),
        shown: Vec::new(),
        seal: format!("{key:0>64}"),
        handed: None,
    }
}

#[test]
fn two_writers_naming_one_chat_s_entries_at_once_lose_none_of_them() {
    // The window and the host each name what they hand a chat, in processes of their own.
    let (_dir, root) = a_project();
    let chat = id(64);
    let writers: Vec<_> = (0..2)
        .map(|writer| {
            let (root, chat) = (root.clone(), chat.clone());
            std::thread::spawn(move || {
                for one in 0..60 {
                    let line = a_line_made_up(&chat, &format!("w{writer}k{one}"));
                    name_on_disk(&root, 64, &[line]).expect("named");
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("a writer");
    }

    assert_eq!(named(&root, 64).expect("named").len(), 120);
}

#[test]
fn what_a_chat_was_handed_is_carried_to_its_next_run_and_masks_its_screen_after_the_first_closes() {
    let (_dir, root) = a_project();
    // Chat 46 and chat 47 are the same chat, woken under a new number: they share an id.
    let chat = id(46);
    remember(
        &root,
        46,
        Some(&chat),
        &Entry::new("team", "github-token"),
        "FAKE-HANDED-VALUE-0046",
    )
    .unwrap();

    carry_over(&root, 46, 47, &chat);
    forget(&root, 46, Some(&chat));

    assert_eq!(
        masked_for(&root, 47, "x FAKE-HANDED-VALUE-0046").as_deref(),
        Some("x ‹secret: github-token›")
    );
    // And as a launch after a crash finds it, by its names on disk alone.
    as_a_crash_leaves_it(&root, 47);
    assert_eq!(
        masked_for(&root, 47, "x FAKE-HANDED-VALUE-0046").as_deref(),
        Some("x ‹secret: github-token›")
    );
}
