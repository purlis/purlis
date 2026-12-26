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

fn read(dir: &Path) -> Kept {
    Kept::read(keys(), dir, STARTED)
}

/// A file that is whole and holds `value`, of the vault `team` of the project at `/p`.
fn a_file_with(dir: &Path, value: &str) {
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir)
    };
    assert!(kept.remember(value, Some((Path::new("/p"), "team")), STARTED));
    kept.write().unwrap();
}

/// Whether `kept` finds `value` in a text.
fn finds(kept: &Kept, value: &str) -> bool {
    kept.seen
        .holds(Some(&kept.keys.values), &format!("it is {value}, so"))
}

/// The app starts, with its file in `dir`.
fn starts(dir: &Path) {
    open(keys(), dir, STARTED);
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
    seen::remember_of(Path::new("/p"), "team", &read_here);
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
            text.replace("\"bytes\":28", "\"bytes\":29")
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
        let next = Kept::read(keys(), dir.path(), STARTED + 5);
        assert_eq!(next.unknown_before, Some(STARTED), "{how}");
    }
}

#[test]
fn a_file_of_another_machines_key_is_taken_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-of-one-machine-2m");
    let kept = Kept::read(keys_of("another machine"), dir.path(), STARTED);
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
    let (value, told) = ("Zq9-first-value-kept-Lm4", "Yw3-second-value-told-Kd8");
    let mut kept = read(dir.path());
    assert!(kept.remember(value, Some((Path::new("/p"), "team-vault")), STARTED));
    let telling = seen::Telling::of(&kept.keys.values, told);
    let next = kept.seen.told.taking(7, telling).unwrap().unwrap();
    kept.now_told(next);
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
    assert!(!holds(b"team-vault"));
}

#[test]
fn a_removed_vaults_values_go_from_the_file_and_another_vaults_stay() {
    let dir = tempfile::tempdir().unwrap();
    let (plane, other) = (Path::new("/p"), Path::new("/other"));
    let mut kept = read(dir.path());
    let mut keep = |value: &str, plane: &Path, vault: &str| {
        kept.remember(value, Some((plane, vault)), STARTED);
    };
    keep("only-of-the-team-vault-1a", plane, "team");
    keep("in-both-of-the-vaults-1b", plane, "team");
    keep("in-both-of-the-vaults-1b", plane, "mine");
    keep("a-value-of-my-vault-1c", plane, "mine");
    keep("of-another-projects-team-1d", other, "team");
    kept.write().unwrap();
    kept.owed = false;

    kept.vault_removed(plane, "team");

    assert!(kept.owed);
    assert!(
        finds(&kept, "only-of-the-team-vault-1a"),
        "it is masked until the app quits"
    );
    kept.write().unwrap();
    let mut next = read(dir.path());
    assert!(!finds(&next, "only-of-the-team-vault-1a"));
    assert!(finds(&next, "in-both-of-the-vaults-1b"));
    assert!(finds(&next, "a-value-of-my-vault-1c"));
    assert!(finds(&next, "of-another-projects-team-1d"));

    // One removed while the app was not told: the project opens with the vaults it has now.
    next.owed = false;
    next.only_vaults(plane, &["mine".to_owned()]);
    assert!(!next.owed, "every vault kept of it is there");
    next.only_vaults(plane, &[]);
    next.write().unwrap();
    let last = read(dir.path());
    assert!(!finds(&last, "a-value-of-my-vault-1c"));
    assert!(finds(&last, "of-another-projects-team-1d"));
}

#[test]
fn removing_a_vault_from_the_registry_lets_go_of_what_is_kept_of_it() {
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
    quits();
    starts(dir.path());
    assert!(!seen::holds(&value));
}

#[test]
fn a_value_past_the_bounds_is_known_until_the_app_quits_and_the_next_start_is_told() {
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "the-first-value-kept-5e");
    let mut kept = read(dir.path());
    for at in 0..VALUES_AT_MOST {
        assert_eq!(kept.unknown_next, None, "{at} more have room");
        assert!(kept.remember(&format!("v{at:05}"), None, STARTED + 7));
    }

    assert!(finds(&kept, "the-first-value-kept-5e"));
    assert_eq!(kept.unknown_before, None, "this process knows it");
    kept.write().unwrap();
    let next = Kept::read(keys(), dir.path(), STARTED + 9);
    assert!(!finds(&next, "the-first-value-kept-5e"));
    assert!(finds(&next, "v00000") && finds(&next, "v04095"));
    assert_eq!(next.unknown_before, Some(STARTED + 7));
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
    starts(dir.path());

    assert!(seen::holds("a-value-from-before-7u"));
    assert!(unknown_before().is_some_and(|unknown| unknown > STARTED));
}

#[test]
fn a_write_that_fails_leaves_no_older_file_behind() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-written-before-0j");
    let file = dir.path().join(FILE);
    starts(dir.path());
    seen::remember("a value learned as the disk is full 0k");
    {
        let _full = crate::rewrite::hook::set(|_, _| Err(io::Error::other("the disk is full")));
        assert!(!write_what_is_owed());
        assert!(!file.exists());
    }
    assert!(write_what_is_owed(), "it is still owed, and is written now");
    let kept = read(dir.path());
    assert!(finds(&kept, "a value learned as the disk is full 0k"));
    assert!(finds(&kept, "a-value-written-before-0j"));
}
