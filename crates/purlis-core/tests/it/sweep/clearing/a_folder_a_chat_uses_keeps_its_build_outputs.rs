// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder a chat is using keeps every build output** (#8206's second refusal, R-237): a chat
//! in a turn there however long ago it began, one that finished less than an hour ago, one that
//! holds the folder by its claim from elsewhere, one with no finish yet, one purlis cannot tell
//! of; and no folder is unused while who is open is not known, or the clocks disagree.

use std::path::PathBuf;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::clearing::{InUse, NotCleared, OpenChat, OpenNow};
use purlis_core::sweep::removed::Clocks;

use super::{Ask, Bench, CHAT, before, event, nobody, standing, turn};

#[test]
fn a_folder_a_chat_uses_keeps_its_build_outputs() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let one = bench.at("one");
    let target = one.join("target");
    let now = bench.later();
    let refused = |ask: &Ask<'_>| {
        let cleared = bench.clear(ask, std::slice::from_ref(&target), now);
        assert_eq!(cleared.entries, Vec::<PathBuf>::new());
        assert!(target.join("made.txt").is_file(), "{cleared:?}");
        match cleared.refused.as_slice() {
            [(path, NotCleared::InUse(why))] if *path == target => why.clone(),
            other => panic!("{other:?}"),
        }
    };

    // Standing in it, or deep in it: in a turn that began five hours ago, finished 59 minutes
    // ago, and with no finish the log knows.
    for at in [one.clone(), one.join("app")] {
        let long_turn = [
            turn(CHAT, before(now, 400), before(now, 350)),
            vec![event(CHAT, "hook.userpromptsubmit", before(now, 300))],
        ]
        .concat();
        for (events, why) in [
            (long_turn, InUse::InTurn),
            (
                turn(CHAT, before(now, 90), before(now, 59)),
                InUse::EndedLately,
            ),
            (Vec::new(), InUse::NoTurnYet),
        ] {
            let ask = Ask {
                who: standing(&at, false),
                events,
                ..Ask::default()
            };
            assert_eq!(refused(&ask), why);
        }
    }

    // A chat there with no id, one the host counts and names nowhere, and an unknown answer.
    let no_id = OpenNow {
        chats: vec![OpenChat {
            id: None,
            at: one.clone(),
            builds: false,
            idle_since: None,
        }],
        ..standing(&one, false)
    };
    let named_nowhere = OpenNow {
        chats: Vec::new(),
        ..standing(&one, false)
    };
    let unknown = OpenNow {
        open: OpenChats {
            unknown: true,
            ..OpenChats::nobody()
        },
        ..nobody()
    };
    for who in [no_id, named_nowhere, unknown] {
        let why = refused(&Ask {
            who,
            events: turn(CHAT, before(now, 500), before(now, 400)),
            ..Ask::default()
        });
        assert!(matches!(why, InUse::NotKnown(_)), "{why:?}");
    }
    let moved = Ask {
        clocks: Clocks::Disagree,
        ..Ask::default()
    };
    assert_eq!(refused(&moved), InUse::ClockMoved);

    // A chat that stands elsewhere and holds the folder by its claim.
    let who = bench.claimed(before(now, 300));
    let holding = |ended: i64| Ask {
        who: who.clone(),
        events: turn(CHAT, before(now, 90), before(now, ended)),
        ..Ask::default()
    };
    assert_eq!(refused(&holding(59)), InUse::EndedLately);
    assert!(bench.marks().is_empty(), "a refusal marks nothing");

    // Its last turn an hour gone, its claim keeps nothing.
    let cleared = bench.clear(&holding(60), std::slice::from_ref(&target), now);
    assert_eq!(cleared.entries, [target], "{cleared:?}");
}
