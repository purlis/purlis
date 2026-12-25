// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const GIB: u64 = 1024 * MIB;

fn chat(chat: u32) -> Owner {
    Owner { house: 1, chat }
}

/// The program of the chat whose wrap is `pid`, as [`process`] says it started.
fn led(chat_: u32, pid: u32) -> (Owner, Leader) {
    let started = u64::from(pid);
    (chat(chat_), Leader { pid, started })
}

fn process(pid: u32, parent: u32, name: &str, bytes: u64) -> Process {
    Process {
        pid,
        parent,
        started: u64::from(pid),
        name: name.to_owned(),
        bytes,
        shares: false,
    }
}

/// A sandboxed chat whose wrap is `pid`: the wrap, its harness, a shell, cargo, and one rustc
/// for each of `rustcs`.
fn wrapped(pid: u32, rustcs: &[u64]) -> Vec<Process> {
    let mut all = vec![
        process(pid, 1, "purlis", 10 * MIB),
        process(pid + 1, pid, "claude", 300 * MIB),
        process(pid + 2, pid + 1, "bash", 2 * MIB),
        process(pid + 3, pid + 2, "cargo", 100 * MIB),
    ];
    for (at, bytes) in (pid + 4..).zip(rustcs) {
        all.push(process(at, pid + 3, "rustc", *bytes));
    }
    all
}

/// The runner of #10429: 44 GB and no swap, `used` of it in use.
fn at(used: u64) -> Memory {
    Memory {
        limit: 44 * GIB,
        used,
    }
}

#[test]
fn a_chat_far_past_its_share_is_left_alone_while_there_is_memory() {
    let mut all = wrapped(100, &[12 * GIB]);
    all.extend(wrapped(200, &[GIB]));
    let chats = [led(1, 100), led(2, 200)];
    assert_eq!(over(at(30 * GIB), &chats, 0, &all), None);
}

#[test]
fn on_a_short_runner_the_largest_process_of_the_chat_furthest_over_is_ended() {
    let mut all = wrapped(100, &[9 * GIB, 12 * GIB, 3 * GIB]);
    all.extend(wrapped(200, &[14 * GIB]));
    all.extend(wrapped(300, &[GIB]));
    let chats = [led(1, 100), led(2, 200), led(3, 300)];
    let ended = over(at(41 * GIB), &chats, 0, &all).expect("one is ended");
    assert_eq!(ended.owner, chat(1));
    assert_eq!((ended.process.pid, ended.process.bytes), (105, 12 * GIB));
    // 24 GiB of rustc, and the 412 MiB of its wrap, harness, shell and cargo.
    assert_eq!(ended.chat, 24 * GIB + 412 * MIB);
    // A third of 44 GiB less the 4 GiB kept free.
    assert_eq!(ended.share, 40 * GIB / 3);
}

#[test]
fn a_chat_within_its_share_is_never_touched_even_with_the_largest_process() {
    // Chat 2 holds the runner's largest process, and is within its 20 GiB. Chat 1 is not.
    let mut all = wrapped(100, &[8 * GIB; 3]);
    all.extend(wrapped(200, &[15 * GIB]));
    let chats = [led(1, 100), led(2, 200)];
    let ended = over(at(43 * GIB), &chats, 0, &all).expect("one is ended");
    assert_eq!(ended.owner, chat(1));
}

#[test]
fn with_every_chat_within_its_share_nothing_is_ended_however_short_the_runner() {
    // The rest is held by what is no chat's: the host, or a browser.
    let mut all = wrapped(100, &[10 * GIB]);
    all.extend(wrapped(200, &[10 * GIB]));
    all.push(process(900, 1, "chrome", 20 * GIB));
    let chats = [led(1, 100), led(2, 200)];
    assert_eq!(over(at(44 * GIB), &chats, 0, &all), None);
}

#[test]
fn a_chat_exactly_at_its_share_is_within_it() {
    let share = at(0).share(1);
    let all = wrapped(100, &[share - 412 * MIB]);
    assert_eq!(over(at(44 * GIB), &[led(1, 100)], 0, &all), None);
}

#[test]
fn neither_the_wrap_nor_the_harness_is_ended_though_it_is_the_largest() {
    let mut all = wrapped(100, &[2 * GIB]);
    all[1].bytes = 41 * GIB;
    let ended = over(at(44 * GIB), &[led(1, 100)], 0, &all).expect("one is ended");
    assert_eq!(ended.process.name, "rustc");

    // With nothing but its harness, nothing of it is ended.
    all.truncate(2);
    assert_eq!(over(at(44 * GIB), &[led(1, 100)], 0, &all), None);
}

#[test]
fn a_harness_with_no_wrap_round_it_is_not_ended_and_its_commands_are() {
    let all = [
        process(100, 1, "codex", 20 * GIB),
        process(101, 100, "node", 22 * GIB),
    ];
    let ended = over(at(43 * GIB), &[led(1, 100)], 0, &all).expect("one is ended");
    assert_eq!(ended.process.pid, 101);
}

#[test]
fn a_small_runner_keeps_less_free_and_a_large_one_no_more_than_four_gib() {
    assert_eq!(reserve(4 * GIB), 4 * GIB / 10);
    assert_eq!(reserve(44 * GIB), 4 * GIB);
    assert_eq!(reserve(GIB), 256 * MIB);
    // Never more than half of a tiny one.
    assert_eq!(reserve(256 * MIB), 128 * MIB);
}

#[test]
fn a_chat_whose_program_has_gone_has_no_share_nor_one_whose_number_another_has() {
    let mut all = wrapped(100, &[15 * GIB]);
    all.extend(wrapped(200, &[GIB]));
    // Chat 3's program has gone, and chat 4's number is another program's, with a build of its own.
    all.extend(wrapped(400, &[38 * GIB]));
    let mut fourth = led(4, 400);
    fourth.1.started = 7;
    let chats = [led(1, 100), led(2, 200), led(3, 300), fourth];
    assert_eq!(over(at(42 * GIB), &chats, 0, &all), None);
}

#[test]
fn where_the_furthest_over_has_nothing_to_end_the_next_over_its_share_has() {
    // Chat 1 is all harness.
    let mut all = wrapped(100, &[]);
    all.truncate(2);
    all[1].bytes = 25 * GIB;
    all.extend(wrapped(200, &[21 * GIB]));
    let chats = [led(1, 100), led(2, 200)];
    let ended = over(at(43 * GIB), &chats, 0, &all).expect("one is ended");
    assert_eq!(
        (ended.owner, ended.process.name),
        (chat(2), "rustc".to_owned())
    );
}
