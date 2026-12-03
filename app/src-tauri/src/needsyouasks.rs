// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A policy ask that reaches nobody goes to needs-you** (M75-19b, #7471; spec §6.8 point 8 and
//! §8.3 to §8.5): the app's side of [`purlis_core::policy::needsyou`].
//!
//! - **Where an ask goes.** Before the app holds a policy `@ask` for the person, it reads whether
//!   the chat is attended (the fact it holds, [`purlis_core::attendance::of_held`]: no fact is
//!   unattended) and routes it ([`reach`], [`needsyou::route`]). This process is the window, so
//!   a window can be reached from it; the app closed, a runner away, a pool and headless `purlis
//!   serve` never run this code.
//! - **A refused ask** is raised once in needs-you, one item for each rule that asks ([`raise`]),
//!   under the caps in force in its project ([`caps_in`]), which hold that project's items alone,
//!   and the chat is told [`needsyou::refusal`].
//! - **The chat is told the person's answer at its next call** ([`tell_next_call`]): at the read
//!   of what the person said that every turn of a chat makes, its notes are taken from needs-you
//!   and handed to it as purlis's own word. Taking them holds no cap and writes nothing where
//!   there was none, so a turn in one project never evicts another project's item (review of
//!   #7471, round 2).
//! - **A chat is named by its ULID alone** ([`chat_name`]). Its number is dealt again after a
//!   restart and needs-you is the machine's, so a note kept by number could reach another chat:
//!   a chat with no ULID yet has its ask refused as not kept, and is told nothing.
//!
//! Harness permission prompts are not routed here: no rule asks them (spec §3.3 leaves Asks #9,
//! #12 and #14 to slice 08), so they stay the pane's.

use purlis_core::policy::needsyou::{self, Caps, Key, Narrowed, Raise, Reach, Store, Why};

/// **The needs-you caps in force in the plane at `root`**: the `asks.needs-you-*` limits.
pub fn caps_in(root: &std::path::Path) -> Caps {
    Caps::from_limits(&|key| purlis_core::policy::decide::limit_in_plane(root, key))
}

/// **Whether the person can be reached for chat `session`'s ask**: its attendance as the app
/// holds it, and a window, which this process is.
pub fn reach(held: &crate::planes::Held, session: u32) -> Reach {
    let attendance = purlis_core::attendance::of_held(held.chats().attendance_of(session));
    Reach::of(attendance, true)
}

/// **How the app names a chat in needs-you**: its ULID, which a This-chat or Once grant is keyed
/// on. None where it has none yet: never its number, which a restart deals to another chat.
pub fn chat_name(held: &crate::planes::Held, session: u32) -> Option<String> {
    held.chats().id_of(session)
}

/// **The machine's needs-you**, where the app keeps a data home (none in a test of its own).
fn store(held: &crate::planes::Held) -> Option<Store> {
    held.config().and_then(|_| Store::here())
}

/// **One policy ask refused before anyone was asked**: what needs-you keeps of it.
#[derive(Debug, Clone)]
pub struct Refused<'a> {
    /// The `@id` of each rule that asks: one item each.
    pub rules: Vec<&'a str>,
    /// The action.
    pub action: &'a str,
    /// The resource's kind and id.
    pub resource: (&'a str, &'a str),
    /// The request, whose digest is in the key.
    pub request: &'a str,
    /// What it asks, in one line made by the host.
    pub said: &'a str,
    /// The workspace the chat works in (empty at the project root).
    pub workspace: &'a str,
    /// The chat ([`chat_name`]): none where it has no ULID, and then nothing is kept.
    pub chat: Option<&'a str>,
    /// Why nobody was asked.
    pub why: Why,
}

/// **Raises `refused` in `store` at `now`, one item for each rule that asks**, in `project` under
/// its `caps` (which hold that project's items alone), and says what the chat is told
/// ([`needsyou::refusal`]): that it is in needs-you only where every item is. A chat with no ULID
/// keeps nothing.
pub fn raise_in(
    store: Option<&Store>,
    refused: &Refused<'_>,
    project: &str,
    now: u64,
    caps: Caps,
) -> String {
    let digest = needsyou::digest_of(refused.action, refused.resource.1, refused.request);
    let kept = store.zip(refused.chat).is_some_and(|(store, chat)| {
        !refused.rules.is_empty()
            && refused.rules.iter().all(|rule| {
                let raise = Raise {
                    key: Key::new(rule, refused.resource.1, refused.workspace, &digest),
                    action: refused.action,
                    said: refused.said,
                    request: refused.request,
                    why: refused.why,
                    chat,
                    project,
                };
                let narrowed = Narrowed {
                    resource_kind: refused.resource.0.to_owned(),
                    narrowing: serde_json::Map::new(),
                };
                match store.raise_narrowed(raise, narrowed, now, caps) {
                    Ok(kept) => kept,
                    Err(why) => {
                        tracing::warn!("purlis: an ask was not kept in needs-you: {why}");
                        false
                    }
                }
            })
    });
    needsyou::refusal(refused.why, refused.said, kept)
}

/// [`raise_in`], in this machine's needs-you, under the caps in force in project `held`.
pub fn raise(held: &crate::planes::Held, refused: &Refused<'_>) -> String {
    raise_in(
        store(held).as_ref(),
        refused,
        &held.root().to_string_lossy(),
        crate::sandboxing::now_secs(),
        caps_in(held.root()),
    )
}

/// **Hands chat `session` what the person answered of its asks in needs-you**, taken from
/// `store`: each is a word of purlis's on the road the person's words take, so its next turn
/// reads it once. No cap is held, so no other item is touched, and a chat with no ULID (`chat`
/// none) is told nothing.
pub fn tell_next_call_in(
    store: Option<&Store>,
    talk: &mut purlis_core::dispatchtalk::Talk,
    session: u32,
    chat: Option<&str>,
) {
    let (Some(store), Some(chat)) = (store, chat) else {
        return;
    };
    match store.take_told(chat) {
        Ok(told) => {
            for one in told {
                talk.needs_you_word(session, one);
            }
        }
        Err(why) => tracing::warn!("purlis: chat {session}'s needs-you notes were not read: {why}"),
    }
}

/// [`tell_next_call_in`], in this machine's needs-you, for chat `session` of project `held`.
pub fn tell_next_call(held: &crate::planes::Held, session: u32) {
    let Some(store) = store(held) else { return };
    let chat = chat_name(held, session);
    tell_next_call_in(
        Some(&store),
        &mut held.tasks().ledger().talk,
        session,
        chat.as_deref(),
    );
}

#[cfg(test)]
mod tests;
