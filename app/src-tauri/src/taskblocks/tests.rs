// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One answer for the tasks of one session that hit the same block (#1508): who it covers,
//! that it is bound to the blocks the app holds, what it keeps and where, and that it covers no
//! chat it did not list. Driven at [`answered`] and [`checked`] with a pretend app, so no chat
//! is started; the tests at the end start real chats, which needs a terminal.

use std::cell::RefCell;
use std::collections::HashMap;

use super::*;
use purlis_core::sandbox::hosts::Host;

const NPM: &str = "registry.npmjs.org";

/// steward 1 asked for talk (4), sweep (5) and probe (6); talk asked for deep (7). steward 2
/// (2) is another session, and its task is 8.
fn asker_of(chat: u32) -> Option<u32> {
    HashMap::from([(4, 1), (5, 1), (6, 1), (7, 4), (8, 2)])
        .get(&chat)
        .copied()
}

/// The project at `root`, as the window names it.
fn plane_of(root: &std::path::Path) -> PlaneId {
    serde_json::from_value(serde_json::json!(root.display().to_string())).expect("a plane id")
}

fn host() -> What {
    What::Host(Host::parse(NPM).expect("a host"))
}

/// Task `task` seen blocked on reaching `target`.
fn seen(task: u32, target: &str) -> SeenBlock {
    SeenBlock {
        task,
        operation: "connect".to_owned(),
        kind: "host".to_owned(),
        what: GrantWhat::Host,
        target: target.to_owned(),
    }
}

fn on_npm(tasks: &[u32]) -> Vec<SeenBlock> {
    tasks.iter().map(|task| seen(*task, NPM)).collect()
}

/// The block `seen` names, as the app holds it.
fn held(one: &SeenBlock) -> HeldBlock {
    HeldBlock {
        operation: one.operation.clone(),
        kind: one.kind.clone(),
        what: one.what,
        target: normalised(one.what, &one.target).expect("named"),
    }
}

/// What a pretend app holds, and was asked to keep, audit and owe.
#[derive(Default)]
struct App {
    blocks: Blocks,
    kept: RefCell<Vec<(u32, String, &'static str)>>,
    noted: RefCell<Vec<u32>>,
    owed: RefCell<Vec<(u32, String)>>,
}

impl App {
    /// An app holding each of `tasks` on reaching the npm registry.
    fn blocked(tasks: &[u32]) -> Self {
        let app = Self::default();
        for one in on_npm(tasks) {
            app.blocks.heard(one.task, held(&one));
        }
        app
    }

    fn kept(&self) -> Vec<(u32, String, &'static str)> {
        self.kept.borrow().clone()
    }

    fn owed(&self) -> Vec<u32> {
        self.owed.borrow().iter().map(|(task, _)| *task).collect()
    }

    fn check(&self, session: u32, seen: &[SeenBlock]) -> Result<(Vec<u32>, HeldBlock), String> {
        checked(
            session,
            seen,
            &Reading {
                asker_of: &asker_of,
                holds: &|task, block| self.blocks.holds(task, block),
            },
        )
    }

    /// Answers `seen` of `session` at `level`, every task judged to `judge`, keeping refused
    /// for the tasks of `failing`.
    fn answer(
        &self,
        session: u32,
        seen: &[SeenBlock],
        level: GrantLevel,
        judge: Judge<'_>,
        failing: &[u32],
    ) -> Result<TasksAnswered, String> {
        let mut keep = |task: u32, what: &What, level: Level| {
            if failing.contains(&task) {
                return Err("the event log is not open".to_owned());
            }
            self.kept
                .borrow_mut()
                .push((task, what.target(), level.word()));
            Ok(())
        };
        answered(
            session,
            seen,
            level,
            &Reading {
                asker_of: &asker_of,
                holds: &|task, block| self.blocks.holds(task, block),
            },
            Doing {
                judge,
                keep: &mut keep,
                note: &|task, _, _| {
                    self.noted.borrow_mut().push(task);
                    Ok(())
                },
                owe: &|task, _, told| self.owed.borrow_mut().push((task, told)),
            },
        )
        .map_err(|not| not.said)
    }
}

fn to_host(
    level: Level,
) -> impl Fn(u32, &HeldBlock) -> Result<(What, Level), crate::sandboxing::NotJudged> {
    move |_, _| Ok((host(), level))
}

#[test]
fn a_task_is_below_the_session_that_asked_for_it_at_any_depth_and_nothing_else_is() {
    assert!(below(&asker_of, 1, 4));
    assert!(below(&asker_of, 1, 7), "a task of a task");
    assert!(below(&asker_of, 4, 7));
    assert!(!below(&asker_of, 1, 1), "a session is not its own task");
    assert!(!below(&asker_of, 4, 1), "nor is the chat that asked");
    assert!(!below(&asker_of, 4, 5), "nor a sibling");
    assert!(!below(&asker_of, 1, 8), "nor another session's task");
    assert!(!below(&asker_of, 1, 99), "nor a chat with no record");
    let looping = |chat: u32| match chat {
        10 => Some(11),
        11 => Some(10),
        _ => None,
    };
    assert!(!below(&looping, 1, 10));
}

#[test]
fn a_host_is_matched_as_a_grant_matches_it() {
    let host = |typed| normalised(GrantWhat::Host, typed);
    assert_eq!(host("Registry.NPMjs.org.").as_deref(), Some(NPM));
    assert_eq!(host("registry.npmjs.org:443").as_deref(), Some(NPM));
    assert_eq!(host("registry.npmjs.org:80").as_deref(), Some(NPM));
    assert_eq!(
        host("registry.npmjs.org:8443").as_deref(),
        Some("registry.npmjs.org:8443")
    );
    assert_eq!(host("not a host"), None);
    assert_eq!(normalised(GrantWhat::Vault, "prod"), None);
}

#[test]
fn the_app_holds_one_block_per_operation_and_kind_and_each_host_until_it_is_answered_or_the_chat_ends()
 {
    let blocks = Blocks::default();
    let npm = held(&seen(4, NPM));
    let other = held(&seen(4, "api.example.com"));
    blocks.heard(4, npm.clone());
    assert!(blocks.holds(4, &npm));
    // Another host refused beside it is asked about with it (#1637): both are held, so the
    // one Notice's Allow can answer each.
    blocks.heard(4, other.clone());
    assert!(blocks.holds(4, &npm));
    assert!(blocks.holds(4, &other));
    blocks.answered(4, &other);
    assert!(!blocks.holds(4, &other));
    assert!(
        blocks.holds(4, &npm),
        "answering one host leaves the other up"
    );
    // A newer folder of the same operation and kind is the one the Notice shows now.
    let write = |folder: &str| HeldBlock {
        operation: "write".to_owned(),
        kind: "home".to_owned(),
        what: GrantWhat::Write,
        target: folder.to_owned(),
    };
    blocks.heard(4, write("/Users/dev/a"));
    blocks.heard(4, write("/Users/dev/b"));
    assert!(!blocks.holds(4, &write("/Users/dev/a")));
    assert!(blocks.holds(4, &write("/Users/dev/b")));
    // A host the report did not name stands beside the named ones: neither replaces the other.
    let unnamed = HeldBlock::unnamed_host("connect", "host");
    blocks.heard(4, unnamed.clone());
    assert!(blocks.holds(4, &unnamed) && blocks.holds(4, &npm));
    blocks.heard(6, npm.clone());
    blocks.ended(6);
    assert!(!blocks.holds(6, &npm));
}

#[test]
fn only_the_answer_that_lets_a_block_go_says_it_did() {
    // Q262 amended: a dismissal and an Allow racing for one block write one answer between
    // them, the one whose `answered` removed it.
    let blocks = Blocks::default();
    let npm = held(&seen(4, NPM));
    blocks.heard(4, npm.clone());
    assert!(blocks.answered(4, &npm), "the first answer lets it go");
    assert!(
        !blocks.answered(4, &npm),
        "the second finds nothing left to answer"
    );
    assert!(
        !blocks.answered(5, &npm),
        "a chat never held on it has nothing to answer"
    );
}

#[test]
fn each_block_held_says_when_it_was_first_heard_until_it_is_let_go() {
    // #1700: what the asks registry orders the longest waiting first by. Heard again while it
    // is held, a block keeps the time it began to wait; let go and heard anew, it starts again.
    let blocks = Blocks::default();
    let npm = held(&seen(4, NPM));
    let other = held(&seen(5, "api.example.com"));
    blocks.heard_at(4, npm.clone(), 100);
    blocks.heard_at(5, other.clone(), 150);
    blocks.heard_at(4, npm.clone(), 200);
    assert_eq!(
        blocks.every_since(),
        [(4, npm.clone(), Some(100)), (5, other.clone(), Some(150))]
    );

    blocks.answered(4, &npm);
    blocks.heard_at(4, npm.clone(), 300);
    assert_eq!(blocks.every_since()[0], (4, npm, Some(300)));
}

/// The app holds as much as the window shows (#1637): at most [`MOST_HOSTS_PER_BLOCK`] hosts of
/// one block, the oldest going first, and at most [`MOST_HELD_PER_CHAT`] blocks, however many
/// hosts each names.
#[test]
fn the_hosts_and_blocks_held_for_one_chat_are_bounded_oldest_first() {
    let blocks = Blocks::default();
    let named: Vec<HeldBlock> = (0..=MOST_HOSTS_PER_BLOCK)
        .map(|at| held(&seen(4, &format!("h{at}.example.com"))))
        .collect();
    for one in &named {
        blocks.heard(4, one.clone());
    }
    assert!(!blocks.holds(4, &named[0]), "the oldest host went first");
    assert!(named[1..].iter().all(|one| blocks.holds(4, one)));
    // Other blocks push out the oldest block, all of its hosts at once.
    for kind in ["home", "system", "toolchain-cache", "project-files", "temp"] {
        blocks.heard(
            4,
            HeldBlock {
                operation: "write".to_owned(),
                kind: kind.to_owned(),
                what: GrantWhat::Write,
                target: format!("/x/{kind}"),
            },
        );
    }
    assert!(named.iter().all(|one| !blocks.holds(4, one)));
}

/// #1709: a host whose connection the proxy holds now is never pushed out by the hosts or
/// blocks heard after it, however many, so the person can still answer it; once it no longer
/// waits it goes as any other, oldest first.
#[test]
fn a_held_ask_is_not_dropped_while_its_connection_waits() {
    let blocks = Blocks::default();
    let waiting = held(&seen(4, "waits.example.com"));
    blocks.heard_waiting(4, waiting.clone());
    let burst: Vec<HeldBlock> = (0..=MOST_HOSTS_PER_BLOCK)
        .map(|at| held(&seen(4, &format!("h{at}.example.com"))))
        .collect();
    for one in &burst {
        blocks.heard(4, one.clone());
    }
    assert!(blocks.holds(4, &waiting), "{:?}", blocks.every());
    assert!(
        !blocks.holds(4, &burst[0]),
        "the oldest host that waits on nothing went first"
    );
    for kind in [
        "home",
        "system",
        "toolchain-cache",
        "project-files",
        "temp",
        "other",
    ] {
        blocks.heard(
            4,
            HeldBlock {
                operation: "write".to_owned(),
                kind: kind.to_owned(),
                what: GrantWhat::Write,
                target: format!("/x/{kind}"),
            },
        );
    }
    assert!(
        blocks.holds(4, &waiting),
        "other blocks do not push it out either"
    );

    blocks.no_longer_waits(4, &waiting);
    for one in &burst {
        blocks.heard(4, one.clone());
    }
    assert!(
        !blocks.holds(4, &waiting),
        "it goes once it waits on nothing"
    );
}

/// R-290 (Q154, which retires #6007's timed-out ask): a held connection the chat stopped
/// waiting on is withdrawn from the registry, once: the first to say so is told it was an ask,
/// and anyone after it, or for another chat, is told it was not.
#[test]
fn a_held_connection_the_chat_stopped_waiting_on_is_withdrawn_once() {
    let blocks = Blocks::default();
    let waits = held(&seen(4, "waits.example.com"));
    let still = held(&seen(4, "still.example.com"));
    blocks.heard_waiting(4, waits.clone());
    blocks.heard_waiting(4, still.clone());

    assert!(
        blocks.stopped_waiting(5, &waits).is_none(),
        "another chat's"
    );
    assert!(blocks.holds(4, &waits));
    assert!(
        blocks.stopped_waiting(4, &waits).is_some(),
        "an ask until now"
    );
    assert!(!blocks.holds(4, &waits), "withdrawn");
    assert!(blocks.holds(4, &still), "the other still waits");
    assert!(blocks.stopped_waiting(4, &waits).is_none(), "once");
}

/// #7434: the proxy raises an ask on a thread of its own, and a raise starved until the ask is
/// already leaving is neither an echo yet (its block is not written) nor an ask the chat waits
/// on. It must not stay listed beside the block the ask leaves as.
#[test]
fn a_raise_landing_while_an_ask_leaves_does_not_stay_listed_beside_its_block() {
    let blocks = std::sync::Arc::new(Blocks::default());
    let block = held(&seen(4, "api.example.com"));
    blocks.heard_waiting(4, block.clone());
    blocks.held_live(4, &block, "api.example.com:443");
    let late = (std::sync::Arc::clone(&blocks), block.clone());
    *blocks
        .in_withdrawal
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(move || {
        // What `taskblocks::heard` does with a line of the proxy's raise.
        if !late.0.echoes(4, &late.1) {
            late.0.heard(4, late.1.clone());
        }
    }));

    assert!(
        blocks.stopped_waiting(4, &block).is_some(),
        "an ask until now"
    );

    assert!(
        !blocks.holds(4, &block),
        "its ask is withdrawn, late raise or none"
    );
    assert!(
        blocks.echoes(4, &block),
        "and its block's echo is still dropped"
    );
}

/// R-206 (Q253): a held connection's withdrawn ask names the call it was held under, so the
/// block loop counts the connections one call held once.
#[test]
fn a_withdrawn_held_connection_names_the_call_it_was_held_under() {
    let blocks = Blocks::default();
    blocks.called(&purlis_core::hookwire::ToolCall {
        chat: 4,
        tool_hook: "pretooluse".to_owned(),
        tool: Some("Bash".to_owned()),
        call: Some("toolu_1".to_owned()),
        args: Some("aa".to_owned()),
        decision: purlis_core::hookwire::Decision::Allow,
        rule: None,
        arm: None,
        hook_ms: 1,
        agent: None,
        at_ms: 0,
        skill: None,
    });
    for host in ["one.example.com", "two.example.com", "three.example.com"] {
        let block = held(&seen(4, host));
        blocks.heard_waiting(4, block.clone());
        blocks.held_live(4, &block, &format!("{host}:443"));
        let withdrawn = blocks.stopped_waiting(4, &block).expect("an ask until now");
        assert_eq!(withdrawn.call.as_deref(), Some("toolu_1"), "{host}");
        assert_eq!(withdrawn.args.as_deref(), Some("aa"), "{host}");
    }
}

/// #1903's rule on the registry (T1-09): a named refusal that follows the same refusal
/// unnamed replaces it, so the chat has one ask for it, never a second.
#[test]
fn a_named_held_refusal_replaces_the_same_refusal_unnamed() {
    let blocks = Blocks::default();
    let named = held(&seen(4, "api.example.com"));
    let unnamed = HeldBlock::unnamed_host(&named.operation, &named.kind);
    blocks.heard(4, unnamed.clone());
    blocks.heard(5, unnamed.clone());

    blocks.heard_waiting(4, named.clone());
    assert_eq!(blocks.every(), [(4, named), (5, unnamed)]);
}

/// What a [`Blocks`] said left its asks as blocks ([`Blocks::when_left`]): each chat, and the
/// block its ask left as.
type LeftAsBlocks = std::sync::Arc<std::sync::Mutex<Vec<(u32, LeftBlock)>>>;

fn telling_left(blocks: &Blocks) -> LeftAsBlocks {
    let left: LeftAsBlocks = std::sync::Arc::default();
    blocks.when_left({
        let left = std::sync::Arc::clone(&left);
        std::sync::Arc::new(move |chat, one: &LeftBlock| {
            left.lock().unwrap().push((chat, one.clone()));
        })
    });
    left
}

/// What left since this was last asked: each chat, block, the tool of the call it refused, who
/// reported it, and how its ask left.
fn taken_from(left: &LeftAsBlocks) -> Vec<(u32, HeldBlock, Option<String>, Reported, Leaving)> {
    std::mem::take(&mut *left.lock().unwrap())
        .into_iter()
        .map(|(chat, one)| (chat, one.block, one.refused.tool, one.reported, one.how))
        .collect()
}

/// Chat `chat`'s pre-tool line for a call of `tool`, by the harness's id `id`.
fn a_call(chat: u32, tool: &str, id: &str) -> purlis_core::hookwire::ToolCall {
    purlis_core::hookwire::ToolCall {
        chat,
        tool_hook: "pretooluse".to_owned(),
        tool: Some(tool.to_owned()),
        call: Some(id.to_owned()),
        args: None,
        decision: purlis_core::hookwire::Decision::Allow,
        rule: None,
        arm: None,
        hook_ms: 0,
        agent: None,
        at_ms: 0,
        skill: None,
    }
}

fn write_to(folder: &str) -> HeldBlock {
    HeldBlock {
        operation: "write".to_owned(),
        kind: "project-files".to_owned(),
        what: GrantWhat::Write,
        target: folder.to_owned(),
    }
}

/// T1-10, by T1-09's rule (Q154): a sandbox refusal held as an ask is a block once its ask
/// leaves by anything but an Allow (Keep blocked, a newer ask in its place, its chat's end),
/// once, and never while it is still an ask. An Allow writes none, and a quiet line read back,
/// which no ask lists, none either. Q254: only a block the chat's own looping made counts
/// toward the block loop, never one the person's Keep blocked or the chat's end wrote.
#[test]
fn a_held_refusal_is_one_block_once_its_ask_leaves_by_anything_but_an_allow() {
    let blocks = Blocks::default();
    let left = telling_left(&blocks);
    let taken = || taken_from(&left);
    let bash = || Some("Bash".to_owned());
    // The chat's call that each refusal below is of, by the harness's name.
    blocks.called(&a_call(4, "Bash", "c1"));

    // A write held as an ask is no block yet.
    let first = write_to("/p/records");
    blocks.heard(4, first.clone());
    assert!(taken().is_empty(), "an ask, and no block beside it");

    // A newer write of the same kind takes its Notice's place: the first left, one block.
    let second = write_to("/p/notes");
    blocks.heard(4, second.clone());
    assert_eq!(
        taken(),
        [(4, first, bash(), Reported::ByItsHook, Leaving::Replaced)]
    );
    // Heard again, the same ask stays, and is no block.
    blocks.heard(4, second.clone());
    assert!(taken().is_empty());

    // Keep blocked: the ask leaves as one block, once.
    assert!(blocks.kept_blocked(4, &second));
    assert!(!blocks.holds(4, &second));
    assert!(!blocks.kept_blocked(4, &second), "answered already");
    assert_eq!(
        taken(),
        [(4, second, bash(), Reported::ByItsHook, Leaving::KeptBlocked)]
    );

    // An Allow: the ask leaves as no block.
    let allowed = write_to("/p/allowed");
    blocks.heard(4, allowed.clone());
    blocks.answered(4, &allowed);
    assert!(taken().is_empty(), "allowed, so no block");

    // A quiet line read back is no ask, and its going is no block.
    let read_back = write_to("/p/read-back");
    blocks.heard_quietly(4, read_back.clone());
    blocks.heard(4, write_to("/p/after"));
    assert!(
        !taken().iter().any(|(_, block, ..)| *block == read_back),
        "a quiet line is never a block"
    );

    // A live held connection kept blocked is purlis's proxy's own word.
    let live = held(&seen(4, "api.example.com"));
    blocks.heard_waiting(4, live.clone());
    assert!(blocks.kept_blocked(4, &live));
    assert_eq!(
        taken(),
        [(4, live, bash(), Reported::ByTheProxy, Leaving::KeptBlocked)]
    );

    // The chat ends: what it was still asked about is a block each.
    let last = write_to("/p/last");
    blocks.heard(4, last.clone());
    taken();
    blocks.ended(4);
    assert_eq!(
        taken(),
        [(4, last, bash(), Reported::ByItsHook, Leaving::ChatEnded)]
    );
    blocks.ended(4);
    assert!(taken().is_empty(), "once");

    // Whether each counts toward the block loop (Q254).
    assert!(Leaving::Replaced.counts());
    assert!(Leaving::NextTurn.counts());
    assert!(!Leaving::KeptBlocked.counts(), "the person's answer");
    assert!(!Leaving::ChatEnded.counts(), "the chat's close");
}

/// Q254 (review finding 4): a block names the tool of the call it refused, kept as the refusal
/// is heard, never the tool of the chat's latest call as its ask leaves, whichever way it
/// leaves; and the harness's id for that call, which the block loop counts once (Q253).
#[test]
fn a_block_names_the_call_it_refused_not_the_chats_latest_call_as_its_ask_leaves() {
    let blocks = Blocks::default();
    let left = telling_left(&blocks);
    let refused_of = |block: &HeldBlock| {
        std::mem::take(&mut *left.lock().unwrap())
            .into_iter()
            .find(|(_, one)| one.block == *block)
            .map(|(_, one)| one.refused)
            .expect("it left as a block")
    };
    let of_bash = Refused {
        tool: Some("Bash".to_owned()),
        call: Some("c1".to_owned()),
    };

    // A newer ask in its place.
    blocks.called(&a_call(4, "Bash", "c1"));
    let first = write_to("/p/records");
    blocks.heard(4, first.clone());
    blocks.called(&a_call(4, "Read", "c2"));
    // Heard again under a later call, it keeps the call it was first heard of.
    blocks.heard(4, first.clone());
    blocks.called(&a_call(4, "Grep", "c3"));
    blocks.heard(4, write_to("/p/notes"));
    assert_eq!(refused_of(&first), of_bash);

    // Keep blocked.
    blocks.called(&a_call(5, "Bash", "c1"));
    let kept = write_to("/p/kept");
    blocks.heard(5, kept.clone());
    blocks.called(&a_call(5, "Read", "c2"));
    assert!(blocks.kept_blocked(5, &kept));
    assert_eq!(refused_of(&kept), of_bash);

    // Its chat's end.
    blocks.called(&a_call(6, "Bash", "c1"));
    let last = write_to("/p/last");
    blocks.heard(6, last.clone());
    blocks.called(&a_call(6, "Read", "c2"));
    blocks.ended(6);
    assert_eq!(refused_of(&last), of_bash);

    // The chat's next turn.
    blocks.called(&a_call(7, "Bash", "c1"));
    let late = write_to("/p/late");
    blocks.heard(7, late.clone());
    blocks.called(&a_call(7, "Read", "c2"));
    assert!(blocks.turn_began(7));
    assert_eq!(refused_of(&late), of_bash);
}

/// Q254 (review, the four items): an ask a chat's hook line raised after its call came back (a
/// write, a service or socket on this machine) is withdrawn as one block at the chat's next
/// turn after the one that raised it, on every harness: the chat has moved on without it, as a
/// held connection's chat does (Q240). Not a connection held now, which its own timeout or the
/// chat's next call ends, nor a quiet line no ask lists, nor another chat's ask.
#[test]
fn a_post_tool_ask_is_withdrawn_as_a_block_at_the_chats_next_turn() {
    let blocks = Blocks::default();
    let left = telling_left(&blocks);
    let taken = || taken_from(&left);
    blocks.called(&a_call(4, "Bash", "c1"));
    let write = write_to("/p/records");
    blocks.heard(4, write.clone());
    let service = HeldBlock {
        operation: "connect".to_owned(),
        kind: "local-service".to_owned(),
        what: GrantWhat::Port,
        target: "5432".to_owned(),
    };
    blocks.heard(4, service.clone());
    let live = held(&seen(4, "api.example.com"));
    blocks.heard_waiting(4, live.clone());
    // Of a kind of its own, so it takes no other's Notice.
    let read_back = HeldBlock {
        kind: "toolchain-cache".to_owned(),
        ..write_to("/p/cache")
    };
    blocks.heard_quietly(4, read_back.clone());
    let elsewhere = write_to("/p/elsewhere");
    blocks.heard(5, elsewhere.clone());
    assert!(taken().is_empty(), "asks, and no block beside them");

    assert!(blocks.turn_began(4));

    // By target: the folder's path sorts before the port.
    let mut withdrawn = taken();
    withdrawn.sort_by(|a, b| a.1.target.cmp(&b.1.target));
    let bash = || Some("Bash".to_owned());
    assert_eq!(
        withdrawn,
        [
            (
                4,
                write.clone(),
                bash(),
                Reported::ByItsHook,
                Leaving::NextTurn
            ),
            (
                4,
                service.clone(),
                bash(),
                Reported::ByItsHook,
                Leaving::NextTurn
            ),
        ]
    );
    assert!(!blocks.holds(4, &write), "withdrawn, so no ask is left");
    assert!(!blocks.holds(4, &service));
    assert!(blocks.holds(4, &live), "a held connection waits on its own");
    assert!(blocks.holds(4, &read_back), "a quiet line is no ask");
    assert!(
        blocks.holds(5, &elsewhere),
        "another chat's turn did not move"
    );

    // Once: the next turn has nothing of them left.
    assert!(!blocks.turn_began(4));
    assert!(taken().is_empty());
}

/// #1903 in the other order (T1-10): an unnamed line of a refusal heard while the same refusal,
/// named, is an ask is that ask's echo, so it is dropped, never a second ask beside it, and
/// never a second block once the named one is one.
#[test]
fn an_unnamed_refusal_heard_while_the_named_one_is_asked_is_its_echo() {
    let blocks = Blocks::default();
    let named = held(&seen(4, "api.example.com"));
    let unnamed = HeldBlock::unnamed_host(&named.operation, &named.kind);
    blocks.heard_waiting(4, named.clone());
    assert!(blocks.echoes(4, &unnamed), "the named one is asked");
    assert!(!blocks.echoes(5, &unnamed), "another chat's");
    let other = HeldBlock::unnamed_host("lookup", &named.kind);
    assert!(!blocks.echoes(4, &other), "another refusal");
}

/// #1709: a burst of held asks keeps each of them, past the hosts one Notice lists, up to as
/// many connections as one chat's proxy holds at once; past that the oldest goes first, so what
/// is held for one chat stays bounded.
#[test]
fn a_burst_of_held_asks_keeps_each_up_to_what_one_proxy_holds() {
    use purlis_core::sandbox::asks::MOST_HELD;
    let blocks = Blocks::default();
    let burst: Vec<HeldBlock> = (0..=MOST_HELD)
        .map(|at| held(&seen(4, &format!("h{at}.example.com"))))
        .collect();
    for one in &burst[..MOST_HELD] {
        blocks.heard_waiting(4, one.clone());
    }
    const { assert!(MOST_HELD > MOST_HOSTS_PER_BLOCK) };
    assert!(burst[..MOST_HELD].iter().all(|one| blocks.holds(4, one)));
    blocks.heard_waiting(4, burst[MOST_HELD].clone());
    assert!(!blocks.holds(4, &burst[0]), "the oldest went first");
    assert!(burst[1..].iter().all(|one| blocks.holds(4, one)));
    assert_eq!(blocks.every().len(), MOST_HELD);

    // Answered, or the chat ended: it waits on nothing any more.
    blocks.answered(4, &burst[1]);
    blocks.heard(4, burst[1].clone());
    blocks.ended(4);
    assert!(blocks.every().is_empty());
    blocks.heard(4, burst[2].clone());
    for one in &burst[3..=MOST_HOSTS_PER_BLOCK + 3] {
        blocks.heard(4, one.clone());
    }
    assert!(
        !blocks.holds(4, &burst[2]),
        "an ended chat's asks wait on nothing"
    );
}

/// What one chat's own Notice sends for its block (#1538): chat 4, its block's operation and
/// kind, and what Allow names.
fn one(
    blocks: &Blocks,
    chat: u32,
    (operation, kind): (&str, &str),
    target: &str,
) -> Result<HeldBlock, String> {
    shown_one(
        blocks,
        chat,
        &shown(operation, kind, GrantWhat::Host, target),
    )
}

fn shown(operation: &str, kind: &str, what: GrantWhat, target: &str) -> BlockShown {
    BlockShown {
        operation: operation.to_owned(),
        kind: kind.to_owned(),
        what,
        target: target.to_owned(),
    }
}

const CONNECT: (&str, &str) = ("connect", "host");

#[test]
fn one_chats_allow_is_refused_unless_it_is_held_on_the_block_its_notice_showed() {
    let blocks = Blocks::default();
    let npm = held(&seen(4, NPM));
    // Never blocked: nothing to answer.
    let never = one(&blocks, 4, CONNECT, NPM).expect_err("nothing held");
    assert!(never.starts_with("Nothing was allowed"), "{never}");
    blocks.heard(4, npm.clone());
    // As a grant matches it, whatever spelling the Notice showed.
    assert_eq!(
        one(&blocks, 4, CONNECT, "REGISTRY.npmjs.org.:443"),
        Ok(npm.clone())
    );
    // Another host, another chat, or another block of the same host is not what was shown.
    assert!(one(&blocks, 4, CONNECT, "api.example.com").is_err());
    assert!(one(&blocks, 5, CONNECT, NPM).is_err(), "another chat");
    assert!(
        one(&blocks, 4, ("connect", "proxy"), NPM).is_err(),
        "another kind"
    );
    assert!(
        shown_one(&blocks, 4, &shown("connect", "host", GrantWhat::Write, NPM)).is_err(),
        "another offer"
    );
    // Answered, it is held no longer: a second Allow for it answers nothing.
    blocks.answered(4, &npm);
    assert!(one(&blocks, 4, CONNECT, NPM).is_err(), "answered once");
}

#[test]
fn a_host_the_block_did_not_name_is_the_one_the_person_types_and_no_question_for_tasks_takes_it() {
    let blocks = Blocks::default();
    let unnamed = HeldBlock::unnamed_host("connect", "host");
    blocks.heard(4, unnamed.clone());
    // The person types the host on the chat's own Notice; the core judges it as any host.
    assert_eq!(
        one(&blocks, 4, CONNECT, "api.example.com"),
        Ok(unnamed.clone())
    );
    assert!(
        one(&blocks, 5, CONNECT, "api.example.com").is_err(),
        "another chat"
    );
    // A question for several tasks names one host for each: none matches an unnamed block.
    let reading = Reading {
        asker_of: &asker_of,
        holds: &|task, block| blocks.holds(task, block),
    };
    assert!(checked(1, &[seen(4, "api.example.com")], &reading).is_err());
    assert!(checked(1, &[seen(4, "")], &reading).is_err());
    // A block that names its host is never answered with another typed in its place.
    let named = Blocks::default();
    named.heard(4, held(&seen(4, NPM)));
    assert!(one(&named, 4, CONNECT, "api.example.com").is_err());
}

#[test]
fn three_tasks_blocked_on_one_host_are_each_allowed_on_their_own_by_one_answer() {
    let app = App::blocked(&[4, 5, 7]);
    let allowed = app
        .answer(
            1,
            &on_npm(&[4, 5, 7]),
            GrantLevel::Chat,
            &to_host(Level::Chat),
            &[],
        )
        .expect("allowed");
    assert_eq!(
        app.kept(),
        [4, 5, 7].map(|task| (task, NPM.to_owned(), "chat"))
    );
    assert_eq!(allowed.answered, [4, 5, 7]);
    assert!(
        allowed.said.starts_with(
            "Allowed for each of these 3 tasks on its own, not for the chat that asked them."
        ),
        "{}",
        allowed.said
    );
}

/// #2629: "Allow once" on a Notice listing several tasks is a one-chat Allow for each of
/// them, as "Allow for this chat" is: each task keeps it, each is audited by its own keep, and
/// none is only noted.
#[test]
fn allow_once_for_several_tasks_keeps_it_for_each_of_them() {
    let app = App::blocked(&[4, 5, 7]);
    let helper = What::Service("com.example.helper".to_owned());
    let allowed = app
        .answer(
            1,
            &on_npm(&[4, 5, 7]),
            GrantLevel::Once,
            &|_, _| Ok((helper.clone(), Level::Once)),
            &[],
        )
        .expect("allowed");
    assert_eq!(
        app.kept(),
        [4, 5, 7].map(|task| (task, "com.example.helper".to_owned(), "once"))
    );
    assert!(
        app.noted.borrow().is_empty(),
        "each audited by its own keep"
    );
    assert!(
        app.owed().is_empty(),
        "each owed its restart by its own keep"
    );
    assert_eq!(allowed.answered, [4, 5, 7]);
}

#[test]
fn an_answer_for_everyone_is_kept_once_and_audited_and_owed_for_every_listed_task() {
    let app = App::blocked(&[4, 5, 6]);
    let allowed = app
        .answer(
            1,
            &on_npm(&[4, 5, 6]),
            GrantLevel::You,
            &to_host(Level::You),
            &[],
        )
        .expect("allowed");
    assert_eq!(app.kept(), [(4, NPM.to_owned(), "you")], "one grant");
    assert_eq!(
        *app.noted.borrow(),
        [5, 6],
        "an audit line for each other task"
    );
    assert_eq!(app.owed(), [5, 6]);
    assert_eq!(allowed.answered, [4, 5, 6]);
    assert!(
        allowed
            .said
            .starts_with("Allowed for me on this machine. The 3 tasks restart"),
        "{}",
        allowed.said
    );
}

#[test]
fn an_answer_is_refused_whole_unless_every_task_is_held_on_the_block_it_showed() {
    // D-1508-9: sweep (5) was never blocked, or has moved on to another host.
    for app in [App::blocked(&[4, 6]), {
        let app = App::blocked(&[4, 6]);
        app.blocks.heard(5, held(&seen(5, "api.example.com")));
        app
    }] {
        let refused = app
            .answer(
                1,
                &on_npm(&[4, 5, 6]),
                GrantLevel::Chat,
                &to_host(Level::Chat),
                &[],
            )
            .expect_err("refused");
        assert!(refused.contains("chat 5 is not blocked"), "{refused}");
        assert!(app.kept().is_empty());
        assert!(app.owed().is_empty());
    }
    // Answered already: the same press again grants nothing.
    let app = App::blocked(&[4, 5]);
    app.blocks.answered(5, &held(&seen(5, NPM)));
    assert!(app.check(1, &on_npm(&[4, 5])).is_err());
}

#[test]
fn a_press_meant_for_one_task_never_grants_a_second() {
    // A task is answered only on a block the app holds for it, named as it holds it.
    let app = App::blocked(&[4]);
    assert!(
        app.check(1, &on_npm(&[4, 5])).is_err(),
        "sweep was not shown blocked"
    );
    let mixed = [seen(4, NPM), seen(5, "api.example.com")];
    let app = App::blocked(&[4, 5]);
    let refused = app.check(1, &mixed).expect_err("refused");
    assert!(refused.contains("not on one block"), "{refused}");
    // The same host spelled as a grant would match it is one block.
    let spelled = [seen(4, NPM), seen(5, "Registry.npmjs.org.:443")];
    assert_eq!(app.check(1, &spelled).expect("one block").0, [4, 5]);
}

#[test]
fn a_listed_chat_purlis_has_no_record_of_as_a_task_of_the_session_allows_nothing_for_any() {
    for tasks in [
        &[4, 8][..],
        &[1, 4][..],
        &[4, 2][..],
        &[4, 99][..],
        &[4, 4][..],
        &[][..],
    ] {
        let app = App::blocked(&[1, 2, 4, 8, 99]);
        let refused = app
            .answer(
                1,
                &on_npm(tasks),
                GrantLevel::Chat,
                &to_host(Level::Chat),
                &[],
            )
            .expect_err("refused");
        assert!(
            refused.starts_with("Nothing was answered"),
            "{tasks:?}: {refused}"
        );
        assert!(app.kept().is_empty(), "{tasks:?}");
        assert!(app.owed().is_empty(), "{tasks:?}");
    }
}

#[test]
fn a_task_that_cannot_be_allowed_allows_none_of_them() {
    let app = App::blocked(&[4, 5, 6]);
    let judge = |task: u32, _: &HeldBlock| {
        if task == 5 {
            Err("its folder is not on the allowlist".to_owned().into())
        } else {
            Ok((host(), Level::Chat))
        }
    };
    let refused = app
        .answer(1, &on_npm(&[4, 5, 6]), GrantLevel::Chat, &judge, &[])
        .expect_err("refused");
    assert_eq!(
        refused,
        "Nothing was allowed: for chat 5, its folder is not on the allowlist"
    );
    assert!(app.kept().is_empty());
}

#[test]
fn tasks_judged_to_different_grants_are_not_one_answer_for_everyone() {
    let app = App::blocked(&[4, 5]);
    let judge =
        |task: u32, _: &HeldBlock| Ok((What::Write(format!("/work/{task}").into()), Level::You));
    let refused = app
        .answer(1, &on_npm(&[4, 5]), GrantLevel::You, &judge, &[])
        .expect_err("refused");
    assert!(refused.contains("do not want the same thing"), "{refused}");
    assert!(app.kept().is_empty());
    assert!(app.owed().is_empty());
}

#[test]
fn a_keep_that_fails_part_way_answers_the_tasks_it_allowed_and_no_other() {
    let app = App::blocked(&[4, 5, 6]);
    let done = app
        .answer(
            1,
            &on_npm(&[4, 5, 6]),
            GrantLevel::Chat,
            &to_host(Level::Chat),
            &[6],
        )
        .expect("answered in part");
    assert_eq!(done.answered, [4, 5]);
    assert_eq!(
        done.said,
        "It was allowed for chat 4 and 5 only, and not for the rest: the event log is not open"
    );
    // Failing at the first allows nothing.
    let app = App::blocked(&[4, 5]);
    assert!(
        app.answer(
            1,
            &on_npm(&[4, 5]),
            GrantLevel::Chat,
            &to_host(Level::Chat),
            &[4]
        )
        .expect_err("refused")
        .starts_with("Nothing was allowed")
    );
}

/// V100-56: a task asking for another persona with no grant is held on its own record, and
/// "Allow for this chat" on its question covers that task alone: its session and its sibling,
/// running as the same persona, are still asked.
#[test]
fn allowing_a_tasks_dispatch_for_this_chat_allows_nothing_for_its_session_or_siblings() {
    use crate::dispatchgrants::{Asking, Ground, Requested, Store, Uncovered};
    let project = tempfile::tempdir().expect("a project");
    let locks = purlis_core::sandbox::policy::Locks::none();
    let ground = |at| Ground {
        root: project.path(),
        locks: &locks,
        is_open: &|_| true,
        sandboxed: &|_| true,
        audit: &|_, _| Ok(()),
        at,
    };
    let as_chat = |session: u32| Asking {
        session,
        id: Some(format!("chat-{session}")),
        name: format!("chat {session}"),
        persona: Some("steward".to_owned()),
        held: false,
        above: purlis_core::dispatchchain::Above::Known(Vec::new()),
        policy: None,
    };
    let store = Store::default();
    let ask = |session: u32| {
        store
            .request(
                &ground(100),
                as_chat(session),
                "devops",
                "Check the deploy.",
                Uncovered::AskThePerson,
            )
            .0
    };
    let Requested::NeedsGrant { pending } = ask(4) else {
        panic!("the task's dispatch is held for the person");
    };
    store
        .allow(&ground(101), pending, Level::Chat)
        .expect("allowed for the task");
    assert!(
        matches!(ask(4), Requested::Covered(_)),
        "the task is covered"
    );
    assert!(
        matches!(ask(1), Requested::NeedsGrant { .. }),
        "its session is asked"
    );
    assert!(
        matches!(ask(5), Requested::NeedsGrant { .. }),
        "its sibling is asked"
    );
}

/// #2657: the centralized Ask never allows the system's name lookup for the tasks it lists, at
/// any level: every task is judged as a Notice judges it, so nothing is kept and the answer
/// says why in one line.
#[test]
fn the_ask_never_allows_the_systems_name_lookup_for_its_tasks_at_any_level() {
    use purlis_core::sandbox::services::{
        NAME_LOOKUP_REFUSED, NAME_LOOKUP_SERVICES, NAME_LOOKUP_SOCKETS,
    };
    let project = tempfile::tempdir().expect("a project");
    let root = project.path();
    let machine = purlis_core::sandbox::Machine::this();
    let lookups = NAME_LOOKUP_SOCKETS
        .iter()
        .map(|path| (GrantWhat::Socket, "local-socket", *path))
        .chain(
            NAME_LOOKUP_SERVICES
                .iter()
                .map(|name| (GrantWhat::Service, "system-service", *name)),
        );
    for (what, kind, target) in lookups {
        let seen: Vec<SeenBlock> = [4, 5]
            .map(|task| SeenBlock {
                task,
                operation: "connect".to_owned(),
                kind: kind.to_owned(),
                what,
                target: target.to_owned(),
            })
            .to_vec();
        for level in [
            GrantLevel::Once,
            GrantLevel::Chat,
            GrantLevel::You,
            GrantLevel::Machine,
            GrantLevel::Project,
        ] {
            let app = App::default();
            for one in &seen {
                app.blocks.heard(one.task, held(one));
            }
            let judge = |task: u32, block: &HeldBlock| {
                crate::sandboxing::judged(
                    root,
                    &machine,
                    None,
                    task,
                    (block.what, &block.target, level),
                )
            };
            let refused = app
                .answer(1, &seen, level, &judge, &[])
                .expect_err("refused");
            if level == GrantLevel::Project {
                assert!(
                    refused.starts_with("Nothing was allowed: for chat 4, purlis will not"),
                    "{target} {level:?}: {refused}"
                );
            } else {
                assert_eq!(
                    refused,
                    format!("Nothing was allowed: for chat 4, {NAME_LOOKUP_REFUSED}"),
                    "{target} {level:?}"
                );
            }
            assert!(app.kept().is_empty());
        }
    }
}

// ---- real chats: these need a terminal ------------------------------------------------------

/// A session (steward 1), and `names` started as its tasks, on `chats`, each in its own folder
/// under `dir`.
fn started(chats: &crate::chats::Chats, dir: &std::path::Path, names: &[&str]) -> (u32, Vec<u32>) {
    use purlis_core::engine::Size;
    use purlis_core::reopen::{Chat, HandedFrom, Mode, Owed};
    let size = Size {
        columns: 80,
        rows: 24,
    };
    let plain = Chat {
        program: "/bin/sleep".to_owned(),
        args: vec!["5".to_owned()],
        name: "steward 1".to_owned(),
        cwd: Some(dir.to_path_buf()),
        ..Default::default()
    };
    let session = chats.start(&plain, size).expect("started");
    let tasks = names
        .iter()
        .map(|name| {
            let folder = dir.join(name);
            std::fs::create_dir_all(&folder).expect("a folder");
            let task = Chat {
                name: (*name).to_owned(),
                cwd: Some(folder),
                from: Some(HandedFrom {
                    id: None,
                    chat: session,
                    name: "steward 1".to_owned(),
                    workspace: purlis_core::active::Place::Workspace("alpha".to_owned()),
                    report: Owed::Due,
                    mode: Mode::Task,
                    depth: 1,
                    root: None,
                    above: None,
                    by_person: false,
                    long: false,
                    policy: None,
                }),
                ..plain.clone()
            };
            chats.start(&task, size).expect("started")
        })
        .collect();
    (session, tasks)
}

fn id_of(chats: &crate::chats::Chats, n: u32) -> String {
    chats
        .recorded_chat(n)
        .and_then(|chat| chat.identity.id)
        .expect("an id")
}

/// Needs a terminal. A session's own grant does not reach its tasks, those running and one
/// started after it; one made by this answer for a task reaches neither the session nor the
/// task's sibling (V100-57).
#[test]
fn a_grant_for_a_session_reaches_none_of_its_tasks_and_one_for_a_task_reaches_no_other_chat() {
    let dir = tempfile::tempdir().expect("a project");
    let chats = crate::chats::Chats::new();
    let (session, tasks) = started(&chats, dir.path(), &["talk"]);
    let talk = tasks[0];
    let other = What::Host(Host::parse("api.example.com").expect("a host"));
    chats
        .grant(session, other.clone(), 1, "told".to_owned())
        .expect("granted to the session");
    // A task started after the session's grant starts with none of it.
    let (_, later) = started(&chats, dir.path(), &["sweep"]);
    let sweep = later[0];
    assert!(!chats.holds(&id_of(&chats, talk), &other));
    assert!(!chats.holds(&id_of(&chats, sweep), &other));

    let block = seen(talk, NPM);
    chats.blocks().heard(talk, held(&block));
    allow_for_tasks(
        &plane_of(dir.path()),
        &purlis_core::sandbox::Machine::this(),
        &chats,
        (session, &[block], GrantLevel::Chat),
        &|_, _| Ok(()),
        (2, &|_| {}),
    )
    .expect("allowed");
    assert!(chats.holds(&id_of(&chats, talk), &host()));
    assert!(
        !chats.holds(&id_of(&chats, session), &host()),
        "not the session"
    );
    assert!(
        !chats.holds(&id_of(&chats, sweep), &host()),
        "not a sibling"
    );
    assert!(
        !chats.blocks().holds(talk, &held(&seen(talk, NPM))),
        "answered"
    );
    for chat in [sweep, talk, session] {
        chats.close(chat).ok();
    }
}

/// Needs a terminal. The command's own judging and keeping: a write for each task at "this
/// chat" is judged against that task's own folder, and a folder outside one task's allowlist
/// refuses the whole answer.
#[test]
fn a_write_for_this_chat_is_judged_against_each_tasks_own_folder() {
    let dir = tempfile::tempdir().expect("a project");
    let chats = crate::chats::Chats::new();
    let (session, tasks) = started(&chats, dir.path(), &["talk", "sweep"]);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).expect("a folder");
    let target = out.display().to_string();
    let seen: Vec<SeenBlock> = tasks
        .iter()
        .map(|task| SeenBlock {
            task: *task,
            operation: "write".to_owned(),
            kind: "project-files".to_owned(),
            what: GrantWhat::Write,
            target: target.clone(),
        })
        .collect();
    for one in &seen {
        chats.blocks().heard(one.task, held(one));
    }
    let audited = RefCell::new(Vec::new());
    let done = allow_for_tasks(
        &plane_of(dir.path()),
        &purlis_core::sandbox::Machine::this(),
        &chats,
        (session, &seen, GrantLevel::Chat),
        &|number, _| {
            audited.borrow_mut().push(number);
            Ok(())
        },
        (3, &|_| {}),
    )
    .expect("allowed");
    assert_eq!(done.answered, tasks);
    assert_eq!(
        *audited.borrow(),
        tasks.iter().map(|t| Some(*t)).collect::<Vec<_>>()
    );
    assert_eq!(chats.owed_restarts().len(), 2);
    for chat in tasks.iter().chain([&session]) {
        chats.close(*chat).ok();
    }
}

/// Needs a terminal. Keep blocked is checked as an Allow is, and lets the blocks go: each task's
/// ask leaves as one block of its own, which the person's answer wrote and the block loop does
/// not count (T1-10, Q254).
#[test]
fn keep_blocked_is_checked_against_the_held_blocks_and_lets_them_go() {
    let dir = tempfile::tempdir().expect("a project");
    let chats = crate::chats::Chats::new();
    let (session, tasks) = started(&chats, dir.path(), &["talk", "sweep"]);
    let left = telling_left(chats.blocks());
    let seen = on_npm(&tasks);
    assert!(
        keep_blocked(&chats, session, &seen, None, &|_, _| Ok(())).is_err(),
        "nothing held"
    );
    for one in &seen {
        chats.blocks().heard(one.task, held(one));
    }
    assert_eq!(
        keep_blocked(&chats, session, &seen, None, &|_, _| Ok(())).expect("kept"),
        tasks
    );
    let mut kept: Vec<(u32, HeldBlock, Leaving)> = taken_from(&left)
        .into_iter()
        .map(|(task, block, _, _, how)| (task, block, how))
        .collect();
    kept.sort_by_key(|(task, ..)| *task);
    assert_eq!(
        kept,
        seen.iter()
            .map(|one| (one.task, held(one), Leaving::KeptBlocked))
            .collect::<Vec<_>>(),
        "one block for each task kept blocked"
    );
    assert!(
        keep_blocked(&chats, session, &seen, None, &|_, _| Ok(())).is_err(),
        "answered once"
    );
    for chat in tasks.iter().chain([&session]) {
        chats.close(*chat).ok();
    }
}

/// #1927 (review): several tasks blocked on one socket, and the socket is no longer the one
/// their question drew. Nothing is kept, the refusal is known by its kind and not by its
/// words (which name the task), and each task's block is told again as it stands, so the
/// question does not keep a name no answer would keep.
#[test]
fn a_socket_that_changed_under_several_tasks_question_keeps_nothing_and_is_told_again() {
    let dir = tempfile::tempdir().expect("a project");
    let plane = plane_of(&dir.path().canonicalize().expect("real"));
    let chats = crate::chats::Chats::new();
    let socket = |task: u32| SeenBlock {
        task,
        operation: "connect".to_owned(),
        kind: "local-socket".to_owned(),
        what: GrantWhat::Socket,
        target: "/purlis-test-nowhere/docker.sock".to_owned(),
    };
    let seen = [socket(4), socket(5)];
    for one in &seen {
        chats.blocks().heard(one.task, held(one));
    }
    let kept = RefCell::new(0);
    let told = RefCell::new(Vec::new());
    let refused = allowed_or_told_again(
        &plane,
        &chats,
        &Reading {
            asker_of: &asker_of,
            holds: &|task, block| chats.blocks().holds(task, block),
        },
        (1, &seen, GrantLevel::You),
        Doing {
            judge: &|_, _| Err(crate::sandboxing::NotJudged::SocketChanged),
            keep: &mut |_, _, _| {
                *kept.borrow_mut() += 1;
                Ok(())
            },
            note: &|_, _, _| Ok(()),
            owe: &|_, _, _| {},
        },
        &|block| told.borrow_mut().push(block.session),
    )
    .expect_err("nothing is allowed");
    assert!(
        refused.contains("Nothing was allowed: for chat 4,")
            && refused.contains(crate::sandboxing::SOCKET_CHANGED),
        "{refused}"
    );
    assert_eq!(*kept.borrow(), 0);
    assert_eq!(*told.borrow(), [4, 5], "each task's block is told again");
    for one in &seen {
        assert!(
            !chats.blocks().holds(one.task, &held(one)),
            "no task is held on the socket as it was drawn"
        );
    }
    // Any other refusal tells nothing again: the question stands as it was.
    for one in &seen {
        chats.blocks().heard(one.task, held(one));
    }
    told.borrow_mut().clear();
    allowed_or_told_again(
        &plane,
        &chats,
        &Reading {
            asker_of: &asker_of,
            holds: &|task, block| chats.blocks().holds(task, block),
        },
        (1, &seen, GrantLevel::You),
        Doing {
            judge: &|_, _| Err("Policy forbids it.".to_owned().into()),
            keep: &mut |_, _, _| Ok(()),
            note: &|_, _, _| Ok(()),
            owe: &|_, _, _| {},
        },
        &|block| told.borrow_mut().push(block.session),
    )
    .expect_err("refused");
    assert!(told.borrow().is_empty());
    assert!(chats.blocks().holds(4, &held(&seen[0])));
}

/// Needs a terminal. #2629: "Allow once" on a Notice listing two tasks blocked on one
/// service gives each task the grant for its next run, audits it for each, and owes each the
/// restart that takes it; the session that asked holds none of it.
#[test]
fn allow_once_on_a_notice_listing_two_tasks_gives_each_of_them_the_grant() {
    let dir = tempfile::tempdir().expect("a project");
    let chats = crate::chats::Chats::new();
    let (session, tasks) = started(&chats, dir.path(), &["talk", "sweep"]);
    let seen: Vec<SeenBlock> = tasks
        .iter()
        .map(|task| SeenBlock {
            task: *task,
            operation: "lookup".to_owned(),
            kind: "system-service".to_owned(),
            what: GrantWhat::Service,
            target: "com.example.helper".to_owned(),
        })
        .collect();
    for one in &seen {
        chats.blocks().heard(one.task, held(one));
    }
    let audited = RefCell::new(Vec::new());
    let done = allow_for_tasks(
        &plane_of(dir.path()),
        &purlis_core::sandbox::Machine::this(),
        &chats,
        (session, &seen, GrantLevel::Once),
        &|number, made| {
            audited
                .borrow_mut()
                .push((number, made.level.word(), made.granted));
            Ok(())
        },
        (4, &|_| {}),
    )
    .expect("allowed");
    assert_eq!(done.answered, tasks);
    let helper = What::Service("com.example.helper".to_owned());
    for task in &tasks {
        assert!(chats.holds(&id_of(&chats, *task), &helper), "task {task}");
    }
    assert!(
        !chats.holds(&id_of(&chats, session), &helper),
        "not the session"
    );
    assert_eq!(
        *audited.borrow(),
        tasks
            .iter()
            .map(|task| (Some(*task), "once", true))
            .collect::<Vec<_>>()
    );
    let mut owed = chats.owed_restarts();
    owed.sort_unstable();
    assert_eq!(owed, tasks);
    for chat in tasks.iter().chain([&session]) {
        chats.close(*chat).ok();
    }
}

/// #8904: a task is waiting on the person over a block's Notice only while an ask for that
/// block is open: never for a block no ask was raised for, nor one only read back.
#[test]
fn a_chat_waits_on_a_block_s_notice_only_while_its_ask_is_open() {
    let blocks = Blocks::default();
    let write = HeldBlock {
        operation: "write".to_owned(),
        kind: "home".to_owned(),
        what: GrantWhat::Write,
        target: "/Users/dev/a".to_owned(),
    };
    // A block no answer names went up at once (a denial, a policy's no): no ask in the Inbox.
    blocks.raised(4, 1);
    assert!(
        !blocks.waits_on_a_notice(4, 1, true),
        "no ask is open for it"
    );
    // Only read back: held quietly, listed by no ask.
    blocks.heard_quietly(4, write.clone());
    assert!(
        !blocks.waits_on_a_notice(4, 1, true),
        "a quiet line asks nothing"
    );
    // Its ask is open now: the chat waits on the person.
    blocks.heard(4, write.clone());
    blocks.raised(4, 1);
    assert!(blocks.waits_on_a_notice(4, 1, true));
    // Its ask leaves as a block at the next turn: nothing to wait on any more.
    assert!(blocks.turn_began(4));
    blocks.raised(4, 1);
    assert!(
        !blocks.waits_on_a_notice(4, 1, true),
        "its ask has gone, whatever the turn count says"
    );
}

/// #8904, round 2: a call the chat makes in the turn its Notice went up in, its own or a
/// helper's, leaves the person's ask standing: a retried command, a read, a dispatch note.
/// Only a new turn moves it on ([`Blocks::turn_began`]).
#[test]
fn a_call_in_the_turn_a_block_s_notice_went_up_in_leaves_the_chat_waiting_on_it() {
    let blocks = Blocks::default();
    let block = write_to("/Users/dev/a");
    blocks.heard(4, block.clone());
    blocks.raised(4, 0);
    assert!(blocks.waits_on_a_notice(4, 0, true));

    blocks.called(&a_call(4, "Bash", "toolu_9"));
    let mut helpers = a_call(4, "Read", "toolu_10");
    helpers.agent = Some("helper-1".to_owned());
    blocks.called(&helpers);

    assert!(
        blocks.waits_on_a_notice(4, 0, true),
        "a call in the same turn is no answer to the Notice"
    );
    assert!(blocks.holds(4, &block), "the ask stays for the person");
}

/// #8904: a read-back that shares the Notice of a chat's ask takes the ask's place with its
/// quiet line, which asks nothing, and the chat no longer waits on the person for it.
#[test]
fn a_read_back_that_takes_the_place_of_an_ask_ends_the_wait_on_its_notice() {
    let blocks = Blocks::default();
    blocks.heard(4, write_to("/Users/dev/a"));
    blocks.raised(4, 0);
    assert!(blocks.waits_on_a_notice(4, 0, true));

    blocks.heard_quietly(4, write_to("/Users/dev/b"));

    assert!(
        !blocks.waits_on_a_notice(4, 0, true),
        "the quiet line took the ask's place"
    );
}
