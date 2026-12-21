// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner image and its plugin change only with the runner contract recorded** (#10066):
//! a whole-tree guard, so a change to `runner-image/` or the plugin alone, which runs no other
//! Rust, still runs it (`WHOLE_TREE_GUARDS` in `tools/ci-scope.mjs`).

use purlis_core::runnerimage::RUNNER_CONTRACT;
use sha2::Digest as _;

/// **What a kept runner runs, beside what this build would make, is held by the runner
/// contract** (#10066): an update keeps a runner whose image says this build's contract, so a
/// change to the runner image's own file or to the plugin it carries reaches no kept runner
/// unless `RUNNER_CONTRACT` rises. The digest of both is recorded beside the contract it was
/// recorded under, in `runner-image/contract.sha256`, and this fails at each change until that
/// record is written again: a decision, with `RUNNER_CONTRACT`'s rule before it.
#[test]
fn a_change_to_either_writes_the_record_again() {
    purlis_core::unsteered!();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![std::path::PathBuf::from("runner-image/Dockerfile")];
    let mut folders = vec![std::path::PathBuf::from("app/src-tauri/plugin")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(root.join(&folder)).unwrap() {
            let entry = entry.unwrap();
            let path = folder.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut digest = sha2::Sha256::new();
    for file in &files {
        let named = file.to_string_lossy().replace('\\', "/");
        digest.update(named.as_bytes());
        digest.update([0]);
        digest.update(std::fs::read(root.join(file)).unwrap());
        digest.update([0]);
    }
    let hex: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let now = format!("runner-{RUNNER_CONTRACT} {hex}");
    let recorded =
        std::fs::read_to_string(root.join("runner-image/contract.sha256")).unwrap_or_default();
    assert_eq!(
        recorded.trim_end(),
        now,
        "runner-image/Dockerfile or app/src-tauri/plugin changed since runner-image/contract.sha256 \
         was recorded. An update keeps a runner of this contract, so this change reaches no kept \
         runner. Where it should (a fix to the runner's security, its base, or the plugin's \
         skills or hooks), raise RUNNER_CONTRACT in crates/purlis-core/src/runnerimage.rs and the \
         Dockerfile's label first (docs/runner-image.md). Then write this line into the record:\n{now}"
    );
}
