// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A refusal carries its numbers and ids as data, and a code of 1.109 is said only to a peer
//! that knows it** (#9345, D8.6 and D8.7 of #9337): a window before 1.109 ignores the data and
//! shows `why`; a relay before 1.109 drops it; and a host tells a link before 1.109
//! `not_started`, with no data, where it would say a typed refusal.

use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Answer, Client, Command, Holder, HolderKind, Host, Peer, Refusal, RefusalData,
    RefusalReason,
};
use purlis_session_protocol::version::{Speaks, Version};
use serde::{Deserialize, Serialize};
use tokio::io::duplex;

use crate::common::HELD;

/// The version before the typed refusals.
const BEFORE: Version = Version {
    major: 1,
    minor: 108,
};

/// A refusal as a build before 1.109 reads it: a code and a sentence.
#[derive(Debug, Serialize, Deserialize, thiserror::Error)]
#[error("{why} ({code})")]
struct RefusalBefore {
    code: String,
    why: String,
}

fn no_room() -> Refusal {
    Refusal {
        code: session::NO_ROOM.into(),
        why: "there is no room for the bundle: it needs 9 bytes and 5 are free".into(),
        data: RefusalData {
            needs: Some(9),
            free: Some(5),
            ..RefusalData::default()
        }
        .held(),
    }
}

#[test]
fn a_refusals_data_is_written_only_where_it_has_some() {
    let with = serde_json::to_value(no_room()).unwrap();
    assert_eq!(with["data"], serde_json::json!({"needs": 9, "free": 5}));

    let without = serde_json::to_value(Refusal {
        data: RefusalData::default().held(),
        ..no_room()
    })
    .unwrap();
    assert!(without.get("data").is_none(), "{without}");
    let read: Refusal =
        serde_json::from_value(serde_json::json!({"code": "not_started", "why": "no"})).unwrap();
    assert_eq!(read.data, None);
}

/// **An older window ignores the data and shows why; an older relay drops it** (R-029).
#[test]
fn an_older_window_ignores_a_refusals_data_and_shows_why_and_an_older_relay_drops_it() {
    let said = serde_json::to_string(&no_room()).unwrap();

    let read: RefusalBefore = serde_json::from_str(&said).expect("an older build reads it");
    assert_eq!(
        read.to_string(),
        "there is no room for the bundle: it needs 9 bytes and 5 are free (no_room)"
    );
    let passed_on = serde_json::to_value(&read).unwrap();
    assert!(passed_on.get("data").is_none(), "{passed_on}");
}

/// **What holds the disk is said by kind and size alone** (1.137, #10752): an older window reads the
/// refusal as before, and a kind of a later minor reads as one this build does not know.
#[test]
fn what_holds_the_disk_is_kinds_and_sizes_and_an_older_window_still_reads_the_refusal() {
    let mut full = no_room();
    full.data.as_mut().unwrap().holders = vec![Holder {
        kind: HolderKind::BranchFolders,
        bytes: 310,
    }];
    let said = serde_json::to_value(&full).unwrap();
    assert_eq!(
        said["data"],
        serde_json::json!({
            "needs": 9, "free": 5, "holders": [{"kind": "branch_folders", "bytes": 310}]
        })
    );
    let older: RefusalBefore = serde_json::from_value(said).expect("an older build reads it");
    assert_eq!(older.code, session::NO_ROOM);
    assert_eq!(older.why, full.why);

    let later: Refusal = serde_json::from_value(serde_json::json!({
        "code": "no_room", "why": "full", "data": {"holders": [{"kind": "museums", "bytes": 1}]}
    }))
    .unwrap();
    assert_eq!(later.data().holders[0].kind, HolderKind::Unknown);
    let before: Refusal = serde_json::from_value(serde_json::json!({
        "code": "no_room", "why": "full", "data": {"free": 5}
    }))
    .unwrap();
    assert!(before.data().holders.is_empty());
}

#[test]
fn a_reason_of_a_later_minor_reads_as_unknown() {
    let read: Refusal = serde_json::from_value(serde_json::json!({
        "code": "link_stopped", "why": "stopped", "data": {"reason": "moved_away", "later": 1}
    }))
    .unwrap();
    assert_eq!(read.data().reason, Some(RefusalReason::Unknown));
}

/// **Each typed refusal is `not_started` to a link before 1.109, its sentence kept and its data
/// gone; any other code is as it was** (R-032).
#[test]
fn a_typed_refusal_is_said_as_not_started_to_a_link_before_it() {
    for code in session::TYPED_REFUSALS {
        let refusal = Refusal {
            code: (*code).into(),
            ..no_room()
        };
        let told = refusal.clone().said_to(BEFORE);
        assert_eq!(told.code, session::NOT_STARTED, "{code}");
        assert_eq!(told.why, refusal.why, "{code}");
        assert_eq!(told.data, None, "{code}");
        assert_eq!(refusal.clone().said_to(session::VERSION), refusal, "{code}");
    }
    let key = Refusal {
        code: session::KEY_CHANGED.into(),
        ..no_room()
    };
    assert_eq!(key.said_to(BEFORE).code, session::KEY_CHANGED);
}

/// A host that refuses every command as it has no room, and answers `heads_held` with every
/// ability, whatever its link: a relay passes on what the runner told it.
struct NoRoom;

impl Host for NoRoom {
    async fn call(&self, command: Command, _peer: &Peer) -> Result<Answer, Refusal> {
        match command {
            Command::HeadsHeld { .. } => Ok(Answer::Code {
                heads: Vec::new(),
                abilities: session::ABILITIES.to_vec(),
            }),
            _ => Err(no_room()),
        }
    }
}

async fn client_speaking(version: Version) -> Client {
    let (a, b) = duplex(64 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            Speaks::new([version]),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), NoRoom, None));
    Client::new(client.unwrap()).0
}

/// **A host says a typed refusal only to a peer that knows it** (R-032): over a link of 1.109
/// the client hears `no_room` with its numbers; over a link of 1.108, `not_started` and no data.
#[tokio::test]
async fn a_host_says_a_typed_refusal_only_to_a_peer_at_or_past_its_version() {
    let now = client_speaking(session::VERSION).await;
    let refused = now.list().await.unwrap_err();
    let refusal = refused.refusal().expect("refused");
    assert_eq!(refusal.code, session::NO_ROOM);
    assert_eq!(refusal.data(), *no_room().data.unwrap());

    let older = client_speaking(BEFORE).await;
    let refused = older.list().await.unwrap_err();
    let refusal = refused.refusal().expect("refused");
    assert_eq!(refusal.code, session::NOT_STARTED);
    assert_eq!(refusal.data, None);
    assert_eq!(refusal.why, no_room().why);
}

/// **A host names abilities only to a peer that knows them** (R-034 with R-032): a relay of
/// this build passes on the runner's `heads_held` answer, and a window before 1.109 is told no
/// ability, as a relay before 1.109 would have dropped them.
#[tokio::test]
async fn a_host_names_abilities_only_to_a_peer_at_or_past_their_version() {
    let now = client_speaking(session::VERSION).await;
    let held = now.heads_held("p", "r").await.unwrap();
    assert_eq!(held.abilities, session::ABILITIES);

    let older = client_speaking(BEFORE).await;
    let held = older.heads_held("p", "r").await.unwrap();
    assert!(held.abilities.is_empty(), "{held:?}");
}

/// **`busy` and the send it names are `not_started` to a link before 1.110** (#9352, R-057),
/// one that knows the typed refusals of 1.109 included.
#[test]
fn busy_is_said_as_not_started_to_a_link_before_it() {
    let busy = Refusal {
        code: session::BUSY.into(),
        why: "another send of this code is running on the runner".into(),
        data: RefusalData {
            send_id: Some(purlis_session_protocol::code::SendId(41)),
            ..RefusalData::default()
        }
        .held(),
    };
    let before = Version {
        major: 1,
        minor: 109,
    };

    let told = busy.clone().said_to(before);

    assert_eq!(told.code, session::NOT_STARTED);
    assert_eq!(told.why, busy.why);
    assert_eq!(told.data, None);
    assert_eq!(busy.clone().said_to(session::VERSION), busy);
}

/// **`wrong_offset` and how much is held are `not_started` to a link before 1.114** (#9353).
#[test]
fn wrong_offset_is_said_as_not_started_to_a_link_before_it() {
    let wrong = Refusal {
        code: session::WRONG_OFFSET.into(),
        why: "the runner holds another part of this send".into(),
        data: RefusalData {
            bytes_held: Some(4),
            ..RefusalData::default()
        }
        .held(),
    };
    let before = Version {
        major: 1,
        minor: 113,
    };

    let told = wrong.clone().said_to(before);

    assert_eq!(told.code, session::NOT_STARTED);
    assert_eq!(told.data, None);
    assert_eq!(wrong.clone().said_to(session::VERSION), wrong);
}

/// **A send's id is 128 bits, 32 lowercase hex digits on the wire and nothing else**, so it is
/// safe as the name of a file a runner keeps (#9353). A number up to 64 bits is still read and
/// written as one, the form of 1.110.
#[test]
fn a_send_id_is_32_hex_digits_or_the_number_of_1_110() {
    use purlis_session_protocol::code::SendId;
    let id = SendId(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    let said = serde_json::to_string(&id).unwrap();
    assert_eq!(said, "\"0123456789abcdef0123456789abcdef\"");
    assert_eq!(serde_json::from_str::<SendId>(&said).unwrap(), id);
    assert_eq!(serde_json::from_str::<SendId>("41").unwrap(), SendId(41));
    assert_eq!(serde_json::to_string(&SendId(41)).unwrap(), "41");
    for other in [
        "\"29\"",
        "\"../../../../../../../../../etc/pwd\"",
        "\"0000000000000000000000000000002G\"",
        "-1",
    ] {
        assert!(serde_json::from_str::<SendId>(other).is_err(), "{other}");
    }
}

/// **A 128-bit id is not named to a link before 1.114**, which reads it as no number (#9353).
#[test]
fn busy_names_no_128_bit_id_to_a_link_before_1_114() {
    let busy = Refusal {
        code: session::BUSY.into(),
        why: "another send of this code is running on the runner".into(),
        data: RefusalData {
            send_id: Some(purlis_session_protocol::code::SendId(u128::MAX)),
            ..RefusalData::default()
        }
        .held(),
    };

    let told = busy.clone().said_to(Version {
        major: 1,
        minor: 113,
    });

    assert_eq!(told.code, session::BUSY);
    assert_eq!(told.data, None);
    assert_eq!(busy.clone().said_to(session::VERSION), busy);
}
