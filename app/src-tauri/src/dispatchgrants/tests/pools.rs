// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The grants for a dispatch that names a pool, in Settings' table (#9694): one whose pool is
//! gone says so, and a chat's own is listed while the chat is open and revoked there.

use super::table::persona;
use super::*;
use crate::runnerdispatches::{RunnerDispatches, pool_gone};
use purlis_core::dispatchpool::{self, PoolGrant};

/// A world where steward chats, for work in the workspace runners, may use pool `builds`.
fn with_a_pool_grant() -> World {
    let world = World::new();
    persona(&world, "steward");
    std::fs::create_dir_all(world.root().join("workspaces/runners")).expect("a workspace");
    dispatchpool::grant(
        world.root(),
        &PoolGrant::new("steward", "runners", "builds").expect("a grant"),
    )
    .expect("kept");
    world
}

/// The pools of a machine that has `names`.
fn machine_with(names: &[&str]) -> PoolsHere {
    PoolsHere {
        kept: Some(names.iter().map(|name| (*name).to_owned()).collect()),
        chats: Vec::new(),
    }
}

/// What a chat is let use, as the table is handed it, for chat 4 of steward's.
fn chats_of(dispatches: &RunnerDispatches) -> Vec<ChatPoolGrant> {
    dispatches
        .chat_pools()
        .into_iter()
        .map(|one| ChatPoolGrant {
            id: one.grant,
            chat: format!("steward {}", one.chat),
            asking: Some("steward".to_owned()),
            pool: one.pool,
            gone: one.gone,
        })
        .collect()
}

fn listed(world: &World, pools: &PoolsHere) -> Vec<DispatchGrant> {
    let (store, _) = store();
    grants_of(world.root(), &store, &world.locks, &|_| true, pools)
}

#[test]
fn a_persona_s_pool_grant_says_when_its_pool_is_not_on_this_machine() {
    let world = with_a_pool_grant();

    let here = listed(&world, &machine_with(&["builds"]));
    assert_eq!(here.len(), 1);
    assert_eq!(here[0].pool.as_deref(), Some("builds"));
    assert_eq!(here[0].nowhere, None, "its pool is here");

    let gone = listed(&world, &machine_with(&["other"]));
    assert_eq!(gone.len(), 1, "still listed, for its Remove");
    assert_eq!(
        gone[0].nowhere.as_deref(),
        Some("Pool builds is not on this machine now, so this grant covers nothing.")
    );
}

#[test]
fn a_machine_whose_pools_do_not_read_says_no_pool_is_gone() {
    let world = with_a_pool_grant();
    assert_eq!(listed(&world, &PoolsHere::default())[0].nowhere, None);
}

#[test]
fn a_chat_s_own_pool_grant_is_listed_with_its_chat_and_says_when_its_pool_was_removed() {
    let world = World::new();
    let dispatches = RunnerDispatches::default();
    dispatches.let_chat_use(4, "listed-in-settings");
    let table = |dispatches: &RunnerDispatches| {
        listed(
            &world,
            &PoolsHere {
                chats: chats_of(dispatches),
                ..machine_with(&["listed-in-settings"])
            },
        )
    };

    let rows = table(&dispatches);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].level, GrantLevel::Chat);
    assert_eq!(rows[0].chat.as_deref(), Some("steward 4"));
    assert_eq!(rows[0].asking.as_deref(), Some("steward"));
    assert_eq!(rows[0].target, "pool listed-in-settings");
    assert_eq!(rows[0].pool.as_deref(), Some("listed-in-settings"));
    assert_eq!(rows[0].workspace, None, "it holds wherever the chat works");
    assert_eq!(rows[0].nowhere, None);

    // Removed, and one of its name added again: the chat's yes was for the earlier one.
    pool_gone("listed-in-settings");
    let rows = table(&dispatches);
    assert!(
        rows[0]
            .nowhere
            .as_deref()
            .is_some_and(|why| why.contains("was removed after")),
        "{:?}",
        rows[0].nowhere
    );

    dispatches.forget(4);
    assert_eq!(table(&dispatches), [], "it ends with its chat");
}

#[test]
fn revoking_a_chat_s_own_pool_grant_is_audited_first_and_the_chat_is_asked_again() {
    let world = World::new();
    let dispatches = RunnerDispatches::default();
    dispatches.let_chat_use(4, "builds");
    dispatches.let_chat_use(5, "builds");
    let chats = chats_of(&dispatches);
    let id = chats[0].id.clone();
    let revoked = |world: &World, id: &str| {
        world.on(|ground| revoke_chat_pool(&dispatches, &chats_of(&dispatches), id, ground.audit))
    };

    // Where it cannot be recorded, it stands.
    let unlogged = World {
        logging: false,
        ..World::new()
    };
    assert!(matches!(revoked(&unlogged, &id), Some(Err(_))));
    assert!(dispatches.chat_may_use(4, "builds"));

    assert_eq!(revoked(&world, &id), Some(Ok(())));
    assert!(!dispatches.chat_may_use(4, "builds"));
    assert!(dispatches.chat_may_use(5, "builds"), "another chat's stays");
    assert_eq!(
        world.audited(),
        [(
            None,
            "trust.dispatch.revoke",
            Some("steward".to_owned()),
            "pool builds".to_owned(),
            "chat"
        )]
    );

    // Gone already: refused in a sentence. A persona's grant is not this one's to take.
    assert!(matches!(revoked(&world, &id), Some(Err(_))));
    let persona_s = pool_grant_id("steward", "runners", "builds");
    assert_eq!(revoked(&world, &persona_s), None);
    assert_eq!(world.audited().len(), 1);
}

/// **A revoke is recorded only where it takes something away** (#10286): the grant's chat may
/// close, or another Revoke land, after the open chats were read.
#[test]
fn revoking_a_chat_s_pool_grant_that_went_since_the_chats_were_read_records_nothing() {
    let world = World::new();
    let dispatches = RunnerDispatches::default();
    dispatches.let_chat_use(4, "builds");
    dispatches.let_chat_use(5, "builds");
    let chats = chats_of(&dispatches);
    let revoked =
        |id: &str| world.on(|ground| revoke_chat_pool(&dispatches, &chats, id, ground.audit));

    dispatches.forget(4);
    assert!(matches!(revoked(&chats[0].id), Some(Err(_))));
    assert_eq!(world.audited(), [], "its chat closed first");

    assert_eq!(revoked(&chats[1].id), Some(Ok(())));
    assert!(matches!(revoked(&chats[1].id), Some(Err(_))));
    assert_eq!(world.audited().len(), 1, "the second Revoke found it gone");
}

/// #10286: a revoke that was recorded never answers that it failed, though the chat closed while
/// the event log wrote it.
#[test]
fn a_chat_closing_while_its_pool_grant_s_revoke_is_recorded_leaves_it_revoked() {
    let dispatches = RunnerDispatches::default();
    dispatches.let_chat_use(4, "builds");
    let chats = chats_of(&dispatches);
    let audit = |_: Option<u32>, _: &dispatchgrant::Audited<'_>| {
        dispatches.forget(4);
        Ok(())
    };

    assert_eq!(
        revoke_chat_pool(&dispatches, &chats, &chats[0].id, &audit),
        Some(Ok(()))
    );
    assert!(!dispatches.chat_may_use(4, "builds"));
}
