// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn a_long_profile_is_carried_in_pieces_and_read_back_whole() {
    let profile: String = (0..20_000)
        .map(|n| format!("(deny file-write* (literal \"/x/{n}\"))\n"))
        .collect();
    let words = line(&profile, "codex".to_owned(), vec!["--a".to_owned()]);
    assert_eq!(words[0], COMMAND);
    assert!(words.iter().all(|word| word.len() <= MOST_PIECE));
    assert!(words.iter().filter(|word| *word == PROFILE_FLAG).count() > 1);
    let (read, program) = read_line(&words[1..]).expect("read back");
    assert_eq!(read, profile);
    assert_eq!(program, vec!["codex".to_owned(), "--a".to_owned()]);
}

#[test]
fn words_that_are_not_a_wrap_s_line_are_not_read() {
    let words = |list: &[&str]| list.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
    assert!(read_line(&words(&["--profile", "(version 1)", "--"])).is_none());
    assert!(read_line(&words(&["--other", "x", "--", "sh"])).is_none());
    assert!(read_line(&words(&["--profile", "(version 1)"])).is_none());
}

/// Ruling 10 on #7180: a native SSH host's service says which Landlock its chats are held at,
/// and the wrap reads it back. A line that says none is held at [`MIN_ABI`].
#[test]
fn a_line_says_the_older_landlock_its_host_accepted_and_every_other_needs_the_floor() {
    let at = |version| {
        line_at(
            version,
            "(version 1)\n",
            "codex".to_owned(),
            vec!["--a".to_owned()],
        )
    };
    let floor = line("(version 1)\n", "codex".to_owned(), vec!["--a".to_owned()]);
    assert!(!floor.iter().any(|word| word == LANDLOCK_FLAG));
    assert_eq!(read_landlock(&floor[1..]), Some((6, &floor[1..])));
    for version in 1..=5 {
        let words = at(version);
        assert_eq!(words[0], COMMAND);
        assert_eq!(read_landlock(&words[1..]), Some((version, &floor[1..])));
        // Whoever asks only whether it is a wrap's line reads the same profile and program.
        assert_eq!(read_line(&words[1..]), read_line(&floor[1..]));
        assert!(read_line(&words[1..]).is_some());
    }
    // The floor, and anything later, is the line it always was.
    assert_eq!(at(6), floor);
    assert_eq!(at(7), floor);
}

#[test]
fn a_landlock_version_purlis_never_writes_is_not_read() {
    for version in ["0", "-1", "6", "7", "", "4 ", "+4", "four", "--"] {
        let words = [
            LANDLOCK_FLAG,
            version,
            PROFILE_FLAG,
            "(version 1)",
            END,
            "sh",
        ]
        .map(str::to_owned);
        assert_eq!(read_landlock(&words), None, "{version:?}");
        assert_eq!(read_line(&words), None, "{version:?}");
    }
    assert_eq!(read_landlock(&[LANDLOCK_FLAG.to_owned()]), None);
}
