// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Two clones of one plane and a bare remote standing in for the forge, against real git: the
//! fixture of bringing a target in, of recovering a stop, and of the soak (#5824).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// git for the test's own setup, which must go through.
pub(in crate::planegit) fn run(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?}: {done:?}");
    done.out.trim().to_owned()
}

pub(in crate::planegit) fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub(in crate::planegit) fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

pub(in crate::planegit) fn commit(dir: &Path, message: &str) {
    run(dir, &["add", "-A"]);
    run(dir, &["commit", "-q", "-m", message]);
}

/// Makes `file` in the very second git's untracked cache is written, in a folder nothing touches
/// after, and waits that second out: the next write of the index carries on a memory of the folder
/// without it. The folder has to be there already, holding a file git tracks.
pub(in crate::planegit) fn made_in_the_indexs_second(root: &Path, file: &str, text: &str) {
    let next_second = || {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap();
        std::thread::sleep(Duration::from_millis(1020 - u64::from(now.subsec_millis())));
    };
    let second = |path: &Path| {
        let at = std::fs::metadata(path).unwrap().modified().unwrap();
        at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
    };
    let made = root.join(file);
    let folder = made.parent().unwrap();
    let passing = folder.join("passing.md");
    // The folder, the cache and the file all in one second: tried again where a busy machine took
    // longer.
    let in_one_second = (0..20).any(|_| {
        let _ = std::fs::remove_file(&made);
        next_second();
        std::fs::write(&passing, "").unwrap();
        std::fs::remove_file(&passing).unwrap();
        crate::planegit::prime(root);
        std::fs::write(&made, text).unwrap();
        second(folder) == second(&root.join(".git/index"))
    });
    assert!(in_one_second, "the premise");
    next_second();
}

/// This machine's plane and another's, on one commit, with `release` as the target. `fetch`
/// lands what the other made and updates this one's remote-tracking branch.
pub(in crate::planegit) struct Two {
    _dir: tempfile::TempDir,
    pub(in crate::planegit) bare: PathBuf,
    pub(in crate::planegit) mine: PathBuf,
    pub(in crate::planegit) theirs: PathBuf,
}

impl Two {
    pub(in crate::planegit) fn new(seed: &[(&str, &str)]) -> Two {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let (bare, mine, theirs) = (top.join("bare"), top.join("mine"), top.join("theirs"));
        std::fs::create_dir_all(&bare).unwrap();
        run(&bare, &["init", "-q", "--bare", "-b", "release", "."]);
        std::fs::create_dir_all(&mine).unwrap();
        run(&mine, &["init", "-q", "-b", "release", "."]);
        run(&mine, &["config", "user.name", "Mine"]);
        run(&mine, &["config", "user.email", "mine@example.invalid"]);
        run(&mine, &["remote", "add", "origin", bare.to_str().unwrap()]);
        write(
            &mine,
            "charter.toml",
            "[plane]\nname = \"fixture\"\nbranch = \"release\"\n",
        );
        for (file, text) in seed {
            write(&mine, file, text);
        }
        commit(&mine, "seed");
        run(&mine, &["push", "-q", "origin", "release"]);
        run(
            &top,
            &[
                "clone",
                "-q",
                bare.to_str().unwrap(),
                theirs.to_str().unwrap(),
            ],
        );
        run(&theirs, &["config", "user.name", "Theirs"]);
        run(&theirs, &["config", "user.email", "theirs@example.invalid"]);
        Two {
            _dir: dir,
            bare,
            mine,
            theirs,
        }
    }

    pub(in crate::planegit) fn land_theirs(&self, message: &str) {
        commit(&self.theirs, message);
        run(&self.theirs, &["push", "-q", "origin", "release"]);
        run(&self.mine, &["fetch", "-q", "origin"]);
    }

    pub(in crate::planegit) fn head(&self) -> String {
        run(&self.mine, &["rev-parse", "HEAD"])
    }
}
