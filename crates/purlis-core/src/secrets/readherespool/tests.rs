// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The read-here spool** (#9961): a sandboxed chat's read-here line kept while no app listens,
//! read once by the app as that chat's claim, names only, bounded, and its own chat's alone.

use super::*;

/// A project whose hook socket is its own, `.purlis/app/hooks.sock`, with keys issued to chats
/// 7 and 8 and each chat's folder made, as the host makes it before the chat starts.
struct Project {
    _dir: tempfile::TempDir,
    socket: PathBuf,
    seven: ChatToken,
    eight: ChatToken,
}

fn project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join(".purlis/app");
    std::fs::create_dir_all(&app).unwrap();
    let socket = app.join("hooks.sock");
    let seven = ChatToken::from("7777777777777777777777777777777777777777777777777777777777777777");
    let eight = ChatToken::from("8888888888888888888888888888888888888888888888888888888888888888");
    let spool_dir = spool::dir_for(&socket);
    spool::remember(&spool_dir, 7, &seven).unwrap();
    spool::remember(&spool_dir, 8, &eight).unwrap();
    for token in [&seven, &eight] {
        ready(&folder_for(&socket, token).unwrap()).unwrap();
    }
    Project {
        _dir: dir,
        socket,
        seven,
        eight,
    }
}

fn read(chat: u32, keys: &[&str]) -> VaultReadHereAsk {
    VaultReadHereAsk {
        chat,
        vault: "team".into(),
        keys: keys.iter().map(|key| (*key).to_owned()).collect(),
    }
}

fn drained(socket: &Path) -> (Vec<Heard>, Drained) {
    let mut heard = Vec::new();
    let drained = drain(socket, &mut |item| heard.push(item)).unwrap();
    (heard, drained)
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[test]
fn a_line_kept_while_no_app_listens_is_read_once_as_the_chats_claim() {
    let project = project();
    let folder = folder_for(&project.socket, &project.seven).unwrap();
    assert_eq!(
        append(&folder, &project.seven, &read(7, &["TOKEN", "KUBECONFIG"])).unwrap(),
        1
    );

    let (heard, counted) = drained(&project.socket);
    assert_eq!(heard, [Heard::Claim(read(7, &["TOKEN", "KUBECONFIG"]))]);
    assert_eq!(counted.claims, 1);
    assert_eq!(files_in(&folder), 0, "a line is read once, then removed");
    assert!(drained(&project.socket).0.is_empty());
}

#[test]
fn the_spool_lives_beside_the_projects_app_folder_and_nowhere_else() {
    let project = project();
    let dir = dir_for(&project.socket).unwrap();
    assert!(dir.ends_with(".purlis/read-here"), "{}", dir.display());
    assert_eq!(
        folder_for(&project.socket, &project.seven)
            .unwrap()
            .parent(),
        Some(dir.as_path())
    );
    // A socket that is not a project's own (the fallback in the temp folder) keeps nothing.
    let elsewhere = Path::new("/tmp/purlis-sockets/abc/hooks.sock");
    assert_eq!(dir_for(elsewhere), None);
    assert_eq!(folder_for(elsewhere, &project.seven), None);
}

#[test]
fn another_chats_token_names_another_folder_and_neither_is_a_keys_id() {
    let project = project();
    let seven = folder_for(&project.socket, &project.seven).unwrap();
    let eight = folder_for(&project.socket, &project.eight).unwrap();
    assert_ne!(seven, eight);
    let name = seven.file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(name.len(), 32);
    assert_ne!(name, spool::key_id_of(&project.seven));
    assert!(!name.starts_with(&spool::key_id_of(&project.seven)));
}

#[test]
fn a_line_another_chats_token_signed_is_rejected_in_this_chats_folder_and_never_read() {
    let project = project();
    let sevens = folder_for(&project.socket, &project.seven).unwrap();
    // Chat 8 writes into chat 7's folder, as chat 7 and as itself: neither checks.
    append(&sevens, &project.eight, &read(7, &["TOKEN"])).unwrap();
    append(&sevens, &project.eight, &read(8, &["TOKEN"])).unwrap();

    let (heard, counted) = drained(&project.socket);
    assert_eq!(counted.claims, 0, "{heard:?}");
    assert_eq!(counted.rejected, 2);
    assert!(
        heard
            .iter()
            .all(|item| matches!(item, Heard::Rejected { chat: 7, .. })),
        "{heard:?}"
    );
    assert_eq!(files_in(&sevens), 0);
}

#[test]
fn a_line_naming_another_chat_is_rejected_even_under_its_own_key() {
    let project = project();
    let sevens = folder_for(&project.socket, &project.seven).unwrap();
    append(&sevens, &project.seven, &read(8, &["TOKEN"])).unwrap();
    let (heard, counted) = drained(&project.socket);
    assert_eq!(counted.claims, 0, "{heard:?}");
    assert_eq!(counted.rejected, 1);
}

#[test]
fn a_chat_keeps_at_most_its_bound_of_lines_and_one_past_it_is_refused() {
    let project = project();
    let folder = folder_for(&project.socket, &project.seven).unwrap();
    for _ in 0..A_CHAT_KEEPS_AT_MOST {
        append(&folder, &project.seven, &read(7, &["TOKEN"])).unwrap();
    }
    let past = append(&folder, &project.seven, &read(7, &["TOKEN"])).unwrap_err();
    assert_eq!(past.kind(), io::ErrorKind::StorageFull);
    assert_eq!(files_in(&folder), A_CHAT_KEEPS_AT_MOST);
    let (_, counted) = drained(&project.socket);
    assert_eq!(counted.claims, A_CHAT_KEEPS_AT_MOST);
}

#[test]
fn the_app_reads_no_more_than_the_bound_of_a_folder_that_holds_more() {
    let project = project();
    let folder = folder_for(&project.socket, &project.seven).unwrap();
    for _ in 0..A_CHAT_KEEPS_AT_MOST {
        append(&folder, &project.seven, &read(7, &["TOKEN"])).unwrap();
    }
    // More lines than the bound, put there by something other than `append`.
    for seq in 1000..1005u64 {
        std::fs::copy(folder.join(name_of(1)), folder.join(name_of(seq))).unwrap();
    }
    let (heard, counted) = drained(&project.socket);
    assert_eq!(counted.claims, A_CHAT_KEEPS_AT_MOST, "{heard:?}");
    assert_eq!(counted.rejected, 5);
    assert_eq!(files_in(&folder), 0);
}

#[test]
fn a_file_longer_than_a_line_is_refused_unread() {
    let project = project();
    let folder = folder_for(&project.socket, &project.seven).unwrap();
    let long = usize::try_from(A_LINE_IS_AT_MOST).unwrap() + 1;
    std::fs::write(folder.join(name_of(1)), vec![b' '; long]).unwrap();
    let (heard, counted) = drained(&project.socket);
    assert_eq!(counted.rejected, 1, "{heard:?}");
    assert!(
        matches!(&heard[0], Heard::Rejected { why, .. } if why.contains("longer")),
        "{heard:?}"
    );
}

#[test]
fn a_line_names_only_key_names_and_at_most_a_lines_limit_of_them() {
    let project = project();
    let folder = folder_for(&project.socket, &project.seven).unwrap();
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
            append(&folder, &project.seven, &line).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
    assert_eq!(files_in(&folder), 0);
}

#[test]
fn a_folder_no_key_names_is_left_while_young_and_never_read() {
    let project = project();
    let stray = dir_for(&project.socket).unwrap().join("not-a-chats-folder");
    std::fs::create_dir(&stray).unwrap();
    std::fs::write(stray.join(name_of(1)), b"{}").unwrap();
    let (heard, counted) = drained(&project.socket);
    assert!(heard.is_empty(), "{heard:?}");
    assert_eq!(counted, Drained::default());
    assert!(stray.exists(), "kept for an hour, unread");
}
