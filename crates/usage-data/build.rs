// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Stops a build that was given the key Usage data is sent with while the privacy notice is
//! unfinished** (#10712), before anything that could send is compiled. The desktop app and the
//! iPhone app both compile this crate, so one rule holds for both (#10713). A build without the key
//! reads neither file, so an edit to the notice compiles nothing again.

use std::path::Path;

#[path = "build/key.rs"]
mod key;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/key.rs");
    println!("cargo:rerun-if-env-changed=PURLIS_USAGE_DATA_KEY");
    let Ok(given) = std::env::var("PURLIS_USAGE_DATA_KEY") else {
        return;
    };
    if given.is_empty() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| {
        let at = root.join(file);
        println!("cargo:rerun-if-changed={}", at.display());
        std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("cannot read {}: {e}", at.display()))
    };
    let notice = read("PRIVACY.md");
    let words = read("app/src/usageDataWords.ts");
    if let Some(why) = key::refused(&given, &notice, &words) {
        panic!("{why}");
    }
}
