// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Each chat's finishes, for its finish rows in Updates › Mine** (T1-31, R-241, R-178, R-179):
//! its turns that ended and its own runs that ended failed, each with its turn's blocks still
//! unresolved at its end, read from this machine's event log through
//! `purlis_core::eventlog::finishes`. The core decides "unresolved" at the turn's end; the
//! window only draws what it counted.
//!
//! **Pull-only**: the window asks as a chat's turn ends, and nothing here is told to it, kept or
//! counted as new. Only the last day's finishes are answered, as an update is kept a day
//! (`purlis_core::inboxupdates::KEPT_FOR_SECS`).

use std::collections::HashMap;

use purlis_core::eventlog::finishes::{self, Finish, How, Unresolved};

use crate::planes::PlaneId;

/// **The asked chats' finishes, and the stamp of the Locks their blocks' levels were read under**
/// (#8066). The window reads each chat again only as its turn ends (#7903), so a Locks change
/// would leave another chat's levels as they were: it holds each chat's answer with this stamp,
/// and asks again for a chat with blocks held under a stamp the newest answer no longer says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct FinishedTurns {
    pub turns: Vec<FinishedTurn>,
    /// The stamp of the Locks every `allow_levels` here was read under.
    pub locks: LocksStamp,
}

/// **A stamp of a project's policy Locks** (#8066): alike while they are, and apart once they
/// moved. It says nothing of what they are, and holds only for this run of the app.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct LocksStamp(String);

impl From<&purlis_core::sandbox::policy::Locks> for LocksStamp {
    fn from(locks: &purlis_core::sandbox::policy::Locks) -> Self {
        // In hex: the window reads a number above 2^53 only as a string.
        Self(format!("{:016x}", locks.stamp()))
    }
}

/// **One finish of a chat's** (R-241, R-178): a turn that ended, or its own run ended failed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct FinishedTurn {
    pub session: u32,
    /// The id of the event that ended it: what its row is noted by.
    pub key: String,
    /// When, in seconds since 1970.
    pub at: u32,
    /// Its own run ended failed, rather than its turn ending.
    pub failed: bool,
    /// Its turn's blocks still unresolved at its end, one a target: none for a failed run.
    pub blocked: u32,
    /// Those blocks, each by who blocked it and what at (T1-33, R-300), as the Chat log words a
    /// block's: what its finish row offers ways out of.
    pub blocks: Vec<FinishedBlock>,
}

/// **An unresolved block of a finished turn** (T1-33, R-300): its source, qualifier and
/// target, and the chat's harness (Q272), in the words the Chat log row reads them in, so a
/// finish row offers the ways out its Chat log row does.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct FinishedBlock {
    pub source: String,
    /// `unverified` or `cant_tell`, or none for a plain report.
    pub qualifier: Option<String>,
    pub target_kind: Option<String>,
    pub target: Option<String>,
    /// The chat's harness (`claude`, `codex`, `opencode`), or `unknown`: whose own check a
    /// `harness_check` block was.
    pub harness: String,
    /// The labels its Allow next time may offer (T1-34, Q278), as policy keeps them.
    pub allow_levels: Vec<crate::sandboxing::GrantLevel>,
}

impl From<Unresolved> for FinishedBlock {
    fn from(
        Unresolved {
            source,
            qualifier,
            target,
            harness,
        }: Unresolved,
    ) -> Self {
        let (target_kind, target) = target.as_ref().map(crate::chatlog::target_of).unzip();
        Self {
            source: crate::chatlog::word_of(source),
            qualifier: qualifier.map(crate::chatlog::word_of),
            target_kind,
            target,
            harness,
            // The core says them where the project's policy is read ([`with_levels`]).
            allow_levels: Vec::new(),
        }
    }
}

/// **`block` with the labels its Allow next time may offer under `locks`** (T1-34, Q278;
/// #1906): the core's word, so the window offers only those.
fn with_levels(
    mut block: FinishedBlock,
    locks: &purlis_core::sandbox::policy::Locks,
) -> FinishedBlock {
    block.allow_levels = crate::network::next_time_levels(
        locks,
        &block.source,
        block.qualifier.as_deref(),
        block.target_kind.as_deref(),
        block.target.as_deref(),
    );
    block
}

/// The finishes of chat `session` (logged as `chat`) among `events` that ended at or after
/// `since`, in seconds since 1970. A finish whose id says no time is left out: nothing places it.
#[cfg(test)]
fn finished_of(
    events: &[purlis_core::eventlog::Event],
    session: u32,
    chat: &str,
    since: u64,
) -> Vec<FinishedTurn> {
    turns_of(finishes::finishes(events, chat), session, since)
}

/// `finishes` of chat `session` that ended at or after `since`, as the window is told them.
fn turns_of(finishes: Vec<Finish>, session: u32, since: u64) -> Vec<FinishedTurn> {
    finishes
        .into_iter()
        .filter_map(
            |Finish {
                 ulid,
                 at_ms,
                 how,
                 blocked,
                 unresolved,
                 ..
             }| {
                let at = at_ms? / 1000;
                (at >= since).then(|| FinishedTurn {
                    session,
                    key: ulid,
                    at: u32::try_from(at).unwrap_or(u32::MAX),
                    failed: how == How::Failed,
                    blocked,
                    blocks: unresolved.into_iter().map(FinishedBlock::from).collect(),
                })
            },
        )
        .collect()
}

/// The log's files, kept indexed by chat while they do not change (H15, #7902): every ask of
/// every chat shares them, where each used to parse the whole log.
static RECENT: std::sync::LazyLock<finishes::Recent> =
    std::sync::LazyLock::new(finishes::Recent::default);

/// **A project closed**: what is kept of its chats' finishes is let go of (#7902). Asked again,
/// once the project opens again, they are read again.
pub(crate) fn project_closed(chats: &[String]) {
    let chats: Vec<&str> = chats.iter().map(String::as_str).collect();
    RECENT.forget(&chats);
}

/// **Each asked chat's finishes in the last day** (R-241, R-178): its turns that ended and its
/// own runs that ended failed, each with its turn's blocks still unresolved at its end, from
/// this machine's event log, with the stamp of the Locks their levels were read under (#8066).
/// Read as a chat's turn ends, off the window's thread.
#[tauri::command]
#[specta::specta]
pub(crate) async fn finished_turns(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    sessions: Vec<u32>,
) -> Result<FinishedTurns, String> {
    let held = planes.held(&plane)?;
    let chats: Vec<(u32, String)> = sessions
        .into_iter()
        .filter_map(|session| Some((session, held.chats().logged_id_of(session)?)))
        .collect();
    let dir = match crate::EVENT_LOG.get() {
        Some(Ok(dir)) => dir.clone(),
        Some(Err(refused)) => {
            return Err(format!(
                "purlis keeps no event log on this machine: {}",
                refused.why
            ));
        }
        None => return Err("purlis keeps no event log on this machine.".to_owned()),
    };
    let since =
        crate::sandboxing::now_secs().saturating_sub(purlis_core::inboxupdates::KEPT_FOR_SECS);
    crate::answer("finished_turns", "reading the chats' finishes", move || {
        let asked: Vec<&str> = chats.iter().map(|(_, chat)| chat.as_str()).collect();
        let finished = if asked.is_empty() {
            HashMap::new()
        } else {
            RECENT
                .finishes(&dir, &asked, since)
                .map_err(|why| why.to_string())?
        };
        let locks = purlis_core::sandbox::policy::Locks::of(plane.root());
        Ok(answer_of(&chats, &finished, since, &locks))
    })
    .await
}

/// **What `finished_turns` answers of `finished`**, each of `chats`' finishes since `since` by
/// its logged id, in the order asked, each block's levels as `locks` keeps them and stamped with
/// them (#8066).
fn answer_of(
    chats: &[(u32, String)],
    finished: &HashMap<String, Vec<Finish>>,
    since: u64,
    locks: &purlis_core::sandbox::policy::Locks,
) -> FinishedTurns {
    FinishedTurns {
        turns: chats
            .iter()
            .flat_map(|(session, chat)| {
                turns_of(
                    finished.get(chat).cloned().unwrap_or_default(),
                    *session,
                    since,
                )
            })
            .map(|turn| FinishedTurn {
                blocks: turn
                    .blocks
                    .into_iter()
                    .map(|block| with_levels(block, locks))
                    .collect(),
                ..turn
            })
            .collect(),
        locks: LocksStamp::from(locks),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "01J9ZZDEVICE0000000000000";
    const CHAT: &str = "01K6CHAT000000000000000004";
    const RUN: &str = "01K6RUN0000000000000000004";

    #[test]
    fn a_chats_finishes_are_its_turns_and_failed_runs_with_their_unresolved_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = purlis_core::eventlog::Log::open(dir.path(), DEVICE).unwrap();
        let mut write = |kind: &str, body: serde_json::Value| {
            log.append(Some(CHAT), Some(RUN), None, kind, body).unwrap();
        };
        write("hook.userpromptsubmit", serde_json::json!({}));
        write(
            purlis_core::eventlog::stops::BLOCK,
            serde_json::json!({ "tool": "Bash", "source": "guard", "args": "digest" }),
        );
        write("hook.stop", serde_json::json!({}));
        write("run.ended", serde_json::json!({ "state": "failed" }));
        let events = purlis_core::eventlog::read(dir.path()).unwrap();
        let finished = finished_of(&events, 4, CHAT, 0);
        let said: Vec<(bool, u32)> = finished
            .iter()
            .map(|one| (one.failed, one.blocked))
            .collect();
        assert_eq!(said, vec![(false, 1), (true, 0)]);
        assert!(finished.iter().all(|one| one.session == 4 && one.at > 0));
        // Past what is kept: none.
        assert!(finished_of(&events, 4, CHAT, u64::from(u32::MAX)).is_empty());
    }

    /// **R-300 (T1-33): a finish row's turn names its unresolved blocks**, in the words the
    /// window's Chat log row reads a block's source and target in, so both offer its ways out.
    #[test]
    fn a_finished_turn_names_its_unresolved_blocks_as_the_chat_log_words_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = purlis_core::eventlog::Log::open(dir.path(), DEVICE).unwrap();
        let mut write = |kind: &str, body: serde_json::Value| {
            log.append(Some(CHAT), Some(RUN), None, kind, body).unwrap();
        };
        write(
            "run.started",
            serde_json::json!({ "cause": "start", "harness": "codex" }),
        );
        write("hook.userpromptsubmit", serde_json::json!({}));
        write(
            purlis_core::eventlog::stops::BLOCK,
            serde_json::json!({
                "tool": "Bash",
                "source": "guard",
                "target": { "guard_arm": "A3b" },
                "args": "digest",
            }),
        );
        write("hook.stop", serde_json::json!({}));
        let events = purlis_core::eventlog::read(dir.path()).unwrap();
        let finished = finished_of(&events, 4, CHAT, 0);
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].blocked, 1);
        assert_eq!(
            finished[0].blocks,
            vec![FinishedBlock {
                source: "guard".to_owned(),
                qualifier: None,
                target_kind: Some("guard_arm".to_owned()),
                target: Some("A3b".to_owned()),
                // Whose check it was (Q272): the chat's harness, as its start said.
                harness: "codex".to_owned(),
                // A guard's block offers no Allow next time, so no label (Q278).
                allow_levels: Vec::new(),
            }],
        );
    }

    /// **#8066: an answer says the Locks its levels were read under.** A Locks change moves the
    /// stamp beside the levels it moved, and the same Locks stamp alike, so the window can tell
    /// a chat's levels held under older Locks from the answer alone.
    #[test]
    fn an_answer_is_stamped_with_the_locks_its_levels_were_read_under() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = purlis_core::eventlog::Log::open(dir.path(), DEVICE).unwrap();
        let mut write = |kind: &str, body: serde_json::Value| {
            log.append(Some(CHAT), Some(RUN), None, kind, body).unwrap();
        };
        write("hook.userpromptsubmit", serde_json::json!({}));
        write(
            purlis_core::eventlog::stops::BLOCK,
            serde_json::json!({
                "tool": "Bash",
                "source": "sandbox",
                "target": { "host": "api.example.com" },
            }),
        );
        write("hook.stop", serde_json::json!({}));
        let events = purlis_core::eventlog::read(dir.path()).unwrap();
        let finished = HashMap::from([(CHAT.to_owned(), finishes::finishes(&events, CHAT))]);
        let chats = [(4, CHAT.to_owned())];
        let open = purlis_core::sandbox::policy::Locks::none();
        let locked_by = |text: &str| {
            purlis_core::sandbox::policy::Locks::parse(
                text,
                std::path::Path::new("/etc/purlis/policy.json"),
            )
        };
        let policy = r#"{"owner": "IT", "sandbox": {"allow-scopes": ["once", "you", "chat"]}}"#;
        let locked = locked_by(policy);
        let levels = |answer: &FinishedTurns| answer.turns[0].blocks[0].allow_levels.clone();
        let before = answer_of(&chats, &finished, 0, &open);
        let after = answer_of(&chats, &finished, 0, &locked);
        assert_ne!(
            levels(&before),
            levels(&after),
            "the Locks moved the levels"
        );
        assert_ne!(before.locks, after.locks, "and the stamp with them");
        assert_eq!(before.locks, LocksStamp::from(&open));
        assert_eq!(
            answer_of(&chats, &finished, 0, &locked_by(policy)).locks,
            after.locks,
            "the same Locks stamp alike",
        );
        // A read naming no chat open here still says the stamp.
        assert_eq!(
            answer_of(&[], &HashMap::new(), 0, &locked).locks,
            after.locks
        );
    }
}
