// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **#10751's first box, on every system**: the file a chat's commands read sets the size limit, and
//! a project's compile caches share one. That a command which reads the file has the limit in its
//! environment is macOS's test, where a compile cache is handed
//! (`a_chats_commands_see_the_size_limit_purlis_set`).

use std::path::Path;

use purlis_core::sandbox::compile_cache::{Declared, LEAST_MB, PROJECT_MB, limit_mb, script};

#[test]
fn a_chats_file_sets_its_share_of_the_projects_size_limit() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let cache = home.join("sccache/full/steward");
    let says = || {
        let declared = Declared {
            dir: cache.clone(),
            above: Vec::new(),
            conf: home.join("sccache.conf"),
            search: Vec::new(),
        };
        let script = script(
            Path::new("/opt/bin/sccache"),
            &declared,
            &home.join("sccache.sock"),
        );
        let set: Vec<String> = script
            .lines()
            .filter_map(|line| line.strip_prefix("SCCACHE_CACHE_SIZE="))
            .map(str::to_owned)
            .collect();
        let exported = script
            .lines()
            .any(|line| line.starts_with("export ") && line.contains(" SCCACHE_CACHE_SIZE"));
        assert!(exported, "{script}");
        set
    };
    assert_eq!(says(), [format!("{PROJECT_MB}M")], "the project's first");

    std::fs::create_dir_all(&cache).unwrap();
    assert_eq!(says(), [format!("{PROJECT_MB}M")], "its own folder is one");

    std::fs::create_dir_all(home.join("sccache/full/reviewer")).unwrap();
    assert_eq!(says(), [format!("{}M", PROJECT_MB / 2)], "two share it");
}

#[test]
fn the_shares_of_a_projects_compile_caches_never_come_to_more_than_its_limit_nor_one_to_too_little()
{
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let personas: Vec<_> = (0..40)
        .map(|n| home.join(format!("sccache/full/persona-{n}")))
        .collect();
    for (n, persona) in personas.iter().enumerate() {
        std::fs::create_dir_all(persona).unwrap();
        // A file beside them is no persona's cache.
        std::fs::write(home.join("sccache/full/notes"), "").unwrap();
        let there = &personas[..=n];
        let shares: Vec<u64> = there.iter().map(|one| limit_mb(one)).collect();
        assert!(shares.iter().all(|one| *one == shares[0]), "even shares");
        assert!(shares[0] >= LEAST_MB, "{} folders", there.len());
        let together: u64 = shares.iter().sum();
        // The floor wins from the sixth on, as `docs/disk.md` says.
        assert_eq!(
            together <= PROJECT_MB,
            there.len() <= 5,
            "{} folders hold {together} MB",
            there.len()
        );
    }
}
