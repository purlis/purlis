// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis seed-code`** (#9359): what a seed's container runs, over the two runners' homes it
//! mounts. One repository's failure costs that repository its seed and no other.

use std::path::Path;
use std::process::ExitCode;

use purlis_core::codelink::{Seeded, Want, git_too_old, seed_home};

/// The most failures named: the rest are counted.
const MOST_SAID: usize = 5;

/// Seeds `into` from `from` with each repository `named`, as pairs of a project and its folder,
/// and says what it did.
pub fn run(from: &Path, into: &Path, named: &[String]) -> ExitCode {
    // Success all the same: a seed only saves time, and what is printed is logged.
    if let Some(why) = git_too_old() {
        println!("{why}");
        return ExitCode::SUCCESS;
    }
    let (mut seeded, mut left, mut failed) = (0usize, 0usize, Vec::new());
    for pair in named.as_chunks::<2>().0 {
        let want = Want {
            project: pair[0].clone(),
            repo: pair[1].clone(),
        };
        match seed_home(from, into, &want) {
            Ok(Seeded::Branches(_)) => seeded += 1,
            Ok(Seeded::LeftAlone) => left += 1,
            Err(why) => failed.push(why.to_string()),
        }
    }
    println!(
        "seeded {seeded}, left alone {left}, not seeded {}",
        failed.len()
    );
    for why in failed.iter().take(MOST_SAID) {
        println!("{why}");
    }
    ExitCode::SUCCESS
}
