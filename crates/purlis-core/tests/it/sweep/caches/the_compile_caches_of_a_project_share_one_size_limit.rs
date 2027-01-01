// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **#10751's first box, on every system**: the file a chat's commands read sets the size limit, and
//! a project's compile caches share one. A command that reads the file has the limit in its
//! environment, here with a stand-in for the one program that tells the file it is inside the
//! chat's sandbox; `a_chats_commands_see_the_size_limit_purlis_set` has the real one, on macOS.

use std::path::Path;

use purlis_core::sandbox::compile_cache::{
    Declared, LEAST_MB, NOT_STARTED, PROJECT_MB, SOCKET, limit_mb, script,
};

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
fn a_command_that_reads_the_file_has_purlis_s_limit_and_not_one_it_inherited() {
    use std::os::unix::fs::PermissionsExt as _;
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let program = |name: &str, text: &str| {
        let at = home.join(name);
        std::fs::write(&at, format!("#!/bin/sh\n{text}\n")).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        at
    };
    // As the chat's sandbox refuses the write to the config, and an sccache that serves nothing.
    let refused = program("touch", "echo 'touch: Operation not permitted' >&2; exit 1");
    let sccache = program("sccache", "exit 0");
    let declared = Declared {
        dir: home.join("sccache/full/steward"),
        above: Vec::new(),
        conf: home.join("sccache.conf"),
        search: Vec::new(),
    };
    // A server is known not to start here, so the file waits for none.
    std::fs::write(home.join(NOT_STARTED), "").unwrap();
    let text = script(&sccache, &declared, &home.join(SOCKET));
    assert!(text.contains("/usr/bin/touch"), "{text}");
    let file = home.join("claude-env.sh");
    std::fs::write(
        &file,
        text.replace("/usr/bin/touch", refused.to_str().unwrap()),
    )
    .unwrap();

    let mut shell = std::process::Command::new("/bin/sh");
    shell
        .args(["-c", &format!(". '{}'; env", file.display())])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("SCCACHE_CACHE_SIZE", "900G");
    let out = purlis_core::forklock::output(&mut shell).unwrap();

    let env = String::from_utf8_lossy(&out.stdout);
    let sizes: Vec<&str> = env
        .lines()
        .filter(|line| line.starts_with("SCCACHE_CACHE_SIZE="))
        .collect();
    assert_eq!(
        sizes,
        [format!("SCCACHE_CACHE_SIZE={PROJECT_MB}M")],
        "{env}"
    );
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
