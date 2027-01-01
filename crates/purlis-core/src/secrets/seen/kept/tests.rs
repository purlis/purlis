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

std::thread_local! {
    /// What this test's thread synced to the disk, in turn.
    static SYNCED: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `path` was synced.
pub(super) fn synced(path: &Path) {
    SYNCED.with_borrow_mut(|all| all.push(path.to_path_buf()));
}

/// The keyring's item, kept in a file of the test's own.
struct InAFile(PathBuf);

impl Item for InAFile {
    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }

    fn is_the_apps(&self, _value: &str) -> bool {
        true
    }

    fn make(&self, value: &str) -> io::Result<()> {
        std::fs::write(&self.0, value)
    }

    fn change(&self, value: &str) -> io::Result<()> {
        self.make(value)
    }
}

fn epochs(dir: &Path) -> Epochs {
    Epochs::of(Arc::new(InAFile(dir.join("the-test-epoch"))))
}

/// What a keyring does as it is asked to hold a value: an error is its not taking it.
type Asked = Arc<dyn Fn() -> io::Result<()> + Send + Sync>;

/// What a keyring's item holds, who made it, and how often it was asked to change.
#[derive(Default)]
struct AnItem {
    as_asked: Option<Asked>,
    holds: Option<String>,
    another_programs: bool,
    made: usize,
    changed: usize,
}

/// A keyring that knows who made its item.
#[derive(Clone, Default)]
struct AKeyring(Arc<Mutex<AnItem>>);

impl AKeyring {
    fn item(&self) -> MutexGuard<'_, AnItem> {
        self.0.lock().unwrap()
    }

    /// How often the item was made anew, and changed in its place.
    fn asked(&self) -> (usize, usize) {
        let item = self.item();
        (item.made, item.changed)
    }

    /// Does `as_asked` each time it is asked to hold a value, from now on.
    fn does(&self, as_asked: impl Fn() -> io::Result<()> + Send + Sync + 'static) {
        self.item().as_asked = Some(Arc::new(as_asked));
    }

    /// It is asked to hold a value. The item is not held as it answers.
    fn answers(&self) -> io::Result<()> {
        let as_asked = self.item().as_asked.clone();
        as_asked.map_or(Ok(()), |as_asked| as_asked())
    }

    /// As [`starts`], with this keyring.
    fn starts(&self, dir: &Path) -> u64 {
        let (dir, started) = begins(true, Some(dir.to_path_buf())).expect("it keeps one");
        open(keys(), Epochs::of(Arc::new(self.clone())), &dir, started);
        started
    }

    /// An app that ran with this keyring, learned `value`, wrote it and quit, and has started again.
    fn starts_with_a_file_of(&self, dir: &Path, value: &str) {
        self.starts(dir);
        seen::remember(value);
        quits();
        self.starts(dir);
        assert!(seen::holds(value), "the file is whole");
    }

    /// What an app that starts reads in `dir`.
    fn read(&self, dir: &Path) -> Kept {
        let epochs = Epochs::of(Arc::new(self.clone()));
        Kept::read(keys(), epochs, dir, STARTED, false)
    }

    /// As [`Self::read`], with nothing unknown.
    fn read_with_all_known(&self, dir: &Path) -> Kept {
        Kept {
            unknown_before: None,
            ..self.read(dir)
        }
    }
}

impl Item for AKeyring {
    fn read(&self) -> Option<String> {
        self.item().holds.clone()
    }

    fn is_the_apps(&self, value: &str) -> bool {
        let item = self.item();
        !item.another_programs && item.holds.as_deref() == Some(value)
    }

    fn make(&self, value: &str) -> io::Result<()> {
        self.answers()?;
        let mut item = self.item();
        if item.another_programs {
            return Err(io::Error::other("another program's item is there"));
        }
        item.made += 1;
        item.holds = Some(value.to_owned());
        Ok(())
    }

    fn change(&self, value: &str) -> io::Result<()> {
        self.answers()?;
        let mut item = self.item();
        assert!(item.holds.is_some() && !item.another_programs);
        item.changed += 1;
        item.holds = Some(value.to_owned());
        Ok(())
    }
}

/// Has the keyring's item move on where it is to, for what `kept` holds, as [`moves_on`] does.
fn settled(kept: &mut Kept, again: bool) -> io::Result<()> {
    let answered = kept.to_move_on(again).map(|moving| moving.done());
    answered.map_or(Ok(()), |answered| kept.moved_on(answered))
}

/// Remembers `value` in what `kept` holds, as the app does.
fn learns(kept: &mut Kept, value: &str) -> bool {
    let more = kept.remember(value);
    settled(kept, false).unwrap();
    more
}

/// Writes what `kept` holds, as the app does.
fn writes(kept: &mut Kept) {
    settled(kept, true).unwrap();
    let begun = kept.begins_a_write().unwrap();
    let bytes = kept.write(&begun.epoch).unwrap();
    assert!(kept.landed(begun, bytes));
    let _ = std::fs::remove_file(kept.dir.join(UNWRITTEN));
}

/// A keyring that keeps nothing.
struct KeepsNone;

impl Item for KeepsNone {
    fn read(&self) -> Option<String> {
        None
    }

    fn is_the_apps(&self, _value: &str) -> bool {
        false
    }

    fn make(&self, _value: &str) -> io::Result<()> {
        Err(io::Error::other("the keyring is locked"))
    }

    fn change(&self, value: &str) -> io::Result<()> {
        self.make(value)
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
    let mut next = next.expect("it is taken");
    next.settles();
    kept.now_told(next, true);
}

/// Closed chats tell so much that what any other closed one told is let go of.
fn takes_all_the_room() {
    for at in 0..seen::TOLD_AT_MOST / seen::A_CHAT_TELLS_AT_MOST {
        // One byte over and over, so there is no part of it to look for.
        let much = "z".repeat(seen::A_CHAT_TELLS_AT_MOST - at);
        assert_eq!(seen::Teller::default().tell(&much), Ok(()));
    }
}

/// Closes chat `chat`, in what `kept` holds.
fn closes(kept: &mut Kept, chat: u64) {
    let mut next = kept.seen.told.closing(chat);
    next.settles();
    kept.now_told(next, false);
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
    writes(&mut kept);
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
            resealed(&body.replacen("\"v\":2", "\"v\":0", 1))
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

        let mut kept = read(dir.path());

        assert!(!finds(&kept, value), "{how}");
        assert!(kept.values.is_empty(), "{how}");
        assert_eq!(kept.unknown_before, Some(STARTED), "{how}");
        // It is replaced, and says so to the next start too.
        assert!(kept.owed, "{how}");
        writes(&mut kept);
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
    let why = read(dir.path()).take_the_file(false).unwrap_err();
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
    writes(&mut kept);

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
    writes(&mut kept);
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
    writes(&mut kept);
    let mut next = read(dir.path());
    assert_eq!(next.seen.told.chats.len(), seen::CLOSED_KEPT + 1);
    assert!(finds_told(&next, value), "the restart keeps it");

    tells(&mut next, 1 << 32, "told-by-one-chat-more-6t");
    closes(&mut next, 1 << 32);

    assert!(finds_told(&next, value));
    assert_eq!(next.seen.told.chats.len(), seen::CLOSED_KEPT + 1);
    assert!(finds_told(&next, "told-by-a-chat-closed-000"));
    assert_eq!(next.unknown_before, None);
}

/// #10619: what chats tell has only so much room, and what was told first makes it.
#[test]
fn what_a_window_takes_from_a_home_is_known_however_much_its_chats_tell_after() {
    use seen::given::{Masks, take_from_a_home};
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-7p");
    starts(dir.path());
    let value = "told-to-a-home-alone-7q in words";
    let (_, key) = searched_with_its_raw_key().expect("it is open");
    let masks = Masks::of_a_told(value, Some(key)).expect("it is made");
    assert!(take_from_a_home(&masks));
    assert!(!seen::found_for_a_phone(value).is_empty());

    let mut open = Vec::new();
    for chat in 0..=seen::TOLD_AT_MOST / seen::A_CHATS_OWN {
        let teller = seen::Teller::default();
        let much = format!("{chat:03} ").repeat(seen::A_CHATS_OWN / 4);
        for (at, part) in much.as_bytes().chunks(30_000).enumerate() {
            let part = format!("{at:02}{}", std::str::from_utf8(part).unwrap());
            if teller.tell(&part).is_err() {
                break;
            }
        }
        open.push(teller);
    }

    assert!(!seen::found_for_a_phone(value).is_empty());
}

/// #10619: so its chats are marked for the next start, whatever the file has room for.
#[test]
fn what_a_window_takes_from_a_home_is_in_no_file() {
    use seen::given::{Masks, take_from_a_home};
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-6p");
    starts(dir.path());
    let value = "told-to-a-home-alone-6q in words";
    let (_, key) = searched_with_its_raw_key().expect("it is open");
    let masks = Masks::of_a_told(value, Some(key)).expect("it is made");
    assert!(take_from_a_home(&masks));
    assert!(!seen::found_for_a_phone(value).is_empty());

    // It is let go of as the process ends.
    quits();

    assert!(!std::fs::exists(dir.path().join(UNWRITTEN)).unwrap());
    starts(dir.path());
    let (now, keyed) = searched().expect("it is open");
    assert!(now.told.found_in(&keyed, value).is_empty());
    assert_eq!(unknown_before(), None);
}

/// #10619: the chat that told the same here may close, and what it told goes with it.
#[test]
fn what_a_window_takes_from_a_home_is_known_still_once_a_chat_that_told_the_same_is_closed() {
    use seen::given::{Masks, take_from_a_home};
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-8p");
    starts(dir.path());
    let value = "told-here-and-to-a-home-alone-8q in words";
    let here = seen::Teller::default();
    here.tell(value).expect("it is kept");
    let (_, key) = searched_with_its_raw_key().expect("it is open");
    let masks = Masks::of_a_told(value, Some(key)).expect("it is made");

    assert!(take_from_a_home(&masks));

    drop(here);
    // No two have a part in common, as a part of one is looked for too: "070 071 072 …" is the seventh's.
    let of_another = |at: usize| {
        let parts: Vec<String> = (0..8).map(|part| format!("{at:02}{part}")).collect();
        parts.join(" ")
    };
    seen::Teller::default()
        .tell(&of_another(0))
        .expect("it is kept");
    takes_all_the_room();
    assert!(seen::found_for_a_phone(&of_another(0)).is_empty());
    assert!(!seen::found_for_a_phone(value).is_empty());
}

/// #10619: so the next start knows which chats what it lets go of has reached.
#[test]
fn a_list_has_the_same_id_after_a_restart_and_one_of_an_older_file_a_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut kept = read(dir.path());
    for at in [1, 2] {
        tells(&mut kept, at, &format!("told-by-chat-{at}-of-a-restart"));
    }
    let lists = |kept: &Kept| kept.seen.told.lists().cloned().collect::<Vec<String>>();
    let before = lists(&kept);
    assert_ne!(before[0], before[1]);
    writes(&mut kept);

    assert_eq!(lists(&read(dir.path())), before);
    let older = || -> OfAChat {
        let line = r#"{"bytes":1,"whole":"","short":{},"runs":""}"#;
        let line: ChatLine = serde_json::from_str(line).unwrap();
        line.chat(None).unwrap()
    };
    assert_ne!(older().list, older().list);
    assert!(!older().list.is_empty());
}

/// #10619: they are looked through one by one, and no value of theirs is let go of for that.
#[test]
fn a_start_with_more_lists_from_before_than_are_kept_keeps_two_as_one_and_marks_no_chat() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    let reader = |at: u64| format!("{at:026}");
    let value = |at: u64| format!("told-by-chat-{at:03}-of-many");
    let many = FROM_BEFORE_KEPT as u64 + 2;
    for at in 0..many {
        tells(&mut kept, at, &value(at));
        let list = &kept.seen.told.chats[&at].list;
        seen::marked::is_told(list, Some(&reader(at)), true);
    }
    writes(&mut kept);

    let mut next = read(dir.path());

    assert_eq!(next.seen.told.chats.len(), FROM_BEFORE_KEPT);
    assert!((0..many).all(|at| finds_told(&next, &value(at))));
    assert!(!seen::any_is_marked());
    assert_eq!(next.unknown_before, None);
    // The first of them has reached the chats of both.
    let key = next.keys.values.clone();
    let told = Arc::make_mut(&mut Arc::make_mut(&mut next.seen).told);
    assert!(told.lets_go_of_one());
    let gone = (0..many)
        .filter(|at| {
            !told.chats.values().any(|one| {
                let whole = seen::digest(&key, value(*at).as_bytes());
                one.whole.contains_key(&whole)
            })
        })
        .collect::<Vec<u64>>();
    told.settles();
    assert!(!gone.is_empty());
    for at in 0..many {
        assert_eq!(seen::is_marked(&reader(at)), gone.contains(&at), "{at}");
    }
}

/// #10619: with the file open, and after the next start too.
#[test]
fn what_a_closed_chat_told_marks_the_chats_it_reached_as_it_makes_room_in_the_file() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-9p");
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    starts(dir.path());
    let since = unknown_before();
    let [first, asked, other] = std::array::from_fn(|_| crate::reopen::mint());
    let tells = |at: usize, id: &str| {
        let value = format!("told-by-closed-chat-{at:03}");
        assert_eq!(
            seen::Teller::default().tell_read_by(&value, Some(id)),
            Ok(())
        );
    };
    tells(0, &first);
    seen::gives_words_unwritten(std::slice::from_ref(&first), true, &asked);
    for at in 1..2 * seen::CLOSED_KEPT {
        tells(at, &crate::reopen::mint());
    }
    assert!(!seen::any_is_marked(), "there is room for each");

    takes_all_the_room();

    assert!(seen::is_marked(&first) && seen::is_marked(&asked));
    assert!(!seen::is_marked(&other));
    assert_eq!(unknown_before(), since, "it is known whom it reached");
    quits();
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    assert!(seen::is_marked(&first) && seen::is_marked(&asked));
}

/// #10619: before the file is open there is nothing yet that says since when something is unknown.
#[test]
fn what_is_let_go_of_before_the_file_is_open_marks_the_chats_there_were_and_leaves_the_file_whole()
{
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    a_file_with(dir.path(), "a-value-from-before-5p");
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    let (folder, started) = begins(true, Some(dir.path().to_path_buf())).expect("it keeps one");
    let told = seen::Teller::default().tell("told-before-it-is-open-5q");
    assert_eq!(told, Ok(()));
    let (before, after) = (crate::reopen::mint(), crate::reopen::mint());
    began_here(&before);
    takes_all_the_room();
    began_here(&after);

    open(keys(), epochs(&folder), &folder, started);

    assert!(seen::is_marked(&before) && !seen::is_marked(&after));
    assert!(seen::holds("a-value-from-before-5p"));
}

/// #10619: one app over many days, with one chat that hands out tasks all along. Each task is given its words and
/// gives it a report, so what any task read may have reached every task after it. Each reads one long value they
/// all read, as a key file is, and a token of its own. The days are as many as it takes for that value, counted
/// once for each task, to be more than is kept of all chats together.
#[test]
fn days_of_tasks_mark_no_chat_and_what_is_let_go_of_after_them_marks_each_it_reached() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    const DAYS: usize = 10;
    const TASKS_A_DAY: usize = 16;
    const SHARED: usize = 4096;
    const { assert!(DAYS * TASKS_A_DAY * SHARED > seen::TOLD_AT_MOST) };
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let place = || dir.path().to_path_buf();
    let hands = |from: &String, to: &String| {
        seen::gives_words_unwritten(std::slice::from_ref(from), true, to);
        seen::marks_are_written();
    };
    let random = |many: usize| (0..many).map(|_| crate::reopen::mint()).collect::<String>();
    let lead = crate::reopen::mint();
    let mut everyones = random(SHARED / 26 + 1);
    everyones.truncate(SHARED);
    let mut read: Vec<(String, String)> = Vec::new();
    let mut tasks: Vec<String> = Vec::new();
    let mut since = None;
    let mut not_known = 0;

    for day in 0..DAYS {
        seen::starts_again_for_tests(Some(place()));
        keyring.starts(dir.path());
        if day == 0 {
            began_here(&lead);
            since = unknown_before();
        }
        seen::is_open(&lead);
        let of_the_lead = seen::Teller::default();
        assert_eq!(of_the_lead.tell_read_by(&everyones, Some(&lead)), Ok(()));
        for _ in 0..TASKS_A_DAY {
            let task = crate::reopen::mint();
            began_here(&task);
            seen::is_open(&task);
            hands(&lead, &task);
            let teller = seen::Teller::default();
            let own = format!("tk_{}", random(2));
            for value in [&everyones, &own] {
                assert_eq!(teller.tell_read_by(value, Some(&task)), Ok(()));
            }
            read.push((own, task.clone()));
            hands(&task, &lead);
            drop(teller);
            seen::is_closed(&task);
            tasks.push(task);
            not_known += seen::lists_not_known_for_tests();
        }
        assert!(
            !seen::any_is_marked(),
            "on day {day} a phone reads each of them"
        );
        quits();
    }

    seen::starts_again_for_tests(Some(place()));
    keyring.starts(dir.path());
    seen::is_open(&lead);
    // No step of it left a list of which not every chat is known.
    assert_eq!(not_known + seen::lists_not_known_for_tests(), 0);
    // A phone reads each of them, and finds a mask for each value.
    assert!(!seen::any_is_marked());
    assert_eq!(unknown_before(), since);
    assert!(tasks.iter().chain([&lead]).all(|id| began(id) >= since));
    let is_masked = |value: &String| !seen::found_for_a_phone(value).is_empty();
    assert!(is_masked(&everyones) && read.iter().all(|(value, _)| is_masked(value)));

    // Then there is no more room for any.
    takes_all_the_room();

    assert!(
        seen::lists_not_known_for_tests() > 0,
        "those that took it have no known reader"
    );
    assert!(!is_masked(&everyones) && !read.iter().any(|(value, _)| is_masked(value)));
    assert!(read.iter().all(|(_, reader)| seen::is_marked(reader)));
    assert!(seen::is_marked(&lead));
    let after = crate::reopen::mint();
    began_here(&after);
    assert!(!seen::is_marked(&after));
    hands(&lead, &after);
    assert!(seen::is_marked(&after));
}

/// What `many` chats told, closed or not: of each `runs` runs, from one for each of `at`.
fn told_with_runs(many: usize, runs: usize, closed: bool, at: &dyn Fn(usize) -> usize) -> Told {
    let mut told = Told::default();
    for one in 0..many {
        let digest = |at: usize| {
            let mut one = [0u8; 32];
            one[..size_of::<usize>()].copy_from_slice(&at.to_le_bytes());
            one
        };
        let list = OfAChat {
            list: format!("{one:026}"),
            runs: (at(one)..at(one) + runs).map(digest).collect(),
            ..OfAChat::default()
        };
        told.chats.insert(one as u64, Arc::new(list));
        if closed {
            told.closed.insert(one as u64);
        }
    }
    told
}

/// #10619: as many runs as all that is kept in memory may have, none like another.
#[test]
fn the_file_holds_all_that_the_closed_chats_told_and_is_read_back() {
    const MANY: usize = 4;
    let runs = 2 * seen::A_CHAT_TELLS_AT_MOST;
    assert_eq!(MANY * seen::A_CHAT_TELLS_AT_MOST, seen::TOLD_AT_MOST);
    let told = told_with_runs(MANY, runs, true, &|at| at * runs);

    let written = chat_lines(&told);

    assert_eq!((written.lines.len(), written.left_out), (MANY, false));
    let bytes: usize = written.lines.iter().map(|line| line.runs.len()).sum();
    // With as much as there may be of the values the app read itself.
    let most = written.runs.len() + bytes + DIGESTS_AT_MOST * 48;
    assert!((most as u64) < MOST_BYTES, "{most}");
    let table = parted(&written.runs).unwrap();
    for (line, was) in written.lines.into_iter().zip(told.chats.values()) {
        assert!(line.chat(Some(&table)).unwrap().runs == was.runs);
    }
}

/// #10619: one value that many chats read is there once.
#[test]
fn a_run_that_many_chats_told_is_in_the_file_once() {
    let one = chat_lines(&told_with_runs(1, 4_000, true, &|_| 0));

    let many = chat_lines(&told_with_runs(64, 4_000, true, &|_| 0));

    assert_eq!(one.runs, many.runs);
    assert_eq!(many.lines.len(), 64);
}

/// The next start would not mask it, and says so.
#[test]
fn a_file_with_no_room_for_all_that_open_chats_told_says_that_more_was_known() {
    let runs = TOLD_DIGESTS_AT_MOST / 2;
    let told = told_with_runs(2, runs, false, &|at| at * runs);

    let written = chat_lines(&told);

    assert_eq!((written.lines.len(), written.left_out), (1, true));
}

/// #10619: an app from before wrote each chat's runs whole, and no value's size.
#[test]
fn a_file_of_the_version_before_is_read_and_a_place_that_is_not_there_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut kept = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    let values = [
        "told-by-an-app-from-before-1k",
        "told-by-an-app-from-before-2k",
    ];
    for (at, value) in (0..).zip(values) {
        tells(&mut kept, at, value);
    }
    writes(&mut kept);
    let path = dir.path().join(FILE);
    let text = std::fs::read_to_string(&path).unwrap();
    let of_now: File = serde_json::from_str(text.split_once('\n').unwrap().1).unwrap();
    let table = parted(&of_now.runs).unwrap();
    let rewritten = |file: &File| {
        let body = serde_json::to_string(file).unwrap();
        let seal = BASE64.encode(kept.keys.seal_of(&body).finalize().into_bytes());
        std::fs::write(&path, format!("{seal}\n{body}")).unwrap();
    };
    let mut before = File {
        v: V_OF_RUNS_APART,
        runs: String::new(),
        ..of_now
    };
    for line in &mut before.chats {
        line.runs = joined(&at_places(&line.runs, &table).unwrap());
        line.sizes.clear();
    }

    rewritten(&before);

    let next = read(dir.path());
    assert!(values.iter().all(|value| finds_told(&next, value)));
    assert_eq!(next.unknown_before, None);
    assert_eq!(next.seen.told.bytes(), values.concat().len());

    // The same lines in a file of now name places it has not.
    before.v = V;
    rewritten(&before);
    let next = read(dir.path());
    assert_eq!(next.unknown_before, Some(STARTED));
    assert!(!finds_told(&next, values[0]));
}

#[test]
fn what_a_chat_open_at_the_restart_told_marks_the_chats_there_were_once_it_makes_room() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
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
    writes(&mut kept);
    seen::starts_again_for_tests(Some(dir.path().to_path_buf()));
    let mut next = read(dir.path());
    assert!(finds_told(&next, value), "the restart keeps it");
    assert_eq!(next.unknown_before, None);

    tells(&mut next, 1 << 32, "told-by-a-chat-of-this-start-6w");

    assert!(!finds_told(&next, value), "it made room");
    // Which chat that was is not known here, so neither is whom it reached.
    assert!(seen::is_marked(&crate::reopen::mint()));
    assert_eq!(next.unknown_before, None);
}

#[test]
fn a_chat_that_told_the_same_after_each_restart_is_kept_once() {
    let dir = tempfile::tempdir().unwrap();
    let value = "told-again-after-each-restart-2b";
    let mut kept = read(dir.path());
    for at in 0..3 {
        tells(&mut kept, (1 << 32) + at, value);
        writes(&mut kept);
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
    writes(&mut kept);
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
    let mut kept = Kept::read(
        keys(),
        Epochs::of(Arc::new(KeepsNone)),
        dir.path(),
        STARTED,
        false,
    );
    assert!(kept.remember("a-value-no-epoch-is-kept-for-7n"));
    let why = settled(&mut kept, true).unwrap_err();
    assert_eq!(why.to_string(), "the keyring is locked");
    assert!(kept.begins_a_write().is_err());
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
    let small = 100_000;
    assert_eq!(pause_before_a_write(None, 0), ms(0));
    assert_eq!(pause_before_a_write(Some(ms(0)), small), ms(1000));
    assert_eq!(pause_before_a_write(Some(ms(300)), small), ms(700));
    assert_eq!(pause_before_a_write(Some(ms(1500)), small), ms(0));
}

#[test]
fn the_larger_the_file_the_longer_the_next_write_waits() {
    let after = |since, bytes| pause_before_a_write(Some(Duration::from_secs(since)), bytes);
    let full = 11 * 1024 * 1024;
    assert_eq!(after(0, full), Duration::from_secs(44));
    assert_eq!(after(40, full), Duration::from_secs(4));
    assert_eq!(after(60, full), Duration::ZERO);
    assert_eq!(after(0, 1024 * 1024), Duration::from_secs(4));
}

#[test]
fn a_file_whose_item_the_app_did_not_make_is_taken_as_empty() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let mut kept = keyring.read_with_all_known(dir.path());
    assert!(kept.remember("a-value-of-a-whole-file-2q"));
    writes(&mut kept);
    let whole = keyring.read(dir.path());
    assert!(finds(&whole, "a-value-of-a-whole-file-2q"));
    assert_eq!(whole.unknown_before, None);

    // The item holds the same as before, and is not the app's.
    keyring.item().another_programs = true;

    let kept = keyring.read(dir.path());
    assert!(!finds(&kept, "a-value-of-a-whole-file-2q"));
    assert_eq!(kept.unknown_before, Some(STARTED));
}

#[test]
fn an_older_file_is_taken_as_empty_where_the_item_holds_the_epoch_it_names() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let file = dir.path().join(FILE);
    let mut kept = keyring.read_with_all_known(dir.path());
    assert!(kept.remember("a-value-of-the-older-file-2r"));
    writes(&mut kept);
    let older = std::fs::read_to_string(&file).unwrap();
    let body: File = serde_json::from_str(older.split_once('\n').unwrap().1).unwrap();
    assert!(kept.remember("a-value-of-the-newer-file-2s"));
    writes(&mut kept);
    assert_eq!(keyring.read(dir.path()).unknown_before, None);

    std::fs::write(&file, older).unwrap();
    keyring.item().holds = Some(body.epoch);

    let kept = keyring.read(dir.path());
    assert!(!finds(&kept, "a-value-of-the-older-file-2r"));
    assert_eq!(kept.unknown_before, Some(STARTED));
}

#[test]
fn a_file_without_its_mark_is_taken_as_empty_once_a_value_was_learned_since() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let mark = dir.path().join(UNWRITTEN);
    let marked = || {
        let epochs = Epochs::of(Arc::new(keyring.clone()));
        Kept::read(keys(), epochs, dir.path(), STARTED, true)
    };
    let mut kept = keyring.read_with_all_known(dir.path());
    assert!(kept.remember("a-value-of-the-last-write-4x"));
    writes(&mut kept);
    assert!(learns(&mut kept, "a-value-learned-since-4y"));
    assert!(mark.exists());
    // With its mark the file is read, and says what came before is unknown.
    let read = marked();
    assert!(finds(&read, "a-value-of-the-last-write-4x"));
    assert_eq!(read.unknown_before, Some(STARTED));

    std::fs::remove_file(&mark).unwrap();

    let read = keyring.read(dir.path());
    assert!(!finds(&read, "a-value-of-the-last-write-4x"));
    assert_eq!(read.unknown_before, Some(STARTED));

    // So it is where the value is learned as a write is under way.
    let begun = kept.begins_a_write().unwrap();
    let under_way = kept.clone();
    assert!(learns(&mut kept, "a-value-learned-as-it-is-written-4z"));
    let bytes = under_way.write(&begun.epoch).unwrap();
    assert!(!kept.landed(begun, bytes));
    assert!(finds(&marked(), "a-value-learned-since-4y"));
    let read = keyring.read(dir.path());
    assert!(!finds(&read, "a-value-learned-since-4y"));
    writes(&mut kept);
    let read = keyring.read(dir.path());
    assert!(finds(&read, "a-value-learned-as-it-is-written-4z"));
    assert_eq!(read.unknown_before, None);
}

#[test]
fn a_write_that_is_not_known_to_have_landed_is_followed_by_one_of_another_epoch() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let mut kept = keyring.read_with_all_known(dir.path());
    assert!(kept.remember("a-value-of-the-write-5a"));
    let mut epochs = BTreeSet::new();
    for _ in 0..5 {
        // It is on the disk, and said not to be.
        settled(&mut kept, true).unwrap();
        let begun = kept.begins_a_write().unwrap();
        kept.write(&begun.epoch).unwrap();
        kept.did_not_land(&begun);
        assert!(epochs.insert(begun.epoch), "each has its own");
        assert!(kept.on_disk.len() <= 2);
    }
    assert!(learns(&mut kept, "a-value-learned-after-it-5b"));
    let _ = std::fs::remove_file(dir.path().join(UNWRITTEN));
    assert!(!finds(&keyring.read(dir.path()), "a-value-of-the-write-5a"));

    writes(&mut kept);

    let read = keyring.read(dir.path());
    assert!(finds(&read, "a-value-learned-after-it-5b"));
    assert_eq!(read.unknown_before, None);
}

#[test]
fn a_file_is_not_taken_once_the_keyring_did_not_take_the_epoch_after_it() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts_with_a_file_of(dir.path(), "a value of the last write 6a");
    keyring.does(|| Err(io::Error::other("the keyring is locked")));
    seen::remember("a value learned as the keyring is locked 6b");
    assert!(seen::holds("a value learned as the keyring is locked 6b"));
    is_stopped();
    let _ = std::fs::remove_file(dir.path().join(UNWRITTEN));

    let started = keyring.starts(dir.path());

    assert!(!seen::holds("a value of the last write 6a"));
    assert_eq!(unknown_before(), Some(started));
}

#[test]
fn a_file_that_lands_after_the_keyring_did_not_take_an_epoch_is_not_taken() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts(dir.path());
    seen::remember("a value of the write under way 6c");
    let asked = keyring.clone();
    {
        let _meanwhile = crate::rewrite::hook::set(move |_, _| {
            asked.does(|| Err(io::Error::other("the keyring is locked")));
            seen::remember("a value learned as it is written 6d");
            Ok(())
        });
        write_what_is_owed();
    }
    assert!(seen::holds("a value learned as it is written 6d"));
    is_stopped();
    let _ = std::fs::remove_file(dir.path().join(UNWRITTEN));

    let started = keyring.starts(dir.path());

    assert!(!seen::holds("a value of the write under way 6c"));
    assert_eq!(unknown_before(), Some(started));
}

#[test]
fn a_file_of_a_write_that_failed_once_it_was_there_is_not_taken_where_the_keyring_took_no_epoch() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts(dir.path());
    seen::remember("a value of the write that failed 6m");
    let asked = keyring.clone();
    {
        let _meanwhile = crate::rewrite::hook::set(move |file, written| {
            asked.does(|| Err(io::Error::other("the keyring is locked")));
            seen::remember("a value learned as it is written 6n");
            // The file is in its place, and the write says it failed.
            std::fs::copy(written, file)?;
            Err(io::Error::other("the disk went away"))
        });
        assert!(!write_what_is_owed());
    }
    is_stopped();
    let _ = std::fs::remove_file(dir.path().join(UNWRITTEN));

    let started = keyring.starts(dir.path());

    assert!(!seen::holds("a value of the write that failed 6m"));
    assert_eq!(unknown_before(), Some(started));
}

#[test]
fn a_file_that_could_not_be_removed_is_removed_as_the_next_value_is_learned() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts_with_a_file_of(dir.path(), "a value of the last write 6p");
    let (file, aside) = (dir.path().join(FILE), dir.path().join("aside"));
    keyring.does(|| Err(io::Error::other("the keyring is locked")));
    // A folder in its place, which is not removed as a file is.
    std::fs::rename(&file, &aside).unwrap();
    std::fs::create_dir(&file).unwrap();
    seen::remember("a value learned as it stays 6q");
    std::fs::remove_dir(&file).expect("it is still there");
    std::fs::rename(&aside, &file).unwrap();
    std::fs::remove_file(dir.path().join(UNWRITTEN)).unwrap();

    seen::remember("a value learned after it 6r");

    assert!(!file.exists());
    assert!(dir.path().join(UNWRITTEN).exists());
}

#[test]
fn a_keyring_that_did_not_take_an_epoch_is_asked_again_by_the_next_write_alone() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts_with_a_file_of(dir.path(), "a value of the last write 6e");
    let unknown = unknown_before();
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    keyring.does(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Err(io::Error::other("the keyring is locked"))
    });

    seen::remember("a value learned as it is locked 6f");
    seen::remember("another learned as it is locked 6g");

    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(!write_what_is_owed());
    assert_eq!(asked.load(Ordering::SeqCst), 2);

    // Once it takes one, all this run knows is written.
    keyring.does(|| Ok(()));
    assert!(write_what_is_owed());
    is_stopped();
    keyring.starts(dir.path());
    assert!(seen::holds("a value of the last write 6e"));
    assert!(seen::holds("a value learned as it is locked 6f"));
    assert!(seen::holds("another learned as it is locked 6g"));
    assert_eq!(unknown_before(), unknown);
}

#[test]
fn the_keyrings_item_moves_on_before_the_mark_is_made() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts_with_a_file_of(dir.path(), "a value of the last write 6h");
    let mark = dir.path().join(UNWRITTEN);
    assert!(!mark.exists(), "nothing is owed");
    let marked = Arc::new(Mutex::new(Vec::new()));
    let (seen_there, at) = (Arc::clone(&marked), mark.clone());
    keyring.does(move || {
        seen_there.lock().unwrap().push(at.exists());
        Ok(())
    });

    seen::remember("a value learned since 6i");

    assert_eq!(*marked.lock().unwrap(), [false]);
    assert!(mark.exists());
}

#[test]
fn a_text_is_masked_while_the_keyring_has_not_answered() {
    use std::sync::mpsc;
    const LONG: Duration = Duration::from_secs(10);
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    keyring.starts_with_a_file_of(dir.path(), "a value of the last write 6j");
    let (asks, is_asked) = mpsc::channel();
    let (answer, answered) = mpsc::channel::<()>();
    let answered = Mutex::new(answered);
    keyring.does(move || {
        let _ = asks.send(());
        // Until the test lets go of its end.
        let _ = answered.lock().unwrap().recv();
        Ok(())
    });
    let learns = std::thread::spawn(|| seen::remember("a value learned since 6k"));
    is_asked.recv_timeout(LONG).expect("the keyring is asked");

    let (tells, told) = mpsc::channel();
    let masks = std::thread::spawn(move || {
        let _ = tells.send(masked_for_a_phone("It has a value learned since 6k."));
    });
    let shown = told.recv_timeout(LONG).ok().flatten();
    let is_learned = learns.is_finished();
    drop(answer);

    assert_eq!(shown, Some(format!("It has {MASK}.")));
    assert!(!is_learned, "it waits for the keyring");
    learns.join().unwrap();
    masks.join().unwrap();
}

#[test]
fn the_keyrings_item_is_made_once_and_then_changed_in_its_place() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let mut kept = keyring.read_with_all_known(dir.path());
    for at in 0..3 {
        assert!(kept.remember(&format!("a-value-of-write-{at}")));
        writes(&mut kept);
    }
    assert_eq!(keyring.asked(), (1, 2));

    // The next start proves it the app's, and changes it too.
    let mut next = keyring.read(dir.path());
    assert!(finds(&next, "a-value-of-write-2"));
    assert!(next.remember("a-value-of-the-next-start"));
    writes(&mut next);
    assert_eq!(keyring.asked(), (1, 3));
}

#[test]
fn the_keyring_is_asked_for_a_write_only_where_more_is_known() {
    let (dir, keyring) = (tempfile::tempdir().unwrap(), AKeyring::default());
    let mut kept = keyring.read_with_all_known(dir.path());
    tells(&mut kept, 1, "told-by-the-first-chat-3t");
    writes(&mut kept);
    let (made, changed) = keyring.asked();
    let before = std::fs::read(dir.path().join(FILE)).unwrap();

    closes(&mut kept, 1);
    writes(&mut kept);

    assert_ne!(std::fs::read(dir.path().join(FILE)).unwrap(), before);
    assert_eq!(keyring.asked(), (made, changed), "it only says one closed");
    let next = keyring.read(dir.path());
    assert!(finds_told(&next, "told-by-the-first-chat-3t"));
    assert_eq!(
        (next.unknown_before, next.seen.told.closed.len()),
        (None, 1)
    );

    tells(&mut kept, 2, "told-by-the-second-chat-3u");
    writes(&mut kept);
    assert_eq!(keyring.asked(), (made, changed + 1));
}

#[test]
fn a_file_is_read_no_further_than_one_byte_past_the_most() {
    /// Counts what is read of it.
    struct Counted<'a>(io::Take<io::Repeat>, &'a mut u64);
    impl io::Read for Counted<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            let read = self.0.read(into)?;
            *self.1 += read as u64;
            Ok(read)
        }
    }
    let of = |bytes: u64, most: u64| {
        let mut read = 0;
        let all = read_at_most(Counted(io::repeat(b'a').take(bytes), &mut read), most);
        (all.map(|all| all.len()).ok(), read)
    };
    assert_eq!(of(1000, 1000), (Some(1000), 1000));
    assert_eq!(of(1_000_000, 1000), (None, 1001));
}

#[test]
fn the_mark_is_on_the_disk_before_a_value_counts_as_learned() {
    let above = tempfile::tempdir().unwrap();
    let dir = above.path().join(DIR);
    let mark = dir.join(UNWRITTEN);
    let mut kept = Kept::read(keys(), epochs(above.path()), &dir, STARTED, false);
    SYNCED.take();

    assert!(learns(&mut kept, "a-value-marked-as-learned-8a"));

    assert!(mark.exists());
    let all = [mark.clone(), dir.clone(), above.path().to_path_buf()];
    assert_eq!(SYNCED.take(), all);
    // It stays until a write lands, so the next value waits on no disk.
    assert!(learns(&mut kept, "a-value-marked-as-learned-8b"));
    assert_eq!(SYNCED.take(), <[PathBuf; 0]>::default());
    writes(&mut kept);
    assert!(learns(&mut kept, "a-value-marked-as-learned-8c"));
    assert_eq!(SYNCED.take(), [mark, dir]);
}

#[test]
fn a_chat_is_from_before_unless_the_app_saw_it_begin_whatever_time_its_id_has() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let id_at = |ms| ulid::Ulid::from_parts(ms, 7).to_string();
    let dir = tempfile::tempdir().unwrap();
    // There is no file, so what came before this start is unknown.
    let started = starts(dir.path());
    assert_eq!(unknown_before(), Some(started));
    // Made as the clock ran ahead, and put back only by a later start.
    let ahead = id_at(started + 60_000);
    // Begun in this run, the second as the clock ran behind.
    let (new, behind) = (id_at(started + 60_001), id_at(started - 60_000));
    began_here(&new);
    began_here(&behind);
    assert_eq!(began(&new), Some(started + 60_001));
    assert_eq!(began(&behind), Some(started));

    quits();
    starts(dir.path());

    assert_eq!(unknown_before(), Some(started), "the file is whole");
    assert_eq!(began(&new), Some(started + 60_001));
    assert_eq!(began(&behind), Some(started));
    assert_eq!(began(&ahead), Some(0));
}

#[test]
fn a_chat_the_person_lets_phones_be_shown_whole_is_so_after_a_restart_until_more_is_unknown() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // There is no file, so what came before this start is unknown.
    let started = starts(dir.path());
    let (said, not_said) = (crate::reopen::mint(), crate::reopen::mint());

    show_whole(&said);

    assert!(is_shown_whole(&said));
    assert!(!is_shown_whole(&not_said));
    // When it began is as it was: it is from before all the same.
    assert_eq!(began(&said), Some(0));
    quits();
    starts(dir.path());
    assert_eq!(unknown_before(), Some(started), "the file is whole");
    assert!(is_shown_whole(&said));

    // The file is gone, so the next start knows less than the person said it of.
    quits();
    std::fs::remove_file(dir.path().join(FILE)).unwrap();
    starts(dir.path());
    assert!(!is_shown_whole(&said));
}

#[test]
fn a_chat_the_person_takes_back_is_shown_whole_no_more_also_where_the_app_is_stopped_at_once() {
    if !crate::testrun::has_the_process_to_itself() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    starts(dir.path());
    let said = crate::reopen::mint();
    show_whole(&said);
    quits();
    starts(dir.path());
    assert!(is_shown_whole(&said), "the file has it");
    let before = times_said();

    show_whole_no_more(&said);

    assert!(!is_shown_whole(&said));
    assert!(times_said() > before);
    // Nothing is written after it, so the file has it still.
    is_stopped();
    starts(dir.path());
    assert!(!is_shown_whole(&said));

    // And where it is written.
    show_whole(&said);
    show_whole_no_more(&said);
    quits();
    starts(dir.path());
    assert!(!is_shown_whole(&said));
}

#[test]
fn what_the_person_said_of_a_chat_goes_as_more_becomes_unknown_and_needs_no_new_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let mut kept = read(dir.path());
    writes(&mut kept);
    kept.shows_whole("a chat".to_owned());
    assert!(
        kept.owed && !kept.behind,
        "the file only says less without it"
    );
    writes(&mut kept);
    assert!(read(dir.path()).shown_whole.contains("a chat"));

    kept.is_unknown_before(STARTED + 5);

    assert!(kept.shown_whole.is_empty());
    writes(&mut kept);
    assert!(read(dir.path()).shown_whole.is_empty());
    // Where nothing is unknown there is nothing to say it of.
    let mut whole = Kept {
        unknown_before: None,
        ..read(dir.path())
    };
    whole.shows_whole("a chat".to_owned());
    assert!(whole.shown_whole.is_empty());
}

#[test]
fn a_file_with_no_room_for_all_the_app_read_says_that_more_was_known_and_has_all_the_chats_told() {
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
    writes(&mut kept);

    let bytes = std::fs::metadata(dir.path().join(FILE)).unwrap().len();
    assert!((11_500_000..13_500_000).contains(&bytes), "{bytes}");
    assert!(kept.more_known, "the first it read made room");
    let next = read_at(dir.path(), STARTED + 3);
    assert_eq!(next.unknown_before, Some(STARTED + 3));
    assert!(finds(&next, &long(8, 16 * 1024)));
    assert!(finds_told(&next, &long(16, 16 * 1024)));
    assert!(finds_told(&next, &long(24, 16 * 1024)));
}
