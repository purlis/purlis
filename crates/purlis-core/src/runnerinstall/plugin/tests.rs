// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use super::*;

const MANIFEST: &str = ".claude-plugin/plugin.json";

/// A version's folder with its binary in it, as an install leaves it.
fn a_version() -> (tempfile::TempDir, PathBuf) {
    let server = tempfile::tempdir().unwrap();
    let version = server.path().join("server/1.2.3");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::write(version.join("purlis"), "").unwrap();
    (server, version)
}

/// What is in `version` beside its binary.
fn beside(version: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(version)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "purlis")
        .collect();
    names.sort();
    names
}

fn assert_whole(version: &Path) {
    for (path, text) in FILES {
        let at = version.join(FOLDER).join(path);
        assert_eq!(&std::fs::read_to_string(&at).unwrap(), text, "{path}");
        let mode = std::fs::metadata(&at).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{path} is this user's alone");
    }
    assert_eq!(beside(version), [FOLDER], "and nothing else is left");
}

#[test]
fn the_plugin_is_the_repositorys_and_is_found_beside_the_binary() {
    let (_server, version) = a_version();
    place_in(&version).unwrap();
    assert_whole(&version);
    assert_eq!(
        crate::plugin_install::bundle_beside(&version.join("purlis")),
        Some(version.join(FOLDER).canonicalize().unwrap()),
        "its host arms a chat with it"
    );
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/plugin");
    for path in [MANIFEST, "hooks/hooks.json", "opencode/purlis.ts"] {
        assert_eq!(
            std::fs::read(version.join(FOLDER).join(path)).unwrap(),
            std::fs::read(source.join(path)).unwrap(),
            "{path}"
        );
    }
}

/// A package keeps its plugin in a folder beside its binary's. Beside a version's folder nothing
/// checks one, so it is never what a chat is armed with.
#[test]
fn a_version_is_armed_with_the_plugin_in_its_own_folder_and_no_other() {
    let (_server, version) = a_version();
    let found = || crate::plugin_install::bundle_beside(&version.join("purlis"));
    for folder in ["lib/purlis", "lib/charter", "Resources"] {
        let other = version.join("..").join(folder).join(FOLDER).join(MANIFEST);
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(other, "{}").unwrap();
    }
    assert_eq!(found(), None, "it has none of its own yet");
    place_in(&version).unwrap();
    assert_eq!(found(), Some(version.join(FOLDER).canonicalize().unwrap()));
}

#[test]
fn a_plugin_that_cannot_be_replaced_stays_as_it_was() {
    let (server, version) = a_version();
    let plugin = version.join(FOLDER);
    let (made, before) = (server.path().join("made"), server.path().join("before"));
    std::fs::create_dir(&plugin).unwrap();
    std::fs::write(plugin.join("older"), "").unwrap();
    // There is nothing at `made`, so it can't be put there.
    assert!(put(&made, &plugin, &before).is_err());
    assert_eq!(beside(&version), [FOLDER]);
    assert!(plugin.join("older").exists(), "a chat may be reading it");
}

#[test]
fn installs_of_one_version_at_once_each_find_it_placed() {
    let (_server, version) = a_version();
    std::thread::scope(|scope| {
        let placing: Vec<_> = (0..4).map(|_| scope.spawn(|| place_in(&version))).collect();
        for placed in placing {
            placed.join().unwrap().expect("it is placed");
        }
    });
    assert_whole(&version);
}

#[test]
fn a_plugin_that_is_right_already_is_not_touched() {
    let (_server, version) = a_version();
    place_in(&version).unwrap();
    let folder = || std::fs::metadata(version.join(FOLDER)).unwrap().ino();
    let before = folder();
    place_in(&version).unwrap();
    assert_eq!(folder(), before, "a chat may be reading it");
}

/// Whatever is there and is not what the release signed goes, whole.
#[test]
fn a_plugin_that_is_not_the_one_in_the_binary_is_replaced_whole() {
    let elsewhere = tempfile::tempdir().unwrap();
    let kept = elsewhere.path().join("kept");
    std::fs::write(&kept, "a file of the person's").unwrap();
    type Change = Box<dyn Fn(&Path)>;
    let changes: Vec<(&str, Change)> = vec![
        (
            "a hook changed",
            Box::new(|plugin| std::fs::write(plugin.join("hooks/hooks.json"), "{}").unwrap()),
        ),
        (
            "a file more",
            Box::new(|plugin| {
                std::fs::create_dir(plugin.join("commands")).unwrap();
                std::fs::write(plugin.join("commands/more.md"), "run this").unwrap();
            }),
        ),
        (
            "an empty folder more",
            Box::new(|plugin| std::fs::create_dir(plugin.join("agents")).unwrap()),
        ),
        (
            "a file less",
            Box::new(|plugin| std::fs::remove_file(plugin.join(MANIFEST)).unwrap()),
        ),
        (
            "a file others may write",
            Box::new(|plugin| {
                let mode = std::fs::Permissions::from_mode(0o666);
                std::fs::set_permissions(plugin.join("hooks/hooks.json"), mode).unwrap();
            }),
        ),
        (
            "a file that is a link to the same text",
            Box::new({
                let elsewhere = elsewhere.path().to_owned();
                move |plugin| {
                    let hooks = plugin.join("hooks/hooks.json");
                    let copy = elsewhere.join("hooks.json");
                    std::fs::rename(&hooks, &copy).unwrap();
                    std::os::unix::fs::symlink(&copy, &hooks).unwrap();
                }
            }),
        ),
        (
            "a link in the plugin's place",
            Box::new({
                let elsewhere = elsewhere.path().to_owned();
                move |plugin| {
                    std::fs::remove_dir_all(plugin).unwrap();
                    std::os::unix::fs::symlink(&elsewhere, plugin).unwrap();
                }
            }),
        ),
        (
            "a file in the plugin's place",
            Box::new(|plugin| {
                std::fs::remove_dir_all(plugin).unwrap();
                std::fs::write(plugin, "").unwrap();
            }),
        ),
    ];
    for (what, change) in changes {
        let (_server, version) = a_version();
        place_in(&version).unwrap();
        change(&version.join(FOLDER));
        place_in(&version).unwrap_or_else(|why| panic!("{what}: {why}"));
        let there = std::fs::symlink_metadata(version.join(FOLDER)).unwrap();
        assert!(there.is_dir(), "{what}");
        assert_whole(&version);
    }
    assert_eq!(
        std::fs::read_to_string(&kept).unwrap(),
        "a file of the person's",
        "what a link names is never touched"
    );
}

#[test]
fn a_plugin_that_cannot_be_written_is_an_error_and_leaves_nothing() {
    let (_server, version) = a_version();
    std::fs::remove_dir_all(&version).unwrap();
    assert!(place_in(&version).is_err());
    assert!(!version.exists());
}
