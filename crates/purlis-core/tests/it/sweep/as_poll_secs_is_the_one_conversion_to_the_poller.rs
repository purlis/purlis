// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`Timestamp::as_poll_secs` is the one conversion to `Poller::due`'s `u64`** (R-079, review2
//! D16): a grep of the sweep's own files. `Timestamp`'s number is private to the file that
//! defines it, and there no function but `as_poll_secs` answers a `u64`; nowhere in the sweep
//! is a `Timestamp` turned into a `u64` by `From`, `Into` or `as`.

use std::path::Path;

/// The file that defines `sweep::Timestamp`.
const SCHEDULE: &str = "src/sweep/schedule.rs";

#[test]
fn as_poll_secs_is_the_one_conversion_to_the_poller() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let schedule = std::fs::read_to_string(root.join(SCHEDULE)).unwrap();
    assert!(
        schedule.contains("pub struct Timestamp(u64);"),
        "the positive control: {SCHEDULE} defines Timestamp with its number private"
    );
    let answering_u64: Vec<&str> = schedule
        .lines()
        .filter(|line| line.contains("fn ") && line.contains("-> u64"))
        .map(str::trim)
        .collect();
    assert_eq!(
        answering_u64,
        ["pub fn as_poll_secs(self) -> u64 {"],
        "only as_poll_secs turns a Timestamp into a u64 in {SCHEDULE}"
    );

    let mut files = vec![root.join("src/sweep.rs")];
    super::super::seven_unsafe_blocks::rust_files(&root.join("src/sweep"), &mut files);
    assert!(
        files.len() > 2,
        "the positive control: the sweep's files are read"
    );
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate() {
            // Any impl naming a Timestamp and a number, however the path is written.
            let numbers = ["u64", "u128", "i64", "i128", "usize"];
            let converts = line.trim_start().starts_with("impl")
                && line.contains("Timestamp")
                && numbers.iter().any(|number| line.contains(number));
            assert!(
                !converts,
                "{}:{}: a second conversion of a Timestamp: {line}",
                file.display(),
                n + 1
            );
        }
    }
}
