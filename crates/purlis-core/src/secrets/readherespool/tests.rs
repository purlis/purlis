// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The read-here spool** (#9961): a sandboxed chat's read-here line kept while no app listens,
//! read once by the app as that chat's claim, names only, bounded for whatever a chat puts in its
//! folder, never through a link, and its own chat's alone.

use super::*;

/// The lasting ids of chats 7 and 8.
const SEVEN: &str = "01J9CHAT000000000000000007";
const EIGHT: &str = "01J9CHAT000000000000000008";

/// The key each folder a test makes is of.
fn key_of(folder: &Path) -> PromptSalt {
    let name = folder.file_name().unwrap().to_str().unwrap();
    ["7a", "8b", "9c"]
        .map(salt)
        .into_iter()
        .find(|key| StartKey::of(key).names(name))
        .unwrap_or_else(|| salt("7a"))
}

/// [`super::append`], by the start whose folder it is.
fn append(folder: &Path, token: &ChatToken, read: &VaultReadHereAsk) -> io::Result<u64> {
    super::append(folder, token, &key_of(folder), read)
}

/// [`super::keep_started_as`], for the start whose folder it is.
fn keep_started_as(keys: &Path, folder: &Path, persona: Option<&str>) -> io::Result<()> {
    super::keep_started_as(keys, folder, &key_of(folder), persona, None)
}

/// [`super::ended`], of every folder the chat has now.
fn ended(
    project: &Path,
    keys: &Path,
    chat: &str,
    each: &mut dyn FnMut(Heard),
) -> io::Result<Drained> {
    super::ended(project, keys, &folders_of(project, keys, chat)?, each)
}

/// A project whose hook socket is its own, `.purlis/app/hooks.sock`, with keys issued to chats
/// 7 and 8 and each chat's folder made in the app's data folder, as its start makes it.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    /// The app's data folder.
    data: PathBuf,
    spool: PathBuf,
    /// The project's folder of the spool.
    project: PathBuf,
    /// The hook spool, whose `keys.json` holds the chats' keys.
    keys: PathBuf,
    seven: ChatToken,
    eight: ChatToken,
    sevens: PathBuf,
    eights: PathBuf,
}

fn salt(of: &str) -> PromptSalt {
    PromptSalt::of_key(&of.repeat(32)).unwrap()
}

fn project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    let data = dir.path().join("data/dev.purlis.app");
    let spool = data.join("read-here");
    let keys = root.join(".purlis/app/spool");
    std::fs::create_dir_all(root.join(".purlis/app")).unwrap();
    let seven = ChatToken::from("7777777777777777777777777777777777777777777777777777777777777777");
    let eight = ChatToken::from("8888888888888888888888888888888888888888888888888888888888888888");
    spool::remember(&keys, 7, &seven).unwrap();
    spool::remember(&keys, 8, &eight).unwrap();
    let sevens = ready(&spool, &root, SEVEN, &salt("7a")).unwrap();
    let eights = ready(&spool, &root, EIGHT, &salt("8b")).unwrap();
    for folder in [&sevens, &eights] {
        keep_started_as(&keys, folder, None).unwrap();
    }
    Project {
        project: project_in(&spool, &root),
        _dir: dir,
        root,
        data,
        spool,
        keys,
        seven,
        eight,
        sevens,
        eights,
    }
}

fn read(chat: u32, keys: &[&str]) -> VaultReadHereAsk {
    VaultReadHereAsk {
        chat,
        vault: "team".into(),
        keys: keys.iter().map(|key| (*key).to_owned()).collect(),
    }
}

fn drained(project: &Project) -> (Vec<Heard>, Drained) {
    let mut heard = Vec::new();
    let drained = drain(&project.project, &project.keys, &mut |item| {
        heard.push(item);
    })
    .unwrap();
    (heard, drained)
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// `run`, on a thread of its own, in a time no hang would take: a pipe opened to be read, with
/// nobody writing it, waits for ever.
fn in_time<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(run());
    });
    wait.recv_timeout(Duration::from_secs(30))
        .expect("the read did not hang")
}

#[test]
fn a_line_kept_while_no_app_listens_is_read_once_as_the_chats_claim() {
    let project = project();
    let said = read(7, &["TOKEN", "KUBECONFIG"]);
    assert_eq!(append(&project.sevens, &project.seven, &said).unwrap(), 1);

    let (heard, counted) = drained(&project);
    assert_eq!(heard, [Heard::Claim(said, StartedAs::As(None))]);
    assert_eq!(counted.claims, 1);
    assert_eq!(files_in(&project.sevens), 0, "read once, then removed");
    assert!(drained(&project).0.is_empty());
}

#[test]
fn a_chats_folder_is_in_the_apps_data_folder_under_its_project_and_nobody_elses_to_open() {
    let project = project();
    assert_eq!(project.sevens.parent(), Some(project.project.as_path()));
    assert_eq!(project.project.parent(), Some(project.spool.as_path()));
    for folder in [&project.spool, &project.project, &project.sevens] {
        assert_eq!(mode_of(folder), 0o700, "{}", folder.display());
    }
    // Outside the project, whose state folder a Claude Code chat's sandbox denies whole.
    assert!(!project.sevens.starts_with(&project.root));
}

#[test]
fn each_start_of_a_chat_has_a_folder_no_other_chat_can_name() {
    let name = folder_name(SEVEN, &salt("7a")).unwrap();
    let (chat, rest) = name.split_once('.').unwrap();
    // The chat's id as a number, which reads back as it.
    let id: u128 = chat.parse().unwrap();
    assert_eq!(chat.len(), 39);
    assert_eq!(ulid::Ulid::from(id).to_string(), SEVEN);
    assert_eq!(rest.len(), 32);
    assert_ne!(name, folder_name(SEVEN, &salt("8b")).unwrap());
    assert!(!salt("7a").expose().contains(rest));
    for no_chat in ["", "7", "..", "../../x", "not-a-chats-id"] {
        assert_eq!(folder_name(no_chat, &salt("7a")), None, "{no_chat:?}");
    }
}

#[test]
fn a_line_another_chats_token_signed_is_rejected_in_this_chats_folder_and_never_read() {
    let project = project();
    // Chat 8 writes into chat 7's folder, as chat 7: neither line checks.
    append(&project.sevens, &project.eight, &read(7, &["TOKEN"])).unwrap();
    append(&project.sevens, &project.eight, &read(7, &["OTHER"])).unwrap();

    let (heard, counted) = drained(&project);
    assert_eq!(counted.claims, 0, "{heard:?}");
    assert_eq!(counted.rejected, 2);
    assert!(
        matches!(&heard[..], [Heard::Rejected { chat, count: 2, .. }] if chat == SEVEN),
        "said once for the folder: {heard:?}"
    );
    assert_eq!(files_in(&project.sevens), 0);
}

#[test]
fn a_line_naming_another_chat_is_rejected_even_under_its_own_key() {
    let project = project();
    append(&project.sevens, &project.seven, &read(8, &["TOKEN"])).unwrap();
    let (heard, counted) = drained(&project);
    assert_eq!(counted.claims, 0, "{heard:?}");
    assert_eq!(counted.rejected, 1);
}

#[test]
fn a_chat_keeps_at_most_its_bound_of_lines_and_one_past_it_is_refused() {
    let project = project();
    for _ in 0..A_CHAT_KEEPS_AT_MOST {
        append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
    }
    let past = append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap_err();
    assert_eq!(past.kind(), io::ErrorKind::StorageFull);
    assert_eq!(files_in(&project.sevens), A_CHAT_KEEPS_AT_MOST);
    assert_eq!(drained(&project).1.claims, A_CHAT_KEEPS_AT_MOST);
}

#[test]
fn a_planted_last_number_refuses_the_chats_own_next_line_and_nothing_else() {
    let project = project();
    std::fs::write(project.sevens.join(name_of(u64::MAX)), b"{}").unwrap();
    assert!(append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).is_err());
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    let (heard, _) = drained(&project);
    assert!(
        heard.contains(&Heard::Claim(read(8, &["TOKEN"]), StartedAs::As(None))),
        "{heard:?}"
    );
}

#[test]
fn a_folder_of_ten_thousand_files_costs_one_bounded_look_and_one_said_line() {
    const JUNK: usize = 10_000;
    let project = project();
    for n in 0..JUNK {
        std::fs::write(project.sevens.join(format!("x{n}")), b"").unwrap();
    }
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();

    let (heard, counted) = drained(&project);
    assert!(counted.rejected <= LOOKED_AT_IN_A_FOLDER, "{counted:?}");
    assert_eq!(
        files_in(&project.sevens),
        JUNK - counted.rejected,
        "what it looked at is gone, and the rest waits for the next read"
    );
    let said = heard
        .iter()
        .filter(|item| matches!(item, Heard::Rejected { .. }))
        .count();
    assert_eq!(said, 1, "{heard:?}");
    assert!(
        heard.contains(&Heard::Claim(read(8, &["TOKEN"]), StartedAs::As(None))),
        "no other chat's line waits on it: {heard:?}"
    );
}

#[test]
fn a_folder_a_pipe_and_a_link_put_where_a_line_goes_are_removed_and_never_waited_on() {
    let project = project();
    let outside = project.root.join("kept");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("a.txt"), "mine").unwrap();
    let own = &project.sevens;
    std::fs::create_dir_all(own.join("d/deeper")).unwrap();
    std::fs::write(own.join("d/deeper/x"), b"x").unwrap();
    std::os::unix::fs::symlink(&outside, own.join("d/away")).unwrap();
    std::fs::create_dir(own.join(name_of(1))).unwrap();
    for name in ["f".to_owned(), name_of(2)] {
        let mut mkfifo = std::process::Command::new("mkfifo");
        let made = crate::forklock::status(mkfifo.arg(own.join(name))).unwrap();
        assert!(made.success());
    }
    std::os::unix::fs::symlink(outside.join("a.txt"), own.join(name_of(3))).unwrap();
    append(own, &project.seven, &read(7, &["TOKEN"])).unwrap();

    let (folder, keys) = (project.project.clone(), project.keys.clone());
    let heard = in_time(move || {
        let mut heard = Vec::new();
        drain(&folder, &keys, &mut |item| heard.push(item)).unwrap();
        heard
    });
    let [Heard::Claim(claim, _), Heard::Rejected { count, .. }] = &heard[..] else {
        panic!("{heard:?}");
    };
    assert_eq!((claim, *count), (&read(7, &["TOKEN"]), 5));
    assert_eq!(files_in(own), 0);
    assert_eq!(
        std::fs::read_to_string(outside.join("a.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_file_longer_than_a_line_is_refused_unread() {
    let project = project();
    let long = usize::try_from(A_LINE_IS_AT_MOST).unwrap() + 1;
    std::fs::write(project.sevens.join(name_of(1)), vec![b' '; long]).unwrap();
    let (heard, counted) = drained(&project);
    assert_eq!(counted.rejected, 1, "{heard:?}");
    assert!(
        matches!(&heard[0], Heard::Rejected { why, .. } if why.contains("longer")),
        "{heard:?}"
    );
}

#[test]
fn a_line_names_only_key_names_and_at_most_a_lines_limit_of_them() {
    let project = project();
    for keys in [
        vec!["ghp/live+s3cret==".to_owned()],
        vec!["has space".to_owned()],
        (0..=A_READ_HERE_NAMES_AT_MOST)
            .map(|n| format!("KEY_{n}"))
            .collect(),
    ] {
        let line = VaultReadHereAsk {
            chat: 7,
            vault: "team".into(),
            keys,
        };
        assert_eq!(
            append(&project.sevens, &project.seven, &line)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
    }
    assert_eq!(files_in(&project.sevens), 0);
    // And only in a folder named as a chat's own.
    assert!(append(&project.project, &project.seven, &read(7, &["TOKEN"])).is_err());
}

#[test]
fn a_link_in_place_of_the_spool_is_never_followed_and_what_it_names_survives() {
    let project = project();
    let kept = project.root.join("kept");
    let its_project = kept.join(project.project.file_name().unwrap());
    std::fs::create_dir_all(its_project.join("old")).unwrap();
    std::fs::write(its_project.join("old/a.txt"), "mine").unwrap();
    std::fs::write(its_project.join("b.txt"), "mine").unwrap();
    std::fs::rename(&project.spool, project.data.join("aside")).unwrap();
    std::os::unix::fs::symlink(&kept, &project.spool).unwrap();

    let mut heard = Vec::new();
    let mut hear = |item| heard.push(item);
    assert!(drain(&project.project, &project.keys, &mut hear).is_err());
    assert!(ended(&project.project, &project.keys, SEVEN, &mut hear).is_err());
    assert!(ready(&project.spool, &project.root, SEVEN, &salt("7a")).is_err());
    assert!(heard.is_empty(), "{heard:?}");
    for file in ["old/a.txt", "b.txt"] {
        let text = std::fs::read_to_string(its_project.join(file)).unwrap();
        assert_eq!(text, "mine", "{file}");
    }
}

#[test]
fn a_link_in_place_of_a_chats_folder_is_never_followed_and_no_other_chat_waits_on_it() {
    let project = project();
    let kept = project.root.join("kept");
    std::fs::create_dir(&kept).unwrap();
    std::fs::write(kept.join("a.txt"), "mine").unwrap();
    std::fs::remove_dir(&project.sevens).unwrap();
    std::os::unix::fs::symlink(&kept, &project.sevens).unwrap();
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();

    let (heard, _) = drained(&project);
    assert!(
        heard.contains(&Heard::Claim(read(8, &["TOKEN"]), StartedAs::As(None))),
        "{heard:?}"
    );
    assert!(ready(&project.spool, &project.root, SEVEN, &salt("7a")).is_ok());
    assert_eq!(std::fs::read_to_string(kept.join("a.txt")).unwrap(), "mine");
}

#[test]
fn a_folder_that_does_not_open_holds_up_no_other_chats_lines() {
    use std::os::unix::fs::PermissionsExt;
    let project = project();
    append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    let shut = |mode| {
        std::fs::set_permissions(&project.sevens, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    // Shut to its owner, and open to others, which refuses it for a root user too.
    shut(0o007);
    let (heard, _) = drained(&project);
    shut(0o700);
    assert!(
        heard.contains(&Heard::Claim(read(8, &["TOKEN"]), StartedAs::As(None))),
        "{heard:?}"
    );
    // Nothing of it was lost: it is read once it opens.
    assert_eq!(
        drained(&project).0,
        [Heard::Claim(read(7, &["TOKEN"]), StartedAs::As(None))]
    );
}

/// #10234: another chat's folder is left shut, so one that does not open is not even said.
#[test]
fn a_line_heard_from_one_chat_opens_no_other_chats_folder() {
    use std::os::unix::fs::PermissionsExt;
    let project = project();
    let again = ready(&project.spool, &project.root, SEVEN, &salt("9c")).unwrap();
    keep_started_as(&project.keys, &again, None).unwrap();
    append(&project.sevens, &project.seven, &read(7, &["OLD"])).unwrap();
    append(&again, &project.seven, &read(7, &["NEW"])).unwrap();
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    let mode = |mode| {
        std::fs::set_permissions(&project.eights, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    // Shut to its owner, and open to others, which refuses it for a root user too: a read that
    // tried it would say so.
    mode(0o007);
    let mut heard = Vec::new();
    let counted = heard_from(&project.project, &project.keys, SEVEN, &mut |item| {
        heard.push(item);
    });
    mode(0o700);

    assert_eq!(
        counted.unwrap(),
        Drained {
            claims: 2,
            rejected: 0
        },
        "{heard:?}"
    );
    for key in ["OLD", "NEW"] {
        let claim = Heard::Claim(read(7, &[key]), StartedAs::As(None));
        assert!(heard.contains(&claim), "each start's line: {heard:?}");
    }
    // The other chat's line waits for the read of every folder.
    assert_eq!(
        drained(&project).0,
        [Heard::Claim(read(8, &["TOKEN"]), StartedAs::As(None))]
    );
}

#[test]
fn reads_at_the_same_time_hand_each_line_on_once() {
    const LINES: usize = 20;
    let project = project();
    for _ in 0..LINES {
        append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
        append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    }
    let claims: usize = std::thread::scope(|scope| {
        let reads: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| drained(&project).1.claims))
            .collect();
        reads.into_iter().map(|read| read.join().unwrap()).sum()
    });
    assert_eq!(claims, 2 * LINES);
}

#[test]
fn a_chats_folder_stays_however_old_it_is_until_the_chat_ends_and_then_goes() {
    let project = project();
    let again = ready(&project.spool, &project.root, SEVEN, &salt("9c")).unwrap();
    // Untouched for a day, as a chat that read no vault leaves it, and no key of its own kept.
    spool::forget_all_but(&project.keys, &[]).unwrap();
    let a_day_ago = std::time::SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    std::fs::File::open(&project.sevens)
        .unwrap()
        .set_modified(a_day_ago)
        .unwrap();
    drained(&project);
    assert!(project.sevens.is_dir());

    std::fs::create_dir_all(project.sevens.join("d/e")).unwrap();
    std::fs::write(project.sevens.join("d/e/x"), b"x").unwrap();
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists() && !again.exists());
    assert!(project.eights.is_dir(), "another chat's stays");
}

#[test]
fn an_ending_chats_last_line_is_read_before_its_folder_goes() {
    let project = project();
    append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
    let mut heard = Vec::new();
    ended(&project.project, &project.keys, SEVEN, &mut |item| {
        heard.push(item);
    })
    .unwrap();
    assert_eq!(
        heard,
        [Heard::Claim(read(7, &["TOKEN"]), StartedAs::As(None))]
    );
    assert!(!project.sevens.exists());
}

/// A line carries the persona the app kept for the start it was written by, each start of one chat
/// apart. A start with no record, or one that does not read, is not known, never one with none.
#[test]
fn a_kept_line_comes_with_the_persona_the_app_recorded_for_its_start_and_never_the_chats_word() {
    let project = project();
    let again = ready(&project.spool, &project.root, SEVEN, &salt("9c")).unwrap();
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    keep_started_as(&project.keys, &again, Some("writer")).unwrap();
    keep_started_as(&project.keys, &project.eights, None).unwrap();
    append(&project.sevens, &project.seven, &read(7, &["OLD"])).unwrap();
    append(&again, &project.seven, &read(7, &["NEW"])).unwrap();
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    // What the chat puts in its own folder says nothing of who it is.
    std::fs::write(again.join("persona"), b"devops").unwrap();

    let (heard, _) = drained(&project);
    for (read, persona) in [
        (read(7, &["OLD"]), Some("devops")),
        (read(7, &["NEW"]), Some("writer")),
        (read(8, &["TOKEN"]), None),
    ] {
        let one = Heard::Claim(read, StartedAs::As(persona.map(str::to_owned)));
        assert!(heard.contains(&one), "{one:?} is not in {heard:?}");
    }

    let kept = project.keys.join(STARTED_AS);
    assert_eq!(mode_of(&kept), 0o700);
    let name = project.sevens.file_name().unwrap().to_str().unwrap();
    std::fs::write(kept.join(format!("{name}.json")), b"{\"v\":1").unwrap();
    assert_eq!(started_as(&project.keys, name), StartedAs::Unknown);
}

#[test]
fn the_record_of_a_chats_persona_goes_as_the_chat_ends_and_is_kept_nowhere_a_chat_may_write() {
    let project = project();
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    keep_started_as(&project.keys, &project.eights, Some("devops")).unwrap();
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert_eq!(files_in(&project.keys.join(STARTED_AS)), 1);
    let eight = project.eights.file_name().unwrap().to_str().unwrap();
    assert_ne!(started_as(&project.keys, eight), StartedAs::Unknown);

    let elsewhere = project.data.join("spool");
    assert!(keep_started_as(&elsewhere, &project.eights, Some("devops")).is_err());
    assert!(!elsewhere.exists());
}

/// The folder says which start wrote a line, and so which persona it is authorised as: a line another
/// chat signed with its own keys, put there, is that start's in no way, and is dropped and counted.
#[test]
fn a_line_another_chat_signed_as_itself_is_dropped_from_this_chats_folder_and_takes_no_persona() {
    let project = project();
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    keep_started_as(&project.keys, &project.eights, Some("writer")).unwrap();
    // purlis itself keeps no line in a folder that is not its start's.
    let own = salt("8b");
    let asked = read(8, &["TOKEN"]);
    assert!(super::append(&project.sevens, &project.eight, &own, &asked).is_err());
    let line = signed(&project.eight, &StartKey::of(&own), 1, &asked).unwrap();
    std::fs::write(project.sevens.join(name_of(1)), &line).unwrap();

    let (heard, counted) = drained(&project);
    assert_eq!((counted.claims, counted.rejected), (0, 1), "{heard:?}");
    assert!(
        matches!(&heard[..], [Heard::Rejected { chat, count: 1, .. }] if chat == SEVEN),
        "{heard:?}"
    );
    assert_eq!(files_in(&project.sevens), 0);

    // The same line in the folder of the start that signed it counts, as that start's persona.
    std::fs::write(project.eights.join(name_of(1)), &line).unwrap();
    let writer = StartedAs::As(Some("writer".to_owned()));
    assert_eq!(drained(&project).0, [Heard::Claim(asked, writer)]);
}

/// The persona is kept for a key, and the key names the folder: a record of one start under the name
/// of another's folder is no record, and a line there counts for nothing.
#[test]
fn a_line_whose_start_the_app_kept_no_record_of_is_dropped_and_counted() {
    let project = project();
    let kept = project.keys.join(STARTED_AS);
    let record = |folder: &Path| {
        let name = folder.file_name().unwrap().to_str().unwrap();
        kept.join(format!("{name}.json"))
    };
    let another_starts = std::fs::read(record(&project.eights)).unwrap();
    for left in [Some(another_starts), None] {
        match left {
            Some(bytes) => std::fs::write(record(&project.sevens), bytes).unwrap(),
            None => std::fs::remove_file(record(&project.sevens)).unwrap(),
        }
        append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
        let (heard, counted) = drained(&project);
        assert_eq!((counted.claims, counted.rejected), (0, 1), "{heard:?}");
        assert_eq!(files_in(&project.sevens), 0);
    }
    // And no record is kept under a key that does not name the folder.
    let other = salt("8b");
    assert!(super::keep_started_as(&project.keys, &project.sevens, &other, None, None).is_err());
}

#[test]
fn folders_that_are_no_chats_are_emptied_over_a_few_reads_and_hold_up_no_chats_line() {
    const JUNK: usize = 5_000;
    let project = project();
    for n in 0..JUNK {
        let junk = project.project.join(format!("\u{e9}{n}"));
        std::fs::create_dir(&junk).unwrap();
        std::fs::write(junk.join("x"), b"").unwrap();
    }
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();

    let (heard, _) = drained(&project);
    assert!(
        heard
            .iter()
            .any(|item| matches!(item, Heard::Claim(claim, _) if *claim == read(7, &["TOKEN"]))),
        "the first read has the chat's line"
    );
    let said = heard
        .iter()
        .filter(|item| matches!(item, Heard::NoChats { .. }))
        .count();
    assert_eq!(said, 1, "said once for the read");
    for _ in 0..4 {
        drained(&project);
    }
    assert_eq!(
        files_in(&project.project),
        2,
        "the two chats' folders alone"
    );
}

/// #10395: the number a start is dealt goes in its record beside its persona and key, which stay, and
/// clean-up is told it with the chat's id. No record is made for a folder that has none.
#[test]
fn a_starts_number_is_kept_in_its_record_and_told_as_its_folder_is_looked_at() {
    let project = project();
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    numbered(&project.keys, &project.sevens, 7).unwrap();
    append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
    assert_eq!(
        drained(&project).0,
        [Heard::Claim(
            read(7, &["TOKEN"]),
            StartedAs::As(Some("devops".into()))
        )]
    );

    let told = std::cell::RefCell::new(Vec::new());
    left_behind(&project.project, &project.keys, &|chat, number| {
        told.borrow_mut().push((chat.to_owned(), number));
        true
    })
    .unwrap();
    let mut told = told.into_inner();
    told.sort();
    assert_eq!(
        told,
        [(SEVEN.to_owned(), Some(7)), (EIGHT.to_owned(), None)]
    );

    let unkept = ready(&project.spool, &project.root, SEVEN, &salt("9c")).unwrap();
    assert!(numbered(&project.keys, &unkept, 7).is_err());
    let name = unkept.file_name().unwrap().to_str().unwrap();
    assert_eq!(started_as(&project.keys, name), StartedAs::Unknown);
}

/// #10395: a name that can't be removed, one its owner flagged, is counted apart, so the log can say it
/// is the person's to remove. macOS alone: elsewhere only root holds a file so.
#[cfg(target_os = "macos")]
#[test]
fn a_name_that_cannot_be_removed_is_counted_as_left() {
    use nix::sys::stat::FileFlag;
    let project = project();
    let (held, plain) = (project.project.join("held"), project.project.join("plain"));
    for name in [&held, &plain] {
        std::fs::write(name, b"").unwrap();
    }
    nix::unistd::chflags(&held, FileFlag::UF_IMMUTABLE).unwrap();
    let (heard, _) = drained(&project);
    nix::unistd::chflags(&held, FileFlag::empty()).unwrap();
    assert_eq!(heard, [Heard::NoChats { count: 2, left: 1 }]);
    assert!(held.exists() && !plain.exists());
}

/// #10395: names that are no chat's take no chat's place, however many there are and wherever the disk
/// lists them: a chat's line is read, and its folder found and taken, among more than one read lists.
#[test]
fn a_chats_folder_is_found_among_more_names_than_one_read_lists() {
    let project = project();
    for n in 0..8 * NAMES_LOOKED_AT {
        std::fs::write(project.project.join(format!("x{n}")), b"").unwrap();
    }
    append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
    append(&project.eights, &project.eight, &read(8, &["TOKEN"])).unwrap();
    let (heard, _) = drained(&project);
    for chat in [7, 8] {
        let claim = Heard::Claim(read(chat, &["TOKEN"]), StartedAs::As(None));
        assert!(
            heard.contains(&claim),
            "chat {chat}'s line waits: {heard:?}"
        );
    }
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists());
    assert!(project.eights.is_dir(), "another chat's stays");
}

#[test]
fn the_apps_own_folders_opened_to_others_are_shut_again_and_every_read_and_start_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let project = project();
    keep_started_as(&project.keys, &project.sevens, Some("devops")).unwrap();
    for folder in [&project.spool, &project.project] {
        append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let read = drain(&project.project, &project.keys, &mut |_| {});
        assert_eq!(read.map(|read| read.claims).ok(), Some(1), "{folder:?}");
        assert_eq!(mode_of(folder), 0o700);

        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        ready(&project.spool, &project.root, EIGHT, &salt("9c")).expect("a later start's folder");
        assert_eq!(mode_of(folder), 0o700);
    }
}

/// Puts the access list entry `list` on `folder`, as a chat's own `chmod` does.
#[cfg(target_os = "macos")]
fn listed(folder: &Path, list: &str) {
    let mut chmod = std::process::Command::new("/bin/chmod");
    let status = chmod.args(["+a", list]).arg(folder).status().unwrap();
    assert!(status.success(), "{list}");
}

/// #10395: a Claude Code chat at the sandbox's floor can shut the spool and the project's folder by
/// their mode, their flags and an access list, each alone and all at once. The app opens them again as
/// it next reads and as it next makes a chat's folder: the line kept there is read, and the new folder
/// opens. macOS alone has such flags and lists, and Claude Code's own sandbox.
#[cfg(target_os = "macos")]
#[test]
fn the_apps_own_folders_a_chat_locked_are_opened_again_by_the_next_read_and_the_next_start() {
    use nix::sys::stat::FileFlag;
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::fs::PermissionsExt;
    let no_look = "everyone deny list,search,add_file,add_subdirectory,delete_child,readattr,\
                   writeattr,readsecurity,writesecurity";
    let what_is_made = "everyone deny list,search,add_file,readattr,file_inherit,\
                        directory_inherit,only_inherit";
    let no_line_made = "everyone deny add_file,directory_inherit,only_inherit";
    let (none, held, appended) = (
        FileFlag::empty(),
        FileFlag::UF_IMMUTABLE,
        FileFlag::UF_APPEND,
    );
    let locks = [
        ("", 0o000, none),
        ("", 0o700, held),
        ("", 0o700, appended),
        ("everyone deny list", 0o700, none),
        (no_look, 0o700, none),
        (what_is_made, 0o700, none),
        (no_line_made, 0o700, none),
        (no_look, 0o000, held),
    ];
    // The list first, since a folder held by a flag takes none; and then by calls, since the system's
    // own programs look at the folder first, which a list may deny them.
    let lock = |folder: &Path, (list, mode, flags): (&str, u32, FileFlag)| {
        if !list.is_empty() {
            listed(folder, list);
        }
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
        nix::unistd::chflags(folder, flags).unwrap();
    };
    let project = project();
    let mut start = 0_u8;
    for folder in [&project.project, &project.spool] {
        for with in locks {
            let what = format!("{} locked with {with:?}", folder.display());
            append(&project.sevens, &project.seven, &read(7, &["TOKEN"])).unwrap();
            lock(folder, with);
            let read = drain(&project.project, &project.keys, &mut |_| {});
            assert_eq!(read.map(|read| read.claims).ok(), Some(1), "{what}");

            start += 1;
            lock(folder, with);
            let made = ready(
                &project.spool,
                &project.root,
                EIGHT,
                &salt(&format!("{start:02x}")),
            )
            .unwrap_or_else(|why| panic!("{what}: no later start's folder: {why}"));
            std::fs::write(made.join("x"), b"").unwrap_or_else(|why| panic!("{what}: {why}"));
            assert_eq!(files_in(&made), 1, "{what}");
            assert_eq!(mode_of(folder), 0o700, "{what}");
            let flags = std::fs::metadata(folder).unwrap().st_flags();
            assert_eq!(flags & (held | appended).bits(), 0, "{what}: still held");
        }
    }
}

/// #10395: an access list that denies only removing what the project's folder holds shuts no read, so
/// nothing shows it until a removal fails: it is taken off then, and both what is no chat's and an
/// ended chat's folder go.
#[cfg(target_os = "macos")]
#[test]
fn a_list_that_denies_only_removals_keeps_no_ended_chats_folder() {
    let project = project();
    std::fs::write(project.project.join("planted"), b"").unwrap();
    listed(&project.project, "everyone deny delete_child");
    let (heard, _) = drained(&project);
    assert_eq!(heard, [Heard::NoChats { count: 1, left: 0 }]);
    assert!(!project.project.join("planted").exists());

    listed(&project.project, "everyone deny delete_child");
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists());
}

/// #10395: a folder locked again now and then, as one is put back, keeps no start from having its own:
/// nothing slow is done between the two, and it is tried again.
#[test]
fn a_folder_locked_again_and_again_still_has_each_later_starts_folder_made() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let project = project();
    let (over, locked) = (AtomicBool::new(false), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !over.load(Ordering::SeqCst) {
                let shut = std::fs::Permissions::from_mode(0o500);
                std::fs::set_permissions(&project.project, shut).unwrap();
                locked.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let made: Vec<_> = (1..=20)
            .map(|start| {
                let before = locked.load(Ordering::SeqCst);
                while locked.load(Ordering::SeqCst) == before {
                    std::thread::yield_now();
                }
                let key = salt(&format!("{start:02x}"));
                ready(&project.spool, &project.root, EIGHT, &key)
            })
            .collect();
        over.store(true, Ordering::SeqCst);
        for one in made {
            let one = one.expect("a later start's folder");
            assert_eq!(one.parent(), Some(project.project.as_path()));
        }
    });
    let open = std::fs::Permissions::from_mode(0o700);
    std::fs::set_permissions(&project.project, open).unwrap();
    assert_eq!(files_in(&project.project), 22);
}

/// #10395: what one folder left behind holds takes no other's turn to go, and the record of a start
/// whose folder is gone goes once it is old.
#[test]
fn one_full_folder_left_behind_keeps_no_other_and_a_record_without_a_folder_goes() {
    let project = project();
    for n in 0..2 * TAKEN_OUT_OF_ONE_LEFT_BEHIND {
        std::fs::write(project.sevens.join(format!("x{n}")), b"").unwrap();
    }
    let record = |folder: &Path| {
        let name = folder.file_name().unwrap().to_str().unwrap();
        started_as_file(&project.keys, name)
    };
    let days_ago = std::time::SystemTime::now() - 3 * LEFT_BEHIND_AFTER;
    let aged = |path: &Path| {
        let file = std::fs::File::open(path).unwrap();
        file.set_modified(days_ago).unwrap();
    };
    let lost = ready(&project.spool, &project.root, SEVEN, &salt("9c")).unwrap();
    keep_started_as(&project.keys, &lost, None).unwrap();
    std::fs::remove_dir(&lost).unwrap();
    left_behind(&project.project, &project.keys, &|_, _| false).unwrap();
    assert!(record(&lost).is_file(), "made lately");

    for path in [&project.sevens, &project.eights, &record(&lost)] {
        aged(path);
    }
    left_behind(&project.project, &project.keys, &|_, _| false).unwrap();
    assert!(project.sevens.is_dir(), "more than one folder's part");
    assert!(!project.eights.exists(), "it waited on the other");
    assert!(!record(&lost).exists());
}

/// Linux alone: macOS refuses such a name.
#[cfg(target_os = "linux")]
#[test]
fn names_that_are_no_text_are_counted_and_taken_out_like_any_other_that_is_no_line() {
    use std::os::unix::ffi::OsStrExt;
    let project = project();
    for n in 0..100_u8 {
        let name = [0xff, b'a' + n % 26, b'a' + n / 26];
        std::fs::write(project.sevens.join(std::ffi::OsStr::from_bytes(&name)), b"").unwrap();
    }
    let (_, counted) = drained(&project);
    assert_eq!(counted.rejected, LOOKED_AT_IN_A_FOLDER);
    drained(&project);
    assert_eq!(files_in(&project.sevens), 0);

    std::fs::write(
        project.sevens.join(std::ffi::OsStr::from_bytes(&[0xff])),
        b"",
    )
    .unwrap();
    std::fs::create_dir(project.project.join(std::ffi::OsStr::from_bytes(&[0xfe]))).unwrap();
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists());
    assert_eq!(files_in(&project.project), 1, "the other chat's alone");
}

#[test]
fn a_tree_of_folders_however_deep_goes_with_its_chats_folder() {
    let project = project();
    let deep: PathBuf = (0..100).map(|_| "d").collect();
    std::fs::create_dir_all(project.sevens.join(&deep)).unwrap();
    std::fs::write(project.sevens.join(&deep).join("x"), b"x").unwrap();
    ended(&project.project, &project.keys, SEVEN, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists());
}

#[test]
fn a_folder_its_owner_may_list_and_not_empty_goes_like_any_other() {
    use std::os::unix::fs::PermissionsExt;
    let project = project();
    for junk in [project.sevens.join("d"), project.project.join("no-chat")] {
        std::fs::create_dir(&junk).unwrap();
        std::fs::write(junk.join("x"), b"x").unwrap();
        std::fs::set_permissions(&junk, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert!(junk.join("x").is_file());
        drained(&project);
        assert!(!junk.exists(), "{junk:?}");
    }
}
