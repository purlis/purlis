// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::secrets::forphone::{MASK, masked_for_a_phone};
use crate::secrets::seen;

/// What is done to a file's text.
type Spoils<'a> = &'a dyn Fn(String) -> String;

/// When the app of these tests started.
const STARTED: u64 = 1_000;

fn keys_of(machine: &str) -> Keys {
    let file = format!("{machine}, the file");
    Keys::of(machine.as_bytes(), file.as_bytes()).unwrap()
}

fn keys() -> Keys {
    keys_of("this machine")
}

/// The epoch, kept in a file of the test's own.
struct InAFile(PathBuf);

impl Epochs for InAFile {
    fn kept(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }

    fn keep(&self, epoch: &str) -> io::Result<()> {
        std::fs::write(&self.0, epoch)
    }
}

fn epochs(dir: &Path) -> Arc<dyn Epochs> {
    Arc::new(InAFile(dir.join("the-test-epoch")))
}

/// A keyring that keeps nothing.
struct KeepsNone;

impl Epochs for KeepsNone {
    fn kept(&self) -> Option<String> {
        None
    }

    fn keep(&self, _epoch: &str) -> io::Result<()> {
        Err(io::Error::other("the keyring is locked"))
    }
}

fn read_at(dir: &Path, started: u64) -> Kept {
    Kept::read(keys(), epochs(dir), dir, started, false)
}

fn read(dir: &Path) -> Kept {
    read_at(dir, STARTED)
}

/// Has chat `chat` tell `value`, in what `kept` holds.
fn tells(kept: &mut Kept, chat: u64, value: &str) {
    let telling = seen::Telling::of(&kept.keys.values, value);
    let next = kept.seen.told.taking(chat, telling).ok().flatten();
    kept.now_told(next.expect("it is taken"), true, TOLD_AT);
}

/// When a chat of these tests tells a value.
const TOLD_AT: u64 = 2_000;

/// Closes chat `chat`, in what `kept` holds.
fn closes(kept: &mut Kept, chat: u64) {
    let next = kept.seen.told.closing(chat);
    kept.now_told(next, false, TOLD_AT);
}

/// Whether `kept` finds each part of `value`, told by a chat.
fn finds_told(kept: &Kept, value: &str) -> bool {
    let found = kept.seen.told.found_in(&kept.keys.values, value);
    found.len() == value.len() + 1 - seen::A_TOLD_PART
}

/// A file that is whole and holds `value`.
fn a_file_with(dir: &Path, value: &str) {
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir)
    };
    assert!(kept.remember(value));
    kept.write().unwrap();
    // As it is once the app wrote it.
    let _ = std::fs::remove_file(dir.join(UNWRITTEN));
}

/// Whether `kept` finds `value` in a text.
fn finds(kept: &Kept, value: &str) -> bool {
    kept.seen
        .holds(Some(&kept.keys.values), &format!("it is {value}, so"))
}

/// The app starts, with its file in `dir`: when it did.
fn starts(dir: &Path) -> u64 {
    let (dir, started) = begins(true, Some(dir.to_path_buf())).expect("it keeps one");
    open(keys(), epochs(&dir), &dir, started);
    started
}

#[test]
fn a_text_is_masked_the_same_before_and_after_the_app_restarts() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // Built from parts so no line of this file holds either value whole.
    let read_here = format!("{}-{}", "plain words of a vault", "r7k2");
    let told = format!("{}-{}", "Tw8told", "by a command of a chat 5n");
    let text = format!("one is {read_here} and one is {told}.");
    let part = format!("cut at the edge: {}", &read_here[..14]);

    starts(dir.path());
    seen::remember(&read_here);
    let teller = seen::Teller::default();
    assert_eq!(teller.tell(&told), Ok(()));
    let before = masked_for_a_phone(&text);
    let part_before = seen::pieces_in(&part);
    assert_eq!(
        before.as_deref(),
        Some(format!("one is {MASK} and one is {MASK}.").as_str())
    );
    assert_eq!(part_before.len(), 1);

    quits();
    assert_eq!(
        masked_for_a_phone(&text).as_deref(),
        Some(text.as_str()),
        "with nothing kept, neither is known"
    );

    starts(dir.path());
    assert_eq!(masked_for_a_phone(&text), before);
    assert_eq!(seen::pieces_in(&part), part_before);
    assert!(seen::holds(&text) && seen::knows(&read_here));
}

#[test]
fn a_restart_with_the_file_there_leaves_nothing_unknown_and_one_without_it_does() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "whole-kept-value-3c");
    let kept = read(dir.path());
    assert!(finds(&kept, "whole-kept-value-3c"));
    assert_eq!((kept.unknown_before, kept.owed), (None, false));

    std::fs::remove_file(dir.path().join(FILE)).unwrap();
    let kept = read(dir.path());
    assert!(!finds(&kept, "whole-kept-value-3c"));
    assert_eq!((kept.unknown_before, kept.owed), (Some(STARTED), true));
}

#[test]
fn a_file_that_cannot_be_used_is_taken_as_empty_and_as_unknown_until_this_start() {
    let value = "a-value-of-a-file-spoiled-9x";
    let resealed = |body: &str| {
        let seal = BASE64.encode(keys().seal_of(body).finalize().into_bytes());
        format!("{seal}\n{body}")
    };
    let spoiled: [(&str, Spoils<'_>); 6] = [
        ("cut short", &|text| text[..text.len() / 2].to_owned()),
        ("empty", &|_| String::new()),
        ("no seal", &|text| {
            text.split_once('\n').unwrap().1.to_owned()
        }),
        ("changed", &|text| {
            text.replacen("\"whole\":{\"28\"", "\"whole\":{\"29\"", 1)
        }),
        ("of an older version", &|text| {
            let body = text.split_once('\n').unwrap().1;
            resealed(&body.replacen("\"v\":1", "\"v\":0", 1))
        }),
        ("sealed and not ours", &|_| resealed("{\"v\":1}")),
    ];
    for (how, spoils) in spoiled {
        let dir = tempfile::tempdir().unwrap();
        a_file_with(dir.path(), value);
        assert!(finds(&read(dir.path()), value), "{how}: it was whole");
        let file = dir.path().join(FILE);
        let was = std::fs::read_to_string(&file).unwrap();
        let now = spoils(was.clone());
        assert_ne!(now, was, "{how}");
        std::fs::write(&file, now).unwrap();

        let kept = read(dir.path());

        assert!(!finds(&kept, value), "{how}");
        assert!(kept.values.is_empty(), "{how}");
        assert_eq!(kept.unknown_before, Some(STARTED), "{how}");
        // It is replaced, and says so to the next start too.
        assert!(kept.owed, "{how}");
        kept.write().unwrap();
        let next = read_at(dir.path(), STARTED + 5);
        assert_eq!(next.unknown_before, Some(STARTED), "{how}");
    }
}

#[test]
fn a_file_of_another_machines_key_is_taken_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-of-one-machine-2m");
    let kept = Kept::read(
        keys_of("another machine"),
        epochs(dir.path()),
        dir.path(),
        STARTED,
        false,
    );
    assert!(!finds(&kept, "a-value-of-one-machine-2m"));
    assert_eq!(kept.unknown_before, Some(STARTED));
}

#[test]
fn a_file_too_large_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-of-a-large-file-6h");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join(FILE))
        .unwrap();
    file.set_len(MOST_BYTES + 1).unwrap();
    let why = read(dir.path()).take_the_file().unwrap_err();
    assert_eq!(why.to_string(), "the file is too large");
    assert_eq!(read(dir.path()).unknown_before, Some(STARTED));
}

#[cfg(unix)]
#[test]
fn the_file_is_this_users_alone_and_a_link_in_its_place_is_not_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-of-one-user-8q");
    let file = dir.path().join(FILE);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(&file, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    assert_eq!(read(dir.path()).unknown_before, Some(STARTED));
}

#[test]
fn no_value_and_no_part_of_one_is_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (value, told) = ("Zq9-first-words-kept-Lm4", "Yw3-second-words-told-Kd8");
    let mut kept = read(dir.path());
    assert!(kept.remember(value));
    tells(&mut kept, 7, told);
    kept.write().unwrap();

    let written = std::fs::read(dir.path().join(FILE)).unwrap();
    // Both are in it, as digests.
    let again = read(dir.path());
    assert!(finds(&again, value));
    assert_eq!(again.seen.told.found_in(&again.keys.values, told).len(), 10);
    let holds = |part: &[u8]| written.windows(part.len()).any(|run| run == part);
    for one in [value, told] {
        for part in one.as_bytes().windows(4) {
            assert!(!holds(part), "{:?}", std::str::from_utf8(part));
        }
        assert!(!holds(BASE64.encode(one).trim_end_matches('=').as_bytes()));
    }
}

#[test]
fn what_a_removed_vault_held_is_masked_after_a_restart() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    use crate::secrets::{cmd, registry};
    let plane = cmd::tests::Plane::new(&[]);
    plane.plain("team", serde_json::json!({}));
    let ctx = &plane.ctx;
    let vault = registry::vault(ctx, "team").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let value = format!("{}-{}", "stored in the team vault", "4z");

    starts(dir.path());
    cmd::set_value(ctx, &vault, "key", &value).unwrap();
    quits();
    assert!(!seen::holds(&value));
    starts(dir.path());
    assert!(seen::holds(&value), "a restart keeps it");

    registry::remove_vault(ctx, "team").unwrap();
    assert!(registry::vault(ctx, "team").is_err(), "it is removed");
    quits();
    starts(dir.path());
    assert!(seen::holds(&value));
}

#[test]
fn a_value_past_the_bounds_is_known_until_the_app_quits_and_the_next_start_is_told() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "the-first-value-kept-5e");
    let mut kept = read(dir.path());
    for at in 0..VALUES_AT_MOST {
        assert!(!kept.more_known, "{at} more have room");
        assert!(kept.remember(&format!("v{at:05}")));
    }

    assert!(finds(&kept, "the-first-value-kept-5e"));
    assert_eq!(kept.unknown_before, None, "this process knows it");
    kept.write().unwrap();
    let next = read_at(dir.path(), STARTED + 9);
    assert!(!finds(&next, "the-first-value-kept-5e"));
    assert!(finds(&next, "v00000") && finds(&next, "v04095"));
    assert_eq!(next.unknown_before, Some(STARTED + 9));
}

#[test]
fn a_value_learned_before_the_file_is_open_is_unknown_to_the_next_start() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-7u");
    seen::remember("a value read before the file is open 7v");
    starts(dir.path());
    assert!(seen::holds("a-value-from-before-7u"));
    assert!(seen::holds("a value read before the file is open 7v"));
    assert_eq!(unknown_before(), None);

    quits();
    let started = starts(dir.path());

    assert!(seen::holds("a-value-from-before-7u"));
    assert_eq!(unknown_before(), Some(started));
}

#[test]
fn a_value_learned_as_a_write_fails_stays_marked_until_one_lands() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-written-before-0j");
    let mark = dir.path().join(UNWRITTEN);
    starts(dir.path());
    assert!(!mark.exists(), "nothing is owed");
    seen::remember("a value learned as the disk is full 0k");
    {
        let _full = crate::rewrite::hook::set(|_, _| Err(io::Error::other("the disk is full")));
        assert!(!write_what_is_owed());
        assert!(mark.exists());
    }
    assert!(write_what_is_owed(), "it is still owed, and is written now");
    assert!(!mark.exists());
    let kept = read(dir.path());
    assert!(finds(&kept, "a value learned as the disk is full 0k"));
    assert!(finds(&kept, "a-value-written-before-0j"));
}

#[test]
fn an_app_stopped_before_it_wrote_what_it_learned_says_what_came_before_is_unknown() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-written-in-time-4c");
    starts(dir.path());
    assert_eq!(unknown_before(), None);
    seen::remember("a value learned and not written 4d");
    assert!(seen::holds("a value learned and not written 4d"));
    is_stopped();

    let started = starts(dir.path());

    assert!(!seen::holds("a value learned and not written 4d"));
    assert!(seen::holds("a-value-written-in-time-4c"));
    assert_eq!(unknown_before(), Some(started));

    // The same of what a chat told.
    quits();
    starts(dir.path());
    let teller = seen::Teller::default();
    assert_eq!(teller.tell("told-and-not-written-4e"), Ok(()));
    is_stopped();
    let again = starts(dir.path());
    assert_eq!(unknown_before(), Some(again));
    assert!(again >= started);
}

#[test]
fn what_a_chat_open_at_the_restart_told_stays_however_many_chats_close_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let value = "told-by-a-chat-open-all-along-6s";
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    tells(&mut kept, 1, value);
    for at in 0..seen::CLOSED_KEPT as u64 {
        tells(
            &mut kept,
            10 + at,
            &format!("told-by-a-chat-closed-{at:03}"),
        );
        closes(&mut kept, 10 + at);
    }
    kept.write().unwrap();
    let mut next = read(dir.path());
    assert_eq!(next.seen.told.chats.len(), seen::CLOSED_KEPT + 1);
    assert!(finds_told(&next, value), "the restart keeps it");

    tells(&mut next, 1 << 32, "told-by-one-chat-more-6t");
    closes(&mut next, 1 << 32);

    assert!(finds_told(&next, value));
    assert!(!finds_told(&next, "told-by-a-chat-closed-000"));
    assert_eq!(next.unknown_before, None);
}

#[test]
fn what_a_chat_open_at_the_restart_told_is_unknown_once_it_makes_room() {
    let dir = tempfile::tempdir().unwrap();
    let value = "told-by-a-chat-that-told-much-6v";
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    tells(&mut kept, 1, value);
    // As though it told as much as is kept of all chats.
    let seen = Arc::make_mut(&mut kept.seen);
    let told = Arc::make_mut(&mut seen.told);
    Arc::make_mut(told.chats.get_mut(&1).unwrap()).bytes = seen::TOLD_AT_MOST;
    kept.write().unwrap();
    let mut next = read(dir.path());
    assert!(finds_told(&next, value), "the restart keeps it");
    assert_eq!(next.unknown_before, None);

    tells(&mut next, 1 << 32, "told-by-a-chat-of-this-start-6w");

    assert!(!finds_told(&next, value), "it made room");
    assert_eq!(next.unknown_before, Some(TOLD_AT));
}

#[test]
fn a_chat_that_told_the_same_after_each_restart_is_kept_once() {
    let dir = tempfile::tempdir().unwrap();
    let value = "told-again-after-each-restart-2b";
    let mut kept = read(dir.path());
    for at in 0..3 {
        tells(&mut kept, (1 << 32) + at, value);
        kept.write().unwrap();
        kept = read(dir.path());
        assert!(finds_told(&kept, value));
        assert_eq!(kept.seen.told.chats.len(), 1, "after restart {at}");
    }
}

#[test]
fn a_file_that_is_not_the_last_one_written_is_taken_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    a_file_with(dir.path(), "a-value-of-the-first-write-3k");
    let first = std::fs::read(&file).unwrap();
    let mut kept = read(dir.path());
    assert!(finds(&kept, "a-value-of-the-first-write-3k"), "it is whole");
    assert!(kept.remember("a-value-of-the-second-write-3l"));
    kept.write().unwrap();
    let last = read(dir.path());
    assert!(finds(&last, "a-value-of-the-second-write-3l"));
    assert_eq!(last.unknown_before, None);

    std::fs::write(&file, first).unwrap();

    let kept = read(dir.path());
    assert_eq!(kept.unknown_before, Some(STARTED));
    assert!(!finds(&kept, "a-value-of-the-first-write-3k"));
}

#[test]
fn nothing_is_written_where_the_keyring_does_not_keep_the_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let mut kept = Kept::read(keys(), Arc::new(KeepsNone), dir.path(), STARTED, false);
    assert!(kept.remember("a-value-no-epoch-is-kept-for-7n"));
    let why = kept.write().unwrap_err();
    assert_eq!(why.to_string(), "the keyring is locked");
    assert!(!dir.path().join(FILE).exists());
}

#[test]
fn no_file_is_kept_where_the_keyring_does_not_hold_an_item_to_the_app() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let kept_in = || Some(dir.path().to_path_buf());
    let (_, started) = begins(true, kept_in()).expect("where it does, one is kept");
    assert_eq!(unknown_before(), Some(started));

    assert!(begins(false, kept_in()).is_none());

    assert!(unknown_before().is_some_and(|unknown| unknown >= started));
    seen::remember("a value of a start that keeps no file 9r");
    assert!(seen::holds("a value of a start that keeps no file 9r"));
    assert!(write_what_is_owed());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_write_waits_until_a_second_after_the_last_one() {
    let ms = Duration::from_millis;
    assert_eq!(pause_before_a_write(None), ms(0));
    assert_eq!(pause_before_a_write(Some(ms(0))), ms(1000));
    assert_eq!(pause_before_a_write(Some(ms(300))), ms(700));
    assert_eq!(pause_before_a_write(Some(ms(1500))), ms(0));
}

#[test]
fn a_full_file_has_about_eleven_megabytes_and_says_that_more_was_known() {
    let dir = tempfile::tempdir().unwrap();
    // Each is of text that never repeats, so it is a digest for each byte.
    let long = |at: usize, bytes: usize| -> String {
        let text = (0..).map(|word: u32| format!("{at:02x}{word:05x}."));
        text.flat_map(|word| word.into_bytes())
            .map(char::from)
            .take(bytes)
            .collect()
    };
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    for at in 0..9 {
        assert!(kept.remember(&long(at, 16 * 1024)));
        tells(&mut kept, at as u64, &long(at + 16, 16 * 1024));
    }
    kept.write().unwrap();

    let bytes = std::fs::metadata(dir.path().join(FILE)).unwrap().len();
    assert!((9_000_000..11_500_000).contains(&bytes), "{bytes}");
    assert!(kept.more_known, "the first made room");
    let next = read_at(dir.path(), STARTED + 3);
    assert_eq!(next.unknown_before, Some(STARTED + 3));
    assert!(finds(&next, &long(8, 16 * 1024)));
    assert!(finds_told(&next, &long(24, 16 * 1024)));
}
