// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge hold reads an ordinary large body once on each of its readings** (#10081).
//!
//! The hold reads a line on each reading the readers make of it
//! ([`purlis_core::shellseg::on_both_readings`]), and on each reads it through the release
//! floor ([`purlis_core::floorguard::merge_reason`]), whose own reading of the line has already
//! read it on every one of those readings. A 64 KiB commit message in a quoted heredoc was read
//! through the floor sixteen times by one hold where eight readings differ, and the Bash hook,
//! which asks the hold of every line a chat sends, ran out of its time on it in CI.
//!
//! So the hold is held to the floor's own reading: a line and its line with the defaults taken,
//! each read through the floor once on each of its readings: for a commit message, twelve
//! readings afresh, where reading each again on every reading of the hold would be far more.
//! That is counted, not timed
//! (`purlis_core::floorguard::floor_readings_afresh`), so how fast the runner is and how loaded
//! it is do not move it (#10136). The time the hold takes against the floor's own reading is
//! kept as a smoke check only: about twice it, and never the four times it cost when each
//! reading was read again.

use std::time::Duration;

use purlis_core::{floorguard, mergehold};

/// A pull request body as the CLI's budget test sends it, about `bytes` long, made new by
/// `salt`: the readers keep what they last read, so each timed reading gets a text of its own.
fn a_body(bytes: usize, salt: usize) -> String {
    let paragraph = format!(
        "## Why {salt}\n\nThe guard didn't read `\"$(cat <<'EOF'` the way bash does (see #917), \
         so `echo \"$(date)\"` was refused. It's fixed: `$((1+2))`, `<(sort a)` and `${{x:-y}}` \
         are read as substitutions.\n\n- 1) the reader (shellseg)\n- 2) the floor's \"eval\" \
         walk\n\n"
    );
    paragraph.repeat(bytes / paragraph.len())
}

/// The two shapes people send a long text in: a request body fed to `gh`, and a commit
/// message in a substitution.
fn shapes(body: &str) -> [String; 2] {
    [
        format!("gh pr create --title t --body-file - <<'EOF'\n{body}EOF"),
        format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\""),
    ]
}

/// The CPU time `read` takes on a thread of its own, so nothing another reading kept is read.
fn cold<T>(read: impl FnOnce() -> T + Send) -> Duration {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let began = on_the_cpu();
                std::hint::black_box(read());
                on_the_cpu().saturating_sub(began)
            })
            .join()
            .expect("the reading ends")
    })
}

#[cfg(unix)]
fn on_the_cpu() -> Duration {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    Duration::new(
        u64::try_from(t.tv_sec).unwrap_or_default(),
        u32::try_from(t.tv_nsec).unwrap_or_default(),
    )
}

/// Where no thread's CPU time is read here, the wall clock stands for it.
#[cfg(not(unix))]
fn on_the_cpu() -> Duration {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed()
}

/// How long the bodies are: a reading's count does not grow with the body, and a debug build
/// reads 16 KiB in a quarter of the time 64 KiB takes.
const BODY: usize = 16 * 1024;

/// How many times one reading of the floor the hold may take: two lines read once each, with
/// room for what the hold reads besides. Reading each again on every reading cost four.
const READINGS_OF_THE_FLOOR: u32 = 3;

/// How many times one hold reads an ordinary large body through the floor afresh, in each of
/// [`shapes`]: each line the hold reads, the line as written and its line with the defaults
/// taken, once on each reading that differs. That is three readings of a `#`: as placed, as
/// before #9791, and as text where it is in doubt (#9844), as `(see #917)` is in a piece of this
/// body that a quote cuts short. A request body fed to `gh` is read six times, and a commit
/// message in a substitution twelve, each also with its comments read.
const FLOOR_READINGS_OF_A_HOLD: [usize; 2] = [6, 12];

#[test]
fn the_hold_reads_an_ordinary_large_body_through_the_floor_once_on_each_reading() {
    purlis_core::unsteered!();
    for (shape, name) in ["a request body", "a commit message"]
        .into_iter()
        .enumerate()
    {
        let cmd = shapes(&a_body(BODY, shape))[shape].clone();
        let afresh = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let before = floorguard::floor_readings_afresh();
                    std::hint::black_box(mergehold::held(&cmd));
                    floorguard::floor_readings_afresh() - before
                })
                .join()
                .expect("the reading ends")
        });
        assert_eq!(
            afresh, FLOOR_READINGS_OF_A_HOLD[shape],
            "{name}: the hold read the line through the floor afresh {afresh} times"
        );
    }
}

/// A smoke check only: the count above is what holds the keep.
#[test]
fn the_hold_reads_an_ordinary_large_body_in_about_twice_the_floor_s_own_time() {
    purlis_core::unsteered!();
    let mut salt = 0;
    let mut fresh = |shape: usize| {
        salt += 1;
        shapes(&a_body(BODY, salt))[shape].clone()
    };
    for (shape, name) in ["a request body", "a commit message"]
        .into_iter()
        .enumerate()
    {
        // Each timed on a text of its own, and timed again on a miss, the least kept, so a
        // moment of load is not the measure.
        let mut least = (Duration::MAX, Duration::MAX);
        for _ in 0..3 {
            let (floor_cmd, hold_cmd) = (fresh(shape), fresh(shape));
            let floor = cold(|| floorguard::merge_reason(&floor_cmd));
            let hold = cold(|| mergehold::held(&hold_cmd));
            least = (least.0.min(floor), least.1.min(hold));
            if least.1 <= least.0 * READINGS_OF_THE_FLOOR {
                break;
            }
        }
        let (floor, hold) = least;
        assert!(
            hold <= floor * READINGS_OF_THE_FLOOR,
            "{name}: the hold took {hold:?} on the CPU, the floor's own reading {floor:?}"
        );
    }
}

#[test]
fn an_ordinary_large_body_is_no_merge_and_a_merge_line_in_it_is_held() {
    purlis_core::unsteered!();
    let body = a_body(BODY, 0);
    for cmd in shapes(&body) {
        assert_eq!(mergehold::held(&cmd), None, "{} bytes", cmd.len());
    }
    // Read once on each reading, a merge on a line of a body bash 3.2 reads as commands is still
    // held, and asked again it is held again.
    let merging = format!("git commit -m \"$(cat <<'EOF'\n{body}gh pr merge 7\nEOF\n)\"");
    assert!(mergehold::held(&merging).is_some());
    assert!(mergehold::held(&merging).is_some());
}
