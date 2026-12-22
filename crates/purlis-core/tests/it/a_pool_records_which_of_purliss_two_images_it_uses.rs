// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! #9610: **a pool records which of purlis's two images it uses**: the runner image, which runs
//! chats, or the dev-lane image, which runs chats and builds code. Its row in `runners.json`
//! says so as `"imageKind": "dev-lane"`; a row without it, as every row before #9610 is, is of
//! the runner image.

use purlis_core::dockerpool::Image;
use purlis_core::poolsetup::asked::Asked;
use purlis_core::runnerimage::Kind;
use purlis_core::runners::{self, Pool, Set};

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn a_pool() -> Pool {
    Pool::new("first", Image::pinned(IMAGE).unwrap(), Set::default()).unwrap()
}

/// Where `runners.json` is kept under `config`, its folder made.
fn runners_file(config: &std::path::Path) -> std::path::PathBuf {
    let dir = purlis_core::machine::dir(config);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(purlis_core::machine::RUNNERS_FILE)
}

/// Writes `runners.json` under `config`, this user's alone as purlis keeps it: one others may
/// read is refused before its rows are.
fn seed(config: &std::path::Path, file: &serde_json::Value) {
    let path = runners_file(config);
    std::fs::write(&path, file.to_string()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// The row `runners.json` keeps for pool `first`.
fn row_of(config: &std::path::Path) -> serde_json::Value {
    let text = std::fs::read_to_string(runners_file(config)).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    file["pools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "first")
        .cloned()
        .unwrap()
}

#[test]
fn a_pool_of_the_runner_image_keeps_its_row_as_before() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    runners::record_pool(config.path(), &a_pool()).unwrap();

    let pools = runners::pools(config.path()).unwrap();
    assert_eq!(pools[0].image_kind(), Kind::Runner);
    assert_eq!(row_of(config.path()).get("imageKind"), None);
}

#[test]
fn a_pool_that_builds_code_is_kept_and_read_back_as_one() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    runners::record_pool(config.path(), &a_pool().of_kind(Kind::DevLane)).unwrap();

    let pools = runners::pools(config.path()).unwrap();
    assert_eq!(pools[0].image_kind(), Kind::DevLane);
    assert_eq!(pools[0].image().as_str(), IMAGE);
    assert_eq!(row_of(config.path())["imageKind"], "dev-lane");
}

#[test]
fn a_row_written_before_it_is_of_the_runner_image() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    seed(
        config.path(),
        &serde_json::json!({
            "version": 1,
            "pools": [{"name": "first", "kind": "docker", "image": IMAGE}],
            "runners": [],
        }),
    );

    let pools = runners::pools(config.path()).unwrap();
    assert_eq!(pools[0].image_kind(), Kind::Runner);
}

#[test]
fn a_kind_purlis_does_not_write_is_refused() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    seed(
        config.path(),
        &serde_json::json!({
            "version": 1,
            "pools": [{"name": "first", "kind": "docker", "image": IMAGE, "imageKind": "gpu"}],
            "runners": [],
        }),
    );

    let why = runners::pools(config.path()).unwrap_err().to_string();
    assert!(why.contains("is not as purlis writes it"), "{why}");
}

#[test]
fn a_pools_kind_changes_and_nothing_else_of_it() {
    purlis_core::unsteered!();
    let config = tempfile::tempdir().unwrap();
    runners::record_pool(config.path(), &a_pool()).unwrap();

    runners::set_pool_image_kind(config.path(), "first", Kind::DevLane).unwrap();
    let pools = runners::pools(config.path()).unwrap();
    assert_eq!(pools, vec![a_pool().of_kind(Kind::DevLane)]);

    runners::set_pool_image_kind(config.path(), "first", Kind::Runner).unwrap();
    assert_eq!(row_of(config.path()).get("imageKind"), None);

    assert!(runners::set_pool_image_kind(config.path(), "other", Kind::DevLane).is_err());
}

#[test]
fn a_pool_asked_to_build_code_is_of_the_dev_lane_image_and_its_command_says_so() {
    purlis_core::unsteered!();
    let asked = Asked {
        name: "first".to_owned(),
        image: IMAGE.to_owned(),
        kind: Kind::DevLane,
        ..Default::default()
    };
    assert_eq!(asked.pool().unwrap().image_kind(), Kind::DevLane);
    assert!(
        asked.command().ends_with(" --builds-code"),
        "{}",
        asked.command()
    );

    let plain = Asked {
        kind: Kind::Runner,
        ..asked
    };
    assert_eq!(plain.pool().unwrap().image_kind(), Kind::Runner);
    assert!(
        !plain.command().contains("--builds-code"),
        "{}",
        plain.command()
    );
}
