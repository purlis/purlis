// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The one `held` reading (R-026): each of a live claim, a stand, an unnamed chat and not
//! knowing who is open holds a folder alone; none of them, nothing does. A chat's title is
//! data: cleaned and cut before it is said (D28.14).

use std::path::{Path, PathBuf};

use super::*;
use crate::piececlaim::{self, Act, Live};
use crate::pieces::{self, Who};

const HOLDER: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";

fn now() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_772_000_000).unwrap()
}

fn at() -> Located {
    Located {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "forms".to_owned(),
    }
}

/// A plane whose folder `forms` of `api` is there, unclaimed, and the folder's path.
fn a_plane() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(pieces::dir_for(&root, "alpha")).unwrap();
    let folder = crate::worktree::path_for(&root, "alpha", "api", "forms").unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    (dir, root, folder)
}

fn live(title: Option<&str>) -> Live {
    Live {
        id: HOLDER.to_owned(),
        chat: Some(7),
        back: true,
        title: title.map(str::to_owned),
    }
}

/// The folder claimed by the chat [`HOLDER`], as its first commit claims it.
fn claimed(root: &Path) {
    let who = Who {
        session: Some("7".to_owned()),
        persona: Some("builder".to_owned()),
        chat: Some(HOLDER.to_owned()),
        host: "box".into(),
        log: "box".into(),
    };
    piececlaim::take(root, &at(), &who, Some(&[live(None)]), Act::Commit, now()).unwrap();
}

#[test]
fn held_is_true_for_a_claim_a_stand_an_unnamed_chat_and_unknown_openness() {
    let (_dir, root, folder) = a_plane();
    let nobody = OpenChats::nobody();
    assert_eq!(held(&root, &at(), Some(&folder), &nobody, None), None);

    // Each alone.
    let standing = OpenChats {
        stand_at: vec![folder.join("src")],
        ..OpenChats::nobody()
    };
    let unnamed = OpenChats {
        unnamed: true,
        ..OpenChats::nobody()
    };
    let unknown = OpenChats {
        unknown: true,
        ..OpenChats::nobody()
    };
    assert!(
        matches!(
            held(&root, &at(), Some(&folder), &standing, None),
            Some(Holder::Chat { ref by, .. }) if by == "a chat"
        ),
        "a stand, which names no chat: a stand carries no chat's identity"
    );
    assert!(
        matches!(
            held(&root, &at(), Some(&folder), &unnamed, None),
            Some(Holder::NotKnown { .. })
        ),
        "an unnamed chat"
    );
    assert!(
        matches!(
            held(&root, &at(), Some(&folder), &unknown, None),
            Some(Holder::NotKnown { .. })
        ),
        "unknown openness"
    );

    claimed(&root);
    let holding = OpenChats {
        live: Some(vec![live(Some("Fix the login form"))]),
        ..OpenChats::nobody()
    };
    assert_eq!(
        held(&root, &at(), Some(&folder), &holding, None).map(|h| match h {
            Holder::Chat { by, .. } => by,
            Holder::NotKnown { why, .. } => format!("not known: {why}"),
        }),
        Some("Fix the login form".to_owned()),
        "a live claim, by its chat's title"
    );
    // The claim's chat has ended: nothing holds it.
    assert_eq!(held(&root, &at(), Some(&folder), &nobody, None), None);
}

#[test]
fn a_holding_chat_s_hostile_title_is_said_as_one_short_plain_line() {
    let (_dir, root, folder) = a_plane();
    claimed(&root);
    let hostile = format!(
        "Fix it\n\u{202e}gnp.exe\u{0007}\t<script>alert(1)</script> {}",
        "word ".repeat(40)
    );
    let holding = OpenChats {
        live: Some(vec![live(Some(&hostile))]),
        ..OpenChats::nobody()
    };

    let Some(Holder::Chat { by, .. }) = held(&root, &at(), Some(&folder), &holding, None) else {
        panic!("the claim holds it");
    };

    assert!(
        by.chars()
            .all(|c| !c.is_control() && !purlis_unicode::invisible(c)),
        "{by:?}"
    );
    assert!(
        by.starts_with("Fix it gnp.exe <script>alert(1)</script> word"),
        "{by:?}"
    );
    assert!(
        by.chars().count() <= 80,
        "{} chars: {by:?}",
        by.chars().count()
    );
    assert!(by.ends_with("word…"), "cut at a word: {by:?}");
    // A title of nothing but what cannot be seen names the chat by its number.
    let blank = OpenChats {
        live: Some(vec![live(Some("\u{200b}\n"))]),
        ..OpenChats::nobody()
    };
    assert!(matches!(
        held(&root, &at(), Some(&folder), &blank, None),
        Some(Holder::Chat { by, .. }) if by == "chat 7"
    ));
}
