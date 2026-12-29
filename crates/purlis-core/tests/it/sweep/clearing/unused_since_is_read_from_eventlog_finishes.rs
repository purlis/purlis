// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-237**: a folder is unused since the later of its two chats' last finishes, as the event
//! log says them; another chat's finish elsewhere is not one of them; and a chat mid-turn there
//! makes it used.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::Limits;
use purlis_core::sweep::clearing::{InUse, OpenChat, OpenNow, Unused, unused};
use purlis_core::sweep::removed::Clocks;

use super::{Bench, before, event, nobody, turn};

#[test]
fn unused_since_is_read_from_eventlog_finishes() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one"]);
    let one = bench.at("one");
    let now = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let places = [
        ("a", one.clone()),
        ("b", one.join("app")),
        ("c", bench.plane.clone()),
    ];
    let who = OpenNow {
        open: OpenChats {
            stand_at: places.iter().map(|(_, at)| at.clone()).collect(),
            ..OpenChats::nobody()
        },
        chats: places
            .iter()
            .map(|(id, at)| OpenChat {
                id: Some((*id).to_owned()),
                at: at.clone(),
                builds: false,
                idle_since: None,
            })
            .collect(),
    };
    let mut events = [
        turn("a", before(now, 200), before(now, 190)),
        turn("b", before(now, 100), before(now, 95)),
        turn("a", before(now, 80), before(now, 70)),
        turn("c", before(now, 20), before(now, 10)),
    ]
    .concat();
    let answer = |who: &OpenNow, events: &[_]| {
        unused(
            &bench.plane,
            &bench.folder("one"),
            who,
            &|| Ok(events.to_vec()),
            Clocks::Agree,
            &Limits::default(),
            now,
        )
    };
    let since = |since| {
        Ok(Unused {
            folder: bench.folder("one"),
            since,
        })
    };

    assert_eq!(answer(&who, &events), since(Some(before(now, 70))));
    assert_eq!(answer(&nobody(), &events), since(None));

    events.push(event("b", "hook.userpromptsubmit", before(now, 65)));
    assert_eq!(answer(&who, &events), Err(InUse::InTurn));

    let unread = unused(
        &bench.plane,
        &bench.folder("one"),
        &who,
        &|| Err(std::io::Error::other("it cannot be read")),
        Clocks::Agree,
        &Limits::default(),
        now,
    );
    assert!(matches!(unread, Err(InUse::NotKnown(_))), "{unread:?}");
}
