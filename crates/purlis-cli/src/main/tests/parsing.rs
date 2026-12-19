// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The whole command line, parsed by a test on a stack as deep as the one `main` parses on.**
//! An unoptimised build keeps every command's description in one frame, which a test's thread
//! (2 MiB) no longer holds, while the main thread's (8 MiB) does.

use crate::Cli;

/// The main thread's stack on macOS and Linux.
const MAINS_STACK: usize = 8 * 1024 * 1024;

/// `work`, done on a thread with the main thread's stack. Its panic is the caller's.
pub(crate) fn on_mains_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(MAINS_STACK)
            .spawn_scoped(scope, work)
            .expect("a thread to parse on")
            .join()
            .unwrap_or_else(|why| std::panic::resume_unwind(why))
    })
}

/// `words` as `purlis` parses them.
pub(crate) fn parsed(words: &[&str]) -> Result<Cli, clap::Error> {
    on_mains_stack(|| <Cli as clap::Parser>::try_parse_from(words))
}
