// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every named limit on a runner's path has a group** (#4288, spec #4275): whether the right
//! value depends on the person's setup, and so is a pool's limit, or protects a boundary, or is
//! purlis's own tuning. So a new number has an obvious home, and nobody has to sort it twice.
//!
//! The scan reads numeric `const`s outside test code in [`TREES`]. It can't see a bare literal
//! such as `from_secs(10)` used inline, or a limit outside those files. The list goes both ways:
//! an entry whose const has gone fails too.

use std::path::{Path, PathBuf};

use Group::{AlreadyALimit, Candidate, Fixed, Internal, PoolLimit, Security};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    /// A default in `purlis_core::poollimits`.
    PoolLimit,
    /// A bound on a pool setting that was a limit before that list.
    AlreadyALimit,
    /// In `purlis_session_protocol::fixedlimits`, or the top of what a limit can be.
    Fixed,
    /// Protects a boundary: never raised.
    Security,
    /// purlis's own tuning, or what a format or tool holds.
    Internal,
    /// Could be a pool limit: for the person to rule on (#4288).
    Candidate,
}

const TREES: &[&str] = &[
    "crates/purlis-core/src/runnerlink.rs",
    "crates/purlis-core/src/dockerpool.rs",
    "crates/purlis-core/src/dockerpool",
    "crates/purlis-core/src/clusterpool.rs",
    "crates/purlis-core/src/clusterpool",
    "crates/purlis-core/src/driver.rs",
    "crates/purlis-core/src/driver",
    "crates/purlis-core/src/runners.rs",
    "crates/purlis-core/src/forge/forwarding.rs",
    "crates/purlis-core/src/poolcode.rs",
    "crates/purlis-core/src/pools.rs",
    "crates/purlis-core/src/boundedrun.rs",
    "crates/purlis-core/src/profilestore/onrunner.rs",
    "crates/purlis-core/src/profilestore/sign_in",
    "crates/purlis-core/src/runnertaint.rs",
    "app/src-tauri/src/hostedsessions.rs",
    "app/src-tauri/src/hostedsessions/pooltrust.rs",
    "app/src-tauri/src/runnerlinks.rs",
    "app/src-tauri/src/poolprofiles.rs",
    "app/src-tauri/src/runnercode.rs",
    "app/src-tauri/src/routedsessions.rs",
    "app/src-tauri/src/forgeroute/forwarded.rs",
    "crates/session-protocol/src/code.rs",
    "crates/session-protocol/src/forge.rs",
    "crates/session-protocol/src/link.rs",
    "crates/session-protocol/src/session.rs",
    "crates/host/src/reach.rs",
    "crates/host/src/relay.rs",
    "crates/host/src/code.rs",
    "crates/host/src/code",
    "crates/host/src/makingroom.rs",
    "crates/purlis-core/src/codelink.rs",
    "crates/purlis-core/src/codelink",
];

/// Every one: its file, its name, its group, and why.
const SORTED: &[(&str, &str, Group, &str)] = &[
    (
        "crates/host/src/makingroom.rs",
        "MAKING_ROOM_WITHIN",
        Internal,
        "how purlis waits or looks: how long a send or a start waits for room on a runner's disk, inside the half minute a desktop waits for each (#10752)",
    ),
    (
        "crates/host/src/makingroom.rs",
        "LOOKS_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_HOLDERS",
        Internal,
        "how many holders of a full disk a refusal names, the largest first (#10752)",
    ),
    (
        "app/src-tauri/src/routedsessions.rs",
        "FETCH_BACK_AT_MOST_EVERY",
        Internal,
        "how purlis waits or looks: the gap between the fetches the window's focus asks for",
    ),
    (
        "app/src-tauri/src/routedsessions.rs",
        "COMMITS_FETCHED_AT_MOST_EVERY",
        Internal,
        "how purlis waits or looks: the gap between the fetches a pool's commits ask for, the last of them always fetched (#9796)",
    ),
    (
        "crates/host/src/code.rs",
        "TRANSFER_WITHIN",
        Security,
        "how long a send that names no bounds of its own holds a runner's transfer; a pool's codeSendTime is given with each send (1.65), up to LONGEST_TRANSFER_SECS",
    ),
    (
        "crates/host/src/code/partials.rs",
        "KEPT_FOR",
        Internal,
        "how long a runner keeps a cut-off send's bytes after its last one: all of them can be sent again (#9353)",
    ),
    (
        "crates/host/src/code/partials.rs",
        "SWEPT_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/host/src/code/partials.rs",
        "MOST_OF_A_REPOSITORY",
        Security,
        "bounds what a peer can make a runner's disk hold of one repository: two partial sends, each held to the send's own size limit",
    ),
    (
        "crates/purlis-core/src/codelink/kept.rs",
        "KEPT_FOR",
        Internal,
        "how long the desktop keeps a send's bundle: all of it can be made again (#9356)",
    ),
    (
        "crates/purlis-core/src/codelink/kept.rs",
        "MOST_BYTES",
        Internal,
        "what the desktop's kept bundles take on disk, the oldest going first (#9356)",
    ),
    (
        "crates/purlis-core/src/codelink.rs",
        "BASES_NAMED",
        Internal,
        "how many commits a sentence names: the refusal carries every one",
    ),
    (
        "crates/purlis-core/src/codelink.rs",
        "ORIGIN_MOST",
        Security,
        "bounds what a peer can make a runner hold: the longest origin URL a clone is named or given with (#3985)",
    ),
    (
        "crates/purlis-core/src/codelink.rs",
        "SNAPSHOT_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/codelink.rs",
        "ATTR_SOURCE_SINCE",
        Internal,
        "what the format or a tool holds: the first git with --attr-source",
    ),
    (
        "crates/purlis-core/src/codelink/moving.rs",
        "MOST_NOTED",
        Internal,
        "how many branch tips one send notes as a fetch's base: past it, a fetch back only carries more (#9793)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_SHALLOW",
        Security,
        "how many commits one send may have a runner record as cut: each is a line the host writes into a repository's shallow file (#9929)",
    ),
    (
        "crates/purlis-core/src/codelink/seed.rs",
        "SEEDS_SINCE",
        Security,
        "the first git a seed runs with: an older one may fetch lazily, running what the predecessor's config names",
    ),
    (
        "crates/host/src/code.rs",
        "PROGRESS_EVERY",
        Internal,
        "how purlis waits or looks: how often a forge fetch's progress is pushed to the window, and at once where its phase changes",
    ),
    (
        "crates/purlis-core/src/codelink/quarantine.rs",
        "KEPT_UNUSED",
        Internal,
        "purlis's own tuning: how long a quarantine repository no fetch has used is kept before the host's start removes it (D6 End and repair)",
    ),
    (
        "crates/purlis-core/src/codelink/quarantine.rs",
        "WATCHED_EVERY",
        Internal,
        "how purlis waits or looks: how often a running forge fetch is checked for its bytes, its time and a drop",
    ),
    (
        "crates/purlis-core/src/codelink/quarantine.rs",
        "MOST_NEW_FILES",
        Security,
        "bounds what a forge can make a runner's host write and look at: the most files one fetch may add under a repository's objects",
    ),
    (
        "crates/purlis-core/src/codelink/quarantine.rs",
        "FILE_CHARGE",
        Internal,
        "what a disk gives a file however few bytes it holds: the least each file a fetch writes is counted as against its bytes",
    ),
    (
        "crates/purlis-core/src/codelink/quarantine.rs",
        "MOST_PARTS",
        Security,
        "bounds what a window's address can make a runner's host name and make: the most parts of a repository's path",
    ),
    (
        "crates/purlis-core/src/codelink/choice.rs",
        "MIB",
        Internal,
        "what a format or tool holds: the bytes of a MiB, to read a floor given in MiB (#9364)",
    ),
    (
        "crates/purlis-core/src/codelink/wants.rs",
        "PROOF_WITHIN",
        Internal,
        "how purlis waits or looks: how long git may take to read one want's history whole in the desktop's own clone (#9363)",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_REPOS",
        Security,
        "bounds what a task's files make a runner's check walk or hold; past it the list is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_FOLDERS",
        Security,
        "bounds what a task's files make a runner's check walk or hold; past it the list is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_STASHES",
        Security,
        "bounds what a task's files make a runner's check walk or hold; past it the list is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_NAMED_OUTSIDE",
        Internal,
        "how many files a sentence names: the rest are counted",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_DEPTH",
        Security,
        "keeps the folders a walk holds open far under a process's limit, however deep a task nests them; deeper ones are said, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_SAID_OUTSIDE",
        Internal,
        "how many sentences a runner gives: the rest are counted",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "CHANGED_WITHIN",
        Internal,
        "what the system's clock holds: how coarsely a file system stamps a change",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "LOOK_WITHIN",
        Internal,
        "how long a fresh runner's check runs before it stops and keeps the runner: measured on CI (2026-11-05), a bound that fails closed",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_IMAGE_FOLDERS",
        Security,
        "bounds the one look through a runner's image for where its user may write; past it the look is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_OWN_FILES",
        Security,
        "bounds what a runner keeps to look at again; past it what it found is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/codelink/held.rs",
        "MOST_CHANGED",
        Security,
        "bounds what a task's files make a runner's check walk or hold; past it the list is not whole, which keeps the runner",
    ),
    (
        "crates/purlis-core/src/runnertaint.rs",
        "WITHDRAWN_WITHIN",
        Security,
        "how long after a lost start its runner's mark may still be withdrawn; past it the mark stays (#10845)",
    ),
    (
        "app/src-tauri/src/hostedsessions/pooltrust.rs",
        "ASKED_AGAIN_AFTER",
        Internal,
        "how purlis waits or looks: the gaps between two asks of what a lost start did (#10845)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "LINK_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "ANSWER_WITHIN",
        PoolLimit,
        "the wait on this machine's own host: answerWait's default (poollimits::ANSWER_WAIT, #4470)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_CLOSE_WAITS_AT_MOST",
        Internal,
        "how long the window's thread waits for a close's answer, whose rest is heard off it (#6227)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_PROBE_LOOKS_EVERY",
        Internal,
        "how often a forge check's wait looks whether the person cancelled it (#8288)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_PROBE_RUNS_AT_MOST",
        Internal,
        "how long a forge check runs before it is stopped as not finished: its two calls take seconds (#8288)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "BUILD_SLOTS_WITHIN",
        Internal,
        "how long the window waits for the host to say who holds the build slots (#9561)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "DISK_HELD_WITHIN",
        Internal,
        "how purlis waits or looks: how long its background look at a pool's disk waits for the runner to say what it knows of it (#10756)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_BUSY_RUNNER_HAS",
        Internal,
        "derived: outlasts the 3 minutes a runner gives a program to start, whatever its size; \
         the pool's answerWait is the person's, and rules where it is longer (#10245)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "LETS_GO_WITHIN",
        Internal,
        "derived: outlasts the 20 seconds a runner waits for its own look at the disk and the 5 it \
         gives a closed program to end, beside the pool's answerWait (#10328)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "LOOKS_FOR_A_CANCEL_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "UNTIL_THE_HOST_SAYS",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "app/src-tauri/src/forgeroute/forwarded.rs",
        "MOST_ROUTES_PER_RUNNER",
        Security,
        "bounds what a runner can make this machine hold: each route holds two listeners, a \
         folder and a relay (#8734)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_HELD_FRAME_BYTES",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_HELD_FRAME_HEIGHT",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_REPLY_IS_AT_MOST",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "A_PROMPT_IS_SAID_WITHIN",
        Internal,
        "purlis's own tuning: it keeps the questions of a prompt within the time a phone is \
         answered in, and no runner is asked them (#10601)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_UNCLAIMED_ENDS",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_STARTS_KEPT",
        Internal,
        "purlis's own tuning: a backstop, as MOST_UNCLAIMED_ENDS is",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_EARLY_VIEW_ENDS",
        Internal,
        "purlis's own tuning: a backstop, as MOST_UNCLAIMED_ENDS is (#8535); a relay passes on \
         only the ends of views this window attached, so it guards no boundary",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MIB",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "NAMED_AGAIN_AFTER",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "LOOK_FOR_A_NEW_HOST_EVERY",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/poolprofiles.rs",
        "LEFT_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/poolprofiles.rs",
        "MOST_STOPPED_KEPT",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/poolprofiles.rs",
        "STEP_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "MOST_HELD_PAGES",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/driver/docker.rs",
        "CHECK_WITHIN",
        Internal,
        "how long the check before a link to a Docker runner is waited for",
    ),
    (
        "crates/purlis-core/src/driver/ssh_host.rs",
        "SERVES_WITHIN",
        Internal,
        "how long a machine's service manager may take to start the host, or to stop it with its chats (#10266)",
    ),
    (
        "crates/purlis-core/src/driver/ssh_host.rs",
        "STOPPED_WITHIN",
        Internal,
        "how long a machine is waited for when asked if a version of the host has stopped (#10269)",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "FIRST_LINK_WITHIN",
        Internal,
        "derived: outlasts the check's and the link protocol's own deadlines",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "KEPT_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "A_SIGN_IN_ENDS_WITHIN",
        Internal,
        "how long ending a sign-in over the link waits for the runner to say it ended",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "HEARD_AFTER",
        Internal,
        "purlis's own tuning: a margin past a sign-in's own deadlines, so the thread that asked \
         hears its verdict (the pool's answer wait among them) and not a LATE of its own (#8494)",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "ALL_KEPT_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "app/src-tauri/src/runnerlinks.rs",
        "SECONDS_KEPT_PER_MIB",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/host/src/reach.rs",
        "REACHED_WITHIN",
        Fixed,
        "fixedlimits::STOP_WAIT",
    ),
    (
        "crates/host/src/reach.rs",
        "TRIED_AGAIN_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/host/src/reach.rs",
        "MOST_KEPT_BYTES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/host/src/relay.rs",
        "MOST_PUSHED_QUEUED",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/host/src/relay.rs",
        "LATE_START_TRIES",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/host/src/relay.rs",
        "PARKED_FOR",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/host/src/relay.rs",
        "MOST_NOTES_KEPT",
        Internal,
        "purlis's own tuning: a backstop on the notes this machine's own window sends (#3380); \
         nothing a runner or a peer says reaches it, so it guards no boundary",
    ),
    (
        "crates/purlis-core/src/boundedrun.rs",
        "SAID_AT_LEAST",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/boundedrun.rs",
        "LOOKED_AT_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MOST_AHEAD",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MOST_VALUE",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "ROLL_MOST_AHEAD",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "CAPABILITIES_MOST_AHEAD",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/poolcode.rs",
        "VERSION",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/poolcode.rs",
        "AT_MOST",
        Internal,
        "the most purlis reads or writes of its own file of each pool's code settings (#9342)",
    ),
    (
        "crates/purlis-core/src/poolcode.rs",
        "FORGE_FLOOR_MIB",
        Internal,
        "the default of pool-code.json's forgeFloor, a value with a measured record and no control (D4.0, #9361)",
    ),
    (
        "crates/purlis-core/src/poolcode.rs",
        "FORGE_MARGIN_TIMES",
        Internal,
        "the default of pool-code.json's forgeMargin, a value with a measured record and no control (D4.0, #9361)",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "ORPHAN_AFTER",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "SKEW",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "app/src-tauri/src/runnercode.rs",
        "PROGRAMS_END_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MOST_PRINTED",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MOST_SAID",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "CLAIM_WRITES",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MINT_READS",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool.rs",
        "MOST_CLAIM_REPOS",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/clusterpool/idle.rs",
        "PARKED_FOR",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool/waiting.rs",
        "READ_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/clusterpool/waiting.rs",
        "REFUSED_FOR",
        Internal,
        "how purlis waits or looks: past the operator's own second look at a refusal",
    ),
    (
        "crates/purlis-core/src/clusterpool/waiting.rs",
        "MOST_REPEATED",
        Internal,
        "how much of the cluster's words a refusal repeats",
    ),
    (
        "crates/purlis-core/src/clusterpool/waiting.rs",
        "MOST_REFUSAL",
        Internal,
        "how much of the operator's refusal is repeated: room for every label it names (#11092)",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "CARRIED_WITHIN",
        Candidate,
        "depends on the setup: for the person",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "PIN_SAID_FOR",
        Security,
        "how long the pin check's docker info stands for the daemon in the container check (#7862)",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "CONVERSATIONS_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "MOST_NAME",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "FLAG_NOT_KNOWN",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "PULL_WITHIN",
        Candidate,
        "depends on the setup: the person's link and the image's size (#8489)",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "CLEARED_WITHIN",
        Internal,
        "a clearing cut short is settled by the next",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "ENDS_WITHIN",
        Internal,
        "what a desktop waits for a clearing that ends itself",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "STOPS_WITHIN",
        Internal,
        "a start tries to stop a clearing, then says it could not",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "TRIES_EVERY",
        Internal,
        "between two tries of a start",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "LOOKS_EVERY",
        Internal,
        "how soon a runner started past purlis ends its clearing",
    ),
    (
        "crates/purlis-core/src/dockerpool/clearing.rs",
        "LEFT_BEHIND_AFTER",
        Internal,
        "a start takes the name whatever this says",
    ),
    (
        "crates/purlis-core/src/dockerpool/contract.rs",
        "INSIDE_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/dockerpool/contract.rs",
        "MOST_PROBLEMS",
        Internal,
        "how much purlis says at once",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "FEWEST_PIDS",
        AlreadyALimit,
        "the floor of a pool's processes, CPUs or memory",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "FEWEST_MILLICPUS",
        AlreadyALimit,
        "the floor of a pool's processes, CPUs or memory",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "LEAST_MEMORY_MIB",
        AlreadyALimit,
        "the floor of a pool's processes, CPUs or memory",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "SUSPEND_AFTER",
        AlreadyALimit,
        "the pool's suspendAfter",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "LEAST_SUSPEND_AFTER",
        AlreadyALimit,
        "the pool's suspendAfter",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "MOST_SUSPEND_AFTER",
        AlreadyALimit,
        "the pool's suspendAfter",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "STANDING_MOST",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "STANDING_WITHIN",
        Candidate,
        "depends on the setup: for the person",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "READS_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "MOST_INSPECTED",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "PROBE_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "SIGN_OUT_WITHIN",
        Candidate,
        "depends on the setup: for the person",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "MOST_OF_A_LINE",
        Internal,
        "how much purlis says at once",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "LEAST_FREE",
        Internal,
        "the least free disk a runner is made on: below it a pool fills its disk as it is first used (#6205)",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "LOG_LINES",
        Internal,
        "how much purlis says at once",
    ),
    (
        "crates/purlis-core/src/dockerpool.rs",
        "MOST_SAID",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/dockerpool/kernel.rs",
        "FLOOR",
        Security,
        "the kernel purlis's sandbox needs: Landlock 6, by the person's ruling (#7084)",
    ),
    (
        "crates/purlis-core/src/dockerpool/settings.rs",
        "MOST_LINKS",
        Internal,
        "as many links as Linux follows",
    ),
    (
        "crates/purlis-core/src/dockerpool/settings.rs",
        "MOST_READ",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/dockerpool/settings.rs",
        "STALE_AFTER",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "CLOCKS_APART",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "MARKED_SINCE",
        Security,
        "the first purlis whose runners a desktop can mark: nothing carries from an older one",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "VOUCHED_WITHIN",
        PoolLimit,
        "a default in poollimits",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "ASKED_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "READ_AGAIN_FIRST",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "READ_AGAIN_MOST",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "REPOS_WAITED_FOR",
        Candidate,
        "depends on the setup: for the person",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "VOUCHED_NOW_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/pools.rs",
        "ALL_VOUCHED_NOW_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "MOST_NAMED",
        Internal,
        "how much a sentence names",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "MOST_SETTINGS_BYTES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "MOST_SETTINGS_FILES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "FRAMING_BYTES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "REWRITING_ROOM",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "MIB",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/onrunner.rs",
        "MOST_REMOVED_BYTES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "PORT",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "MOST_TARGET",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "MOST_HEAD",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "ASKED_WITHIN",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "MOST_READ_AT_ONCE",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "LOOKED_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "REACHED_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "ANSWERED_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/callback.rs",
        "CARRIED_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "PAGE_WITHIN",
        Candidate,
        "depends on the setup: for the person",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "LONGEST",
        PoolLimit,
        "a default in poollimits",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "UNDRIVEN_AFTER",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_CODE",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "DRAIN_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "KEPT_LINES",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_LINE",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_PARTIAL",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_SAID",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "NEXT_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_TYPED",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_WAITING",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "UNHEARD_WITHIN",
        Internal,
        "purlis's own tuning",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "LEAST_STATE",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/driven.rs",
        "MOST_STATE",
        Security,
        "bounds what a login's output or a paste can make purlis hold",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/held.rs",
        "LOOK",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/held.rs",
        "ENDS_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/held.rs",
        "SEEN_WITHIN",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/terminal.rs",
        "LOOK_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/terminal.rs",
        "STILL_EVERY",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/profilestore/sign_in/usable.rs",
        "LONGEST",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/purlis-core/src/runnerlink.rs",
        "MOST_LINE",
        Fixed,
        "fixedlimits::RUNNER_OUTPUT",
    ),
    (
        "crates/purlis-core/src/runners.rs",
        "MOST_NAME",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "CODE",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "MOST_BUNDLE_BYTES",
        Fixed,
        "the top for an older runner, and for what a runner writes back",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "HIGHEST_BUNDLE_BYTES",
        Fixed,
        "the top of what a limit can be",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "LONGEST_TRANSFER_SECS",
        Fixed,
        "the top of what a limit can be",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "LEN",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/code.rs",
        "STALLS_AFTER",
        Internal,
        "how purlis waits or looks",
    ),
    (
        "crates/purlis-core/src/forge/forwarding.rs",
        "MOST_CONNECTIONS",
        Security,
        "bounds what a runner's chat can make the runner and the desktop hold: each connection \
         is a thread here and a stream on the link (#8734)",
    ),
    (
        "crates/purlis-core/src/forge/forwarding.rs",
        "MOST_HEAD",
        Security,
        "bounds what a chat or a window can make the runner read of a head (#8734)",
    ),
    (
        "crates/purlis-core/src/forge/forwarding.rs",
        "HEAD_WITHIN",
        Security,
        "bounds how long a chat or a window can hold a door's thread before its head (#8734)",
    ),
    (
        "crates/purlis-core/src/forge/forwarding.rs",
        "ACCEPT_AGAIN_AFTER",
        Internal,
        "purlis's own pacing of a door whose accept failed, so it does not spin (#8734)",
    ),
    (
        "crates/purlis-core/src/forge/forwarding.rs",
        "ACCEPT_POLL",
        Internal,
        "purlis's own pacing of a door's accepts, which bounds how long its doors take to stop \
         (#8734)",
    ),
    (
        "crates/session-protocol/src/forge.rs",
        "FORGE",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/forge.rs",
        "MOST_RUN_BYTES",
        Security,
        "bounds what a runner can make this machine read of a forge stream's header (#8734)",
    ),
    (
        "crates/session-protocol/src/link.rs",
        "MOST_CONTROL_FRAME_BYTES",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "crates/session-protocol/src/link.rs",
        "MOST_UNACCEPTED_STREAMS",
        Security,
        "bounds what signed or untrusted input can claim",
    ),
    (
        "crates/session-protocol/src/link.rs",
        "CONTROL_LANE",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/link.rs",
        "MOST_STREAMS",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "crates/session-protocol/src/link.rs",
        "ROOM_FOR_WINDOWS_TO_GROW",
        Security,
        "with MOST_STREAMS, bounds what a runner or a peer can make this machine buffer: room \
         for a stream's window to grow to its link's round trip (#9627)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_ARMED_SKILLS",
        Security,
        "bounds what a runner says it armed a chat with, which a window holds (#4218)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_SKILLS_NOT_LOADED",
        Security,
        "bounds what a runner says a chat started without there, which a window holds (#6078)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_SKILL_WHY",
        Security,
        "bounds what a runner says a chat started without there, which a window holds (#6078)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_ARMED_SKILL_NAME",
        Security,
        "bounds what a runner says it armed a chat with, which a window holds (#4218)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_ARMED_SKILL_LEVEL",
        Security,
        "bounds what a runner says it armed a chat with, which a window holds (#4218)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_FILE_READ",
        Security,
        "bounds what a runner chat's file makes the runner read and this machine hold (#6387)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_FILE_PIECE",
        Security,
        "keeps one piece of a runner's file inside a control frame (#6387)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_SKILL_LINES_HELD",
        Internal,
        "how many of a runner's skill lines a link holds for a project held later (#4219)",
    ),
    (
        "app/src-tauri/src/hostedsessions.rs",
        "MOST_FINDINGS_HELD",
        Internal,
        "how many of a runner's looks' findings a link holds for a project held later (#10542)",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_PROFILE_SETTINGS_BYTES",
        PoolLimit,
        "a default in poollimits",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_PROFILE_SETTINGS_FILES",
        PoolLimit,
        "a default in poollimits",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_PROFILE_SETTINGS_STAGED_BYTES",
        Fixed,
        "the top of what a limit can be",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_PROFILE_SETTINGS_STAGED_FILES",
        Fixed,
        "the top of what a limit can be",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_SETTINGS_PATH_BYTES",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_BATCH_BYTES",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "PIECE_FRAMING",
        Internal,
        "what the format or a tool holds",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "BYTES",
        Security,
        "the length of a key",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_CALLS_IN_FLIGHT",
        Security,
        "bounds what a runner or a peer can make this machine hold",
    ),
    (
        "crates/session-protocol/src/session.rs",
        "MOST_EVENTS_QUEUED",
        Internal,
        "what the format or a tool holds",
    ),
];

fn sources(path: &Path, into: &mut Vec<PathBuf>) {
    if path.is_file() {
        into.push(path.to_path_buf());
        return;
    }
    let entries = std::fs::read_dir(path).unwrap_or_else(|why| panic!("{path:?}: {why}"));
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            if !name.contains("tests") {
                sources(&path, into);
            }
        } else if name.ends_with(".rs") && !name.contains("tests") {
            into.push(path);
        }
    }
}

/// The name of the numeric const `line` declares, where it declares one.
fn numeric_const(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let line = line.strip_prefix("pub ").unwrap_or(line);
    let line = match line.strip_prefix("pub(") {
        Some(rest) => rest.split_once(") ")?.1,
        None => line,
    };
    let (name, rest) = line.strip_prefix("const ")?.split_once(':')?;
    let upper = name
        .bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    let kind = rest.split('=').next()?;
    let numeric = [
        "Duration", "u8", "u16", "u32", "u64", "u128", "usize", "i32", "i64", "isize", "f64",
        "NonZero",
    ]
    .iter()
    .any(|word| kind.contains(word));
    (upper && numeric).then_some(name)
}

/// The numeric consts of `text` a shipped build has: up to a `#[cfg(test)] mod`, and leaving out
/// only the one item `#[cfg(test)]` stands on anywhere else.
fn shipped_consts(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let mut consts = Vec::new();
    let mut test_only = false;
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line == "#[cfg(test)]" {
            let next = lines.get(at + 1).map_or("", |next| next.trim());
            if ["mod ", "pub mod ", "pub(crate) mod "]
                .iter()
                .any(|start| next.starts_with(start))
            {
                break;
            }
            test_only = true;
        } else if !line.is_empty() && !line.starts_with("//") && !line.starts_with("#[") {
            if !test_only && let Some(constant) = numeric_const(line) {
                consts.push(constant);
            }
            test_only = false;
        }
    }
    consts
}

/// The scan's own edges: a test-only item costs that item, and only a test module ends the file.
#[test]
fn the_scan_reads_past_a_test_only_item_and_stops_at_a_test_module() {
    purlis_core::unsteered!();
    let text = "const A: u8 = 1;\n#[cfg(test)]\nconst B: u8 = 2;\n#[cfg(test)]\nfn c() {}\n\
                pub(crate) const D: Duration = X;\n#[cfg(test)]\nmod tests {\nconst E: u8 = 3;\n}\n";
    assert_eq!(shipped_consts(text), ["A", "D"]);
}

fn found() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for tree in TREES {
        assert!(
            root.join(tree).exists(),
            "{tree} is gone: name where it went"
        );
        sources(&root.join(tree), &mut files);
    }
    assert!(
        files.len() > 15,
        "the walk found only {} files",
        files.len()
    );
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let name = file
            .strip_prefix(&root)
            .unwrap()
            .display()
            .to_string()
            .replace('\\', "/");
        found.extend(
            shipped_consts(&text)
                .into_iter()
                .map(|constant| (name.clone(), constant.to_owned())),
        );
    }
    found
}

#[test]
fn every_named_limit_on_a_runners_path_has_a_group() {
    purlis_core::unsteered!();
    let found = found();
    for (file, name) in &found {
        assert!(
            SORTED.iter().any(|one| one.0 == file && one.1 == name),
            "{file}: {name} has no group here. Sort it by the spec's rule (#4275): does its right \
             value depend on the person's setup, does it protect a boundary, or is it tuning?"
        );
    }
    for (file, name, _, why) in SORTED {
        assert!(!why.is_empty());
        assert!(
            found.iter().any(|one| one.0 == *file && one.1 == *name),
            "{file}: {name} is sorted here and no longer there: take it off"
        );
    }
}

/// What the person is asked to rule on: nothing becomes a limit by being listed.
#[test]
fn the_candidates_are_the_ones_brought_to_the_person() {
    purlis_core::unsteered!();
    let candidates: Vec<&str> = SORTED
        .iter()
        .filter(|one| one.2 == Candidate)
        .map(|one| one.1)
        .collect();
    assert_eq!(
        candidates,
        [
            "CARRIED_WITHIN",
            "PULL_WITHIN",
            "STANDING_WITHIN",
            "SIGN_OUT_WITHIN",
            "REPOS_WAITED_FOR",
            "PAGE_WITHIN"
        ]
    );
}
