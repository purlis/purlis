// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The highest number a project's home has dealt** (#10618): what stops a home that starts again
//! from dealing a chat a number an earlier one had.
//!
//! **A file of its own**, `<state>/app/chat-records/dealt.json`: the record of open chats
//! ([`crate::reopen`]) is written whole by the window, and with two writers either would undo the
//! other's number. The home alone writes this one, before the program a number is for starts, and
//! whoever opens the project reads both ([`dealt_in`]), so a window deals none of the home's again
//! and the home none of a window's. In the folder every sandboxed chat is denied.
//!
//! **A home that cannot read them all deals none** ([`dealt_at_home`]).

use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::chatrecords;

/// The file, beside the closed chats' records.
pub const FILE_NAME: &str = "dealt.json";

const VERSION: u32 = 1;

/// The most of the file that is read: it holds two numbers.
const MOST_BYTES: u64 = 4096;

/// The highest number a home deals or keeps, far past any project's: a file that says more would
/// leave the home none to deal, so it is one that cannot be read.
const HIGHEST: u32 = 1_000_000_000;

#[derive(serde::Serialize, serde::Deserialize)]
struct OnDisk {
    version: u32,
    dealt: u32,
}

/// The file in the project at `root`.
pub fn path(root: &Path) -> PathBuf {
    chatrecords::path(root).with_file_name(FILE_NAME)
}

/// The highest number the project's home has dealt, 0 where none has dealt any, or why it cannot
/// be told.
fn read(root: &Path) -> std::io::Result<u32> {
    crate::fence::hold(crate::fence::Act::Read, root);
    let file = path(root);
    let open = match crate::contain::open_no_link(root, &file) {
        Ok(open) => open,
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(why) => return Err(why),
    };
    crate::reopen::refuse_unusable_over(&file, &open.metadata()?, MOST_BYTES)?;
    let mut text = String::new();
    open.take(MOST_BYTES).read_to_string(&mut text)?;
    match serde_json::from_str::<OnDisk>(&text) {
        Ok(kept) if kept.version == VERSION && kept.dealt > HIGHEST => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "it says chat {} was dealt, which no project has",
                kept.dealt
            ),
        )),
        Ok(kept) if kept.version == VERSION => Ok(kept.dealt),
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "it is not a file this build of purlis wrote",
        )),
    }
}

/// **Keeps `number` as dealt by the home of the project at `root`**, for the chat whose id is
/// `chat` where it has one yet: what is kept only rises. A number a closed chat had is refused to
/// every other chat, and so is one past [`HIGHEST`].
pub fn keep(root: &Path, number: u32, chat: Option<&str>) -> Result<(), String> {
    let refused = |why: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, why);
    let kept = || -> std::io::Result<()> {
        if number > HIGHEST {
            return Err(refused(format!("no project has a chat {number}")));
        }
        let _held = chatrecords::locked(root)?;
        let closed = chatrecords::every_strictly(root).ok_or_else(|| {
            refused(format!(
                "{} is not a file this build of purlis wrote",
                chatrecords::path(root).display()
            ))
        })?;
        if closed
            .iter()
            .any(|one| one.answers_to(number) && chat != Some(one.id.as_str()))
        {
            return Err(refused(format!(
                "another chat, closed now, was chat {number}"
            )));
        }
        if read(root)? >= number {
            return Ok(());
        }
        let text = serde_json::to_string(&OnDisk {
            version: VERSION,
            dealt: number,
        })
        .map_err(std::io::Error::other)?;
        crate::rewrite::replace(
            root,
            &path(root),
            (text + "\n").as_bytes(),
            crate::rewrite::Mode::Private,
        )
    };
    kept().map_err(|why| {
        format!(
            "the number of this chat could not be kept in {}: {why}",
            path(root).display()
        )
    })
}

/// The highest number the home of the project at `root` has dealt, as a window reads it: one that
/// cannot be read is said and passed over, as 0.
pub fn at_home(root: &Path) -> u32 {
    read(root).unwrap_or_else(|why| {
        tracing::warn!(
            "purlis: the numbers the home of {} dealt could not be read: {why}",
            root.display()
        );
        0
    })
}

/// **The highest number ever dealt in the project at `root`**, whose record of open chats says
/// `dealt`: never below one a closed chat's record still answers to
/// ([`chatrecords::highest_number`]) or one its home dealt, so what opens the project deals none of
/// them again. One that cannot be read is said and passed over, as a window always has.
pub fn dealt_in(root: &Path, dealt: u32) -> u32 {
    dealt
        .max(chatrecords::highest_number(root))
        .max(at_home(root))
}

/// **The highest number ever dealt in the project at `root`, for its home**, or why it cannot be
/// told: nobody is there to see a number dealt twice, so the home then deals none.
pub fn dealt_at_home(root: &Path) -> Result<u32, String> {
    let unread = |file: PathBuf, why: std::io::Error| {
        format!(
            "which chat numbers were used in this project could not be read ({}: {why}), so no \
             chat is started in it until that file is repaired or removed",
            file.display()
        )
    };
    let open = crate::reopen::read_strictly(root)
        .map_err(|why| unread(crate::reopen::path(root), why))?
        .map_or(0, |record| record.dealt);
    let closed = chatrecords::highest_number_or_refusal(root)
        .map_err(|why| unread(chatrecords::path(root), why))?;
    let at_home = read(root).map_err(|why| unread(path(root), why))?;
    Ok(open.max(closed).max(at_home))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join(crate::plane::MANIFEST), "").unwrap();
        (dir, root)
    }

    fn a_closed_chat(root: &Path, number: u32) {
        closed(
            root,
            &serde_json::json!({
                "number": number,
                "id": "01J9Z3N8Q4W5E6R7T8Y9V0A1B2",
                "title": "steward",
                "started": "2026-11-12T09:40:00Z",
                "ended": "2026-11-12T10:40:00Z",
                "started_by": {"by": "person"},
                "place": "project root",
            }),
        );
    }

    fn closed(root: &Path, chat: &serde_json::Value) {
        let file = chatrecords::path(root);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let whole = serde_json::json!({"v": 1, "chats": [chat]});
        std::fs::write(file, whole.to_string()).unwrap();
    }

    fn a_window_dealt(root: &Path, dealt: u32) {
        let record = crate::reopen::Record {
            dealt,
            ..crate::reopen::Record::default()
        };
        crate::reopen::write(root, &record).unwrap();
    }

    #[test]
    fn no_number_is_dealt_again_whoever_dealt_it() {
        let (_dir, root) = project();
        assert_eq!(dealt_at_home(&root), Ok(0), "a project with no chat yet");

        a_window_dealt(&root, 7);
        assert_eq!((dealt_at_home(&root), dealt_in(&root, 7)), (Ok(7), 7));
        keep(&root, 9, None).unwrap();
        keep(&root, 8, None).unwrap();
        assert_eq!((dealt_at_home(&root), dealt_in(&root, 7)), (Ok(9), 9));
        a_closed_chat(&root, 12);
        assert_eq!((dealt_at_home(&root), dealt_in(&root, 7)), (Ok(12), 12));
        a_window_dealt(&root, 20);
        assert_eq!((dealt_at_home(&root), dealt_in(&root, 20)), (Ok(20), 20));
    }

    #[test]
    fn a_home_that_cannot_read_which_numbers_were_used_says_so_and_deals_none() {
        for file in [crate::reopen::path, chatrecords::path, path] {
            let (_dir, root) = project();
            keep(&root, 3, None).unwrap();
            a_window_dealt(&root, 3);
            std::fs::write(file(&root), "not json").unwrap();
            let why = dealt_at_home(&root).unwrap_err();
            assert!(why.contains(&file(&root).display().to_string()), "{why}");
        }
    }

    #[test]
    fn a_closed_chats_number_counts_for_a_home_whatever_else_of_it_reads() {
        let (_dir, root) = project();
        closed(&root, &serde_json::json!({"number": 12, "earlier": [15]}));
        assert_eq!(dealt_at_home(&root), Ok(15));
        closed(&root, &serde_json::json!({"title": "steward"}));
        dealt_at_home(&root).unwrap_err();
    }

    #[test]
    fn a_closed_chats_number_is_kept_for_that_chat_alone() {
        const ITS_ID: &str = "01J9Z3N8Q4W5E6R7T8Y9V0A1B2";
        let (_dir, root) = project();
        a_closed_chat(&root, 12);
        for another in [None, Some("01J9CHAT000000000000000000")] {
            let why = keep(&root, 12, another).unwrap_err();
            assert!(why.contains("was chat 12"), "{why}");
        }
        keep(&root, 12, Some(ITS_ID)).unwrap();
        keep(&root, 11, None).unwrap();
    }

    #[test]
    fn a_number_no_project_has_is_not_kept_and_a_file_that_says_one_has_a_way_back() {
        let (_dir, root) = project();
        keep(&root, 3, None).unwrap();
        keep(&root, u32::MAX, None).unwrap_err();
        assert_eq!(dealt_at_home(&root), Ok(3));

        let whole = serde_json::json!({"version": 1, "dealt": u32::MAX});
        std::fs::write(path(&root), whole.to_string()).unwrap();
        let why = dealt_at_home(&root).unwrap_err();
        let file = path(&root).display().to_string();
        assert!(why.contains(&file) && why.contains("removed"), "{why}");
        assert_eq!(dealt_in(&root, 7), 7, "a window passes over it");

        std::fs::remove_file(path(&root)).unwrap();
        a_window_dealt(&root, 5);
        assert_eq!(dealt_at_home(&root), Ok(5));
        keep(&root, 6, None).unwrap();
    }

    #[test]
    fn a_number_that_cannot_be_kept_is_an_error_and_what_is_there_stays() {
        let (_dir, root) = project();
        keep(&root, 3, None).unwrap();
        std::fs::write(path(&root), "not json").unwrap();
        keep(&root, 4, None).unwrap_err();
        assert_eq!(std::fs::read_to_string(path(&root)).unwrap(), "not json");
    }
}
