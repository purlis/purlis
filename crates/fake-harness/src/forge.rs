// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `--serve-forge`: the fake forge (`crates/fake-forge`) on this machine's loopback, for a
//! scenario spec to put behind the real window (#9501). The scenario jobs already build this
//! binary beside the app, so the server needs no build of its own.
//!
//! Its clock keeps up with the wall clock's time: the window's item fill reads from the time of
//! day, and an item the fake stamped at its own epoch (2026-01-01) would fall before the fill's
//! first cut-off; and a CI run the fake plans moves on only as its clock does, while the window
//! reads it as time passes. A spec may still move it further on (`POST /_fake/clock`); it is
//! never moved back.

use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fake_forge::FakeForge;

/// The fake's epoch, 2026-01-01 UTC, in seconds since 1970.
const FAKES_EPOCH: u64 = 1_767_225_600;

/// Serves the fake forge made in `dir` until this process is ended, its root written whole to
/// `named_in` once it listens.
pub(crate) fn serve(dir: &Path, named_in: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|err| format!("cannot make the forge's folder {}: {err}", dir.display()))?;
    let fake = FakeForge::new(dir);
    keep_up(&fake);
    let kept = std::sync::Arc::clone(&fake);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(KEEP_UP_EVERY);
            keep_up(&kept);
        }
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| format!("cannot listen on loopback: {err}"))?;
    let port = listener
        .local_addr()
        .map_err(|err| format!("cannot read the port: {err}"))?
        .port();
    let root = serde_json::json!({ "root": format!("http://127.0.0.1:{port}") });
    purlis_core::layer::write_whole(named_in, &root.to_string())?;
    println!("serving the fake forge on port {port}");
    fake_forge::serve::serve(&fake, &listener);
    Ok(())
}

/// How often the fake's clock is brought up to the wall clock's time.
const KEEP_UP_EVERY: Duration = Duration::from_millis(50);

/// Brings the fake's clock up to the wall clock's time, where it is behind it.
fn keep_up(fake: &FakeForge) {
    let clock = fake.clock();
    clock.advance(behind(
        clock.now(),
        since_the_fakes_epoch(SystemTime::now()),
    ));
}

/// How far a clock reading `now` is behind `wall`: none where it is ahead, as a spec's own move
/// leaves it.
fn behind(now: Duration, wall: Duration) -> Duration {
    wall.saturating_sub(now)
}

/// How far the fake's clock is moved for it to read `now`: none before its epoch.
fn since_the_fakes_epoch(now: SystemTime) -> Duration {
    now.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .saturating_sub(Duration::from_secs(FAKES_EPOCH))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fakes_clock_is_moved_to_the_wall_clocks_time_and_never_back() {
        let a_day_in = UNIX_EPOCH + Duration::from_secs(FAKES_EPOCH + 86_400);
        assert_eq!(since_the_fakes_epoch(a_day_in), Duration::from_secs(86_400));
        assert_eq!(since_the_fakes_epoch(UNIX_EPOCH), Duration::ZERO);
    }

    #[test]
    fn the_fakes_clock_keeps_up_with_the_wall_clock_and_a_specs_move_on_stands() {
        let s = Duration::from_secs;
        assert_eq!(behind(s(100), s(130)), s(30), "behind: moved up");
        assert_eq!(
            behind(s(700), s(130)),
            Duration::ZERO,
            "moved on by a spec: left"
        );
        assert_eq!(behind(s(130), s(130)), Duration::ZERO);
    }
}
