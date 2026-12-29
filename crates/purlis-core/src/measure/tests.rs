// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::io::{BufRead, Cursor};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::sizes::{FolderSizes, Sizes};
use super::*;
use crate::background::{Background, Platform, Spawn};
use crate::forklock::counting;
use crate::pieces::Who;
use crate::sweep::Folder;
use crate::testgit;

/// The real `du`, as the app's `Measure` runs it: through the background class.
struct Du;

impl Measure for Du {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        du::walk(&Background::here(), paths)
    }
}

/// A start that runs nothing: it hands `out` to the reader and answers `code`.
struct Printing {
    out: &'static str,
    code: i32,
}

impl Spawn for Printing {
    fn run(
        &self,
        _: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> std::io::Result<Option<i32>> {
        read(&mut Cursor::new(self.out.as_bytes()));
        Ok(Some(self.code))
    }
}

/// `Measure` over `du::walk` with `spawn` in place of the real start.
struct Printed<'a>(&'a dyn Spawn);

impl Measure for Printed<'_> {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        du::walk(&Background::new(Platform::Linux, self.0), paths)
    }
}

fn mkdirs(at: &Path, dirs: &[&str]) {
    for dir in dirs {
        std::fs::create_dir_all(at.join(dir)).unwrap();
    }
}

fn files(at: &Path, files: &[&str]) {
    for file in files {
        std::fs::write(at.join(file), "").unwrap();
    }
}

/// `bytes` of data at `at`.
fn sized(at: &Path, bytes: usize) {
    std::fs::write(at, vec![7u8; bytes]).unwrap();
}

#[test]
fn each_build_output_kind_is_found_at_any_depth_and_cc_writes_never_goes() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    mkdirs(
        &folder,
        &[
            "target",
            "node_modules",
            "dist",
            "a/b/target",
            "a/b/node_modules",
            "a/b/dist",
            ".claude/.cc-writes",
            "results",
            "lone/target",
        ],
    );
    files(
        &folder,
        &[
            "Cargo.toml",
            "package.json",
            "a/b/Cargo.toml",
            "a/b/package.json",
            ".env",
        ],
    );
    // As `git status --porcelain --ignored=matching` names them.
    let ignored: Vec<String> = [
        "target/",
        "node_modules/",
        "dist/",
        "a/b/target/",
        "a/b/node_modules/",
        "a/b/dist/",
        ".claude/.cc-writes/",
        "results/",
        "lone/target/",
        ".env",
    ]
    .map(str::to_owned)
    .to_vec();

    let found = build_outputs_in(&folder, &ignored);

    assert_eq!(
        found,
        vec![
            (folder.join("target"), Kind::Target),
            (folder.join("node_modules"), Kind::NodeModules),
            (folder.join("dist"), Kind::Dist),
            (folder.join("a/b/target"), Kind::Target),
            (folder.join("a/b/node_modules"), Kind::NodeModules),
            (folder.join("a/b/dist"), Kind::Dist),
            (folder.join(".claude/.cc-writes"), Kind::Harness),
        ],
        "each kind at depth 1 and 3; a person's results/, a target/ beside no Cargo.toml and a \
         file are not build outputs"
    );
    for (path, kind) in &found {
        assert_eq!(
            kind.clears(),
            !path.ends_with(".claude/.cc-writes"),
            "only .cc-writes is never cleared: {path:?}"
        );
    }
}

/// A plane with workspace `alpha` holding the clone `api`, one commit in, which ignores
/// `target/`, and one folder `lane` cut in it holding a `target/` beside its `Cargo.toml`.
fn a_plane_with_a_built_folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let clone = plane.join("workspaces/alpha/api");
    std::fs::create_dir_all(&clone).unwrap();
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Tester"],
        &["config", "user.email", "t@e.invalid"],
        &["config", "commit.gpgsign", "false"],
    ] {
        assert!(testgit::run(&clone, args).ok());
    }
    std::fs::write(clone.join("Cargo.toml"), "[package]\n").unwrap();
    std::fs::write(clone.join(".gitignore"), "target/\n").unwrap();
    assert!(testgit::run(&clone, &["add", "."]).ok());
    assert!(testgit::run(&clone, &["commit", "-q", "-m", "one"]).ok());
    let code = crate::piececmd::add(
        &plane,
        "alpha",
        "api",
        "lane",
        None,
        Some(crate::piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0);
    let folder = crate::worktree::path_for(&plane, "alpha", "api", "lane").unwrap();
    std::fs::create_dir_all(folder.join("target/debug")).unwrap();
    sized(&folder.join("target/debug/app"), 64 * 1024);
    (dir, plane, folder)
}

fn gits(tally: &counting::Tally) -> usize {
    tally
        .programs
        .iter()
        .filter(|argv| {
            let program = argv.split(' ').next().unwrap_or_default();
            program == "git" || program.ends_with("/git")
        })
        .count()
}

/// The starts of exactly one `du` walk: the walk in the background class, or, where this
/// machine refuses the class (a sandbox that denies `setpriority` makes `taskpolicy` exit 70),
/// the refused wrapper and then the same `du` plain. Nothing else may have started.
fn assert_one_walk(tally: &counting::Tally) {
    let du = |argv: &String| argv.starts_with("du ");
    let wrapped = |argv: &String| {
        argv.starts_with("/usr/sbin/taskpolicy -b du ")
            || argv.starts_with("ionice -t -c3 nice -n 19 du ")
    };
    match &tally.programs[..] {
        [one] => assert!(wrapped(one), "one walk, in the background class: {one}"),
        [refused, plain] => {
            assert!(wrapped(refused) && du(plain), "{:?}", tally.programs);
            assert!(
                refused.ends_with(plain.as_str()),
                "the same walk, plain: {:?}",
                tally.programs
            );
        }
        other => panic!("exactly one walk: {other:?}"),
    }
    assert_eq!(tally.started, tally.programs.len());
}

#[cfg(unix)]
#[test]
fn measuring_a_folder_after_a_sweep_starts_no_git() {
    crate::unsteered!();
    let (_dir, plane, folder) = a_plane_with_a_built_folder();

    counting::counted(|| {
        let scope = counting::carried();
        // The sweep's own `--ignored` reading of the folder, as it reads it: the clone's check,
        // `git::run`'s read of the folder's config, and the one `git status --ignored`.
        let reading = crate::worktree::standing::ignored(&plane, "alpha", "api", "lane")
            .unwrap()
            .unwrap()
            .unwrap();
        let swept = scope.snapshot();
        assert_eq!(gits(&swept), 3, "the reading, the control: {swept:?}");
        assert_eq!(swept.started, 3, "{swept:?}");

        let measured = super::folder(&Du, &folder, &build_outputs_in(&folder, &reading));

        let measuring = scope.snapshot().since(&swept);
        assert_eq!(
            gits(&measuring),
            0,
            "the measure starts no git: {measuring:?}"
        );
        assert_one_walk(&measuring);
        assert_eq!(measured.outputs.len(), 1);
        assert!(measured.build_outputs_kb().is_some_and(|kb| kb >= 64));

        // `build_outputs` reads the folder itself with that same reading, never at_risk's whole
        // one (eleven git starts).
        let before = scope.snapshot();
        let named = build_outputs(&plane, "alpha", "api", "lane").unwrap();
        let reading_it = scope.snapshot().since(&before);
        assert_eq!(named, vec![(folder.join("target"), Kind::Target)]);
        assert_eq!(gits(&reading_it), 3, "{reading_it:?}");
        assert_eq!(reading_it.started, 3, "{reading_it:?}");
        let statuses = reading_it
            .programs
            .iter()
            .filter(|argv| argv.contains(" status --porcelain"))
            .count();
        assert_eq!(statuses, 1, "{reading_it:?}");
    });
}

#[test]
fn the_harness_kind_is_never_cleared_or_counted_as_can_go() {
    for kind in [Kind::Target, Kind::NodeModules, Kind::Dist, Kind::Other] {
        assert!(kind.clears() && kind.can_go(), "{kind:?}");
    }
    assert!(!Kind::Harness.clears());
    assert!(!Kind::Harness.can_go());

    let measured = Measured {
        total_kb: Some(1000),
        outputs: vec![
            (PathBuf::from("/f/target"), Kind::Target, Some(100)),
            (
                PathBuf::from("/f/.claude/.cc-writes"),
                Kind::Harness,
                Some(7),
            ),
        ],
    };
    assert_eq!(
        measured.can_go_kb(),
        Some(100),
        "the harness's 7 KiB never can go"
    );
    assert_eq!(measured.build_outputs_kb(), Some(107), "the figures see it");
    assert_eq!(measured.checkout_kb(), Some(893));
    // What the sizes file and the model keep as build outputs is what can go (D2, C36): the
    // harness's never adds to `can_go_build_outputs`.
    assert_eq!(measured.sizes(5).build_outputs, Some(100 * 1024));
}

#[test]
fn a_du_that_exits_1_still_yields_the_figures_it_printed() {
    let folder = PathBuf::from("/p/lane");
    let target = folder.join("app/src-tauri/target");
    let node = folder.join("node_modules");
    let outputs = [
        (target.clone(), Kind::Target),
        (node.clone(), Kind::NodeModules),
    ];
    assert_eq!(
        du::args(&folder, &[target.clone(), node.clone()]),
        ["-kxP", "-d", "3", "--", "/p/lane"].map(std::ffi::OsString::from),
        "one walk, as deep as the deepest output, following no link and staying on one disk"
    );

    // A file vanished mid-walk: `du` says so on stderr, exits 1, and printed the rest.
    let partial = Printing {
        out: "12\t/p/lane/app/src-tauri/target/debug\n\
              800\t/p/lane/app/src-tauri/target\n\
              812\t/p/lane/app/src-tauri\n\
              9\t/p/lane/app/src\n\
              1200\t/p/lane\n",
        code: 1,
    };
    let measured = super::folder(&Printed(&partial), &folder, &outputs);
    assert_eq!(measured.total_kb, Some(1200));
    assert_eq!(
        measured.outputs,
        vec![
            (target.clone(), Kind::Target, Some(800)),
            (node.clone(), Kind::NodeModules, None),
        ],
        "a missing line is unmeasured, never 0"
    );
    assert_eq!(
        measured.checkout_kb(),
        None,
        "nor is the checkout, while one is unmeasured"
    );

    let whole = Printing {
        out: "800\t/p/lane/app/src-tauri/target\n\
              300\t/p/lane/node_modules\n\
              1200\t/p/lane\n",
        code: 1,
    };
    let measured = super::folder(&Printed(&whole), &folder, &outputs);
    assert_eq!(measured.build_outputs_kb(), Some(1100));
    assert_eq!(
        measured.checkout_kb(),
        Some(100),
        "the root less the outputs"
    );
}

#[cfg(unix)]
#[test]
fn a_hard_linked_file_inside_one_folder_is_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    mkdirs(&folder, &["target/debug", "target/release"]);
    sized(&folder.join("target/debug/app"), 1024 * 1024);
    std::fs::hard_link(
        folder.join("target/debug/app"),
        folder.join("target/release/app"),
    )
    .unwrap();
    let paths = [folder.clone(), folder.join("target")];

    for (by, figures) in [
        ("du", Du.kb(&paths)),
        ("the fake", WalkingMeasure::default().kb(&paths)),
    ] {
        for figure in figures {
            let kb = figure.unwrap_or_else(|| panic!("{by} measured it"));
            assert!(
                (1024..1024 + 512).contains(&kb),
                "{by}: one MiB counted once, not twice: {kb} KiB"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn du_reads_one_walk_per_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap().join("lane");
    mkdirs(
        &folder,
        &["app/src-tauri/target/debug", "node_modules/x", "src"],
    );
    sized(&folder.join("app/src-tauri/target/debug/app"), 256 * 1024);
    std::fs::hard_link(
        folder.join("app/src-tauri/target/debug/app"),
        folder.join("app/src-tauri/target/debug/app.linked"),
    )
    .unwrap();
    sized(&folder.join("node_modules/x/index.js"), 64 * 1024);
    sized(&folder.join("src/main.rs"), 16 * 1024);
    let gone = folder.join("dist");
    let paths = [
        folder.clone(),
        folder.join("app/src-tauri/target"),
        folder.join("node_modules"),
        gone.clone(),
    ];

    let (figures, tally) = counting::counted(|| Du.kb(&paths));

    println!(
        "du over {}: {figures:?}, started {:?}",
        folder.display(),
        tally.programs
    );
    assert_one_walk(&tally);
    let [Some(root), Some(target), Some(node), missing] = figures[..] else {
        panic!("the folder and both outputs are measured: {figures:?}");
    };
    assert_eq!(missing, None, "a path not there is unmeasured");
    assert!(
        (256..256 + 64).contains(&target),
        "the link counted once: {target}"
    );
    assert!((64..64 + 32).contains(&node), "{node}");
    assert!(
        root >= target + node + 16,
        "the root holds them all: {root}"
    );
    assert!(root < target + node + 16 + 128, "and the link once: {root}");
}

#[cfg(unix)]
#[test]
fn free_space_is_read_with_statfs_on_macos_and_statvfs_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let (free, size) = volume::free(dir.path()).unwrap();

    // `df -kP`, which reads the same call, as the independent figure.
    let out = crate::forklock::output(Command::new("df").arg("-kP").arg(dir.path())).unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1).unwrap();
    let words: Vec<u64> = line
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();
    let (blocks, available) = (words[0], words[2]);
    println!(
        "{} on {}: free {free} of {size} bytes; df: {available} of {blocks} KiB",
        if cfg!(target_os = "macos") {
            "statfs"
        } else {
            "statvfs"
        },
        dir.path().display()
    );
    assert_eq!(size, blocks * 1024, "the size is df's");
    let drift = free.abs_diff(available * 1024);
    assert!(
        drift < 256 * 1024 * 1024,
        "free is df's, give or take a write: {drift}"
    );
}

#[cfg(unix)]
#[test]
fn a_restart_shows_sizes_before_any_du() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let lane = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "lane".to_owned(),
    };
    let kept = FolderSizes {
        total: Some(1_400_000_000),
        build_outputs: Some(1_000_000_000),
        measured_at: 1_764_000_000_000,
        dirty: false,
    };
    let mut sizes = Sizes::load(data.path(), project.path());
    sizes.set(lane.clone(), kept);
    sizes.mark_dirty(&lane);
    sizes.save().unwrap();

    let ((restarted, tally), _) = counting::counted(|| {
        let scope = counting::carried();
        let restarted = Sizes::load(data.path(), project.path());
        let loading = scope.snapshot();
        // The control, in the same scope: a measure does start its walk.
        Du.kb(&[project.path().to_path_buf()]);
        let measuring = scope.snapshot().since(&loading);
        assert_one_walk(&measuring);
        (restarted, loading)
    });

    assert_eq!(
        restarted.get(&lane),
        Some(&FolderSizes {
            dirty: true,
            ..kept
        }),
        "the kept figures, and that the folder is still due"
    );
    assert_eq!(tally.started, 0, "answered with no du: {tally:?}");
    let file = Sizes::dir(data.path(), project.path()).join("sizes.json");
    assert!(file.starts_with(data.path().join("folder-sizes")));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("mtime"), "never keyed by mtime: {text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "the user's alone: {mode:o}");
    }
}

/// What a clearing says it freed (#8206) is each build output's own figure, kept through a
/// restart; an output that was not measured has none, and a folder that went takes its own.
#[cfg(unix)]
#[test]
fn each_build_outputs_own_size_is_kept_through_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let lane = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "lane".to_owned(),
    };
    let measured = Measured {
        total_kb: Some(9),
        outputs: vec![
            (PathBuf::from("/f/target"), Kind::Target, Some(4)),
            (PathBuf::from("/f/app/target"), Kind::Target, None),
        ],
    };
    let mut sizes = Sizes::load(data.path(), project.path());
    sizes.set_outputs(&lane, measured.output_bytes(std::path::Path::new("/f")));
    sizes.set(lane.clone(), measured.sizes(5));
    sizes.save().unwrap();

    let mut restarted = Sizes::load(data.path(), project.path());

    assert_eq!(restarted.output(&lane, "target"), Some(4096));
    assert_eq!(restarted.output(&lane, "app/target"), None);
    restarted.forget(&lane);
    assert_eq!(restarted.output(&lane, "target"), None);
}

#[cfg(unix)]
#[test]
fn a_moved_project_starts_with_no_sizes() {
    let data = tempfile::tempdir().unwrap();
    let projects = tempfile::tempdir().unwrap();
    let was = projects.path().join("was");
    std::fs::create_dir(&was).unwrap();
    let lane = Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "lane".to_owned(),
    };
    let mut sizes = Sizes::load(data.path(), &was);
    sizes.set(
        lane.clone(),
        FolderSizes {
            total: Some(7),
            build_outputs: None,
            measured_at: 1,
            dirty: false,
        },
    );
    sizes.save().unwrap();
    assert!(Sizes::load(data.path(), &was).get(&lane).is_some());

    let now = projects.path().join("now");
    std::fs::rename(&was, &now).unwrap();

    assert_eq!(Sizes::load(data.path(), &now).folders().count(), 0);
}

#[test]
fn an_unmeasured_folder_keeps_no_size_never_zero() {
    let measured = Measured {
        total_kb: None,
        outputs: Vec::new(),
    };
    let sizes = measured.sizes(5);
    assert_eq!(sizes.total, None);
    assert_eq!(
        sizes.build_outputs,
        Some(0),
        "no build outputs is a known 0"
    );
    let measured = Measured {
        total_kb: Some(2),
        outputs: vec![(PathBuf::from("/f/target"), Kind::Target, None)],
    };
    assert_eq!(measured.sizes(5).total, Some(2048));
    assert_eq!(measured.sizes(5).build_outputs, None);
}

#[cfg(unix)]
#[test]
fn a_sizes_file_past_64_kib_reads_back_whole() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut sizes = Sizes::load(data.path(), project.path());
    // 800 folders with long names: well past the 64 KiB a credential file is held to.
    for n in 0..800 {
        sizes.set(
            Folder {
                ws: "smart-ide".to_owned(),
                repo: "purlis".to_owned(),
                piece: format!("repos-view-d1-build-outputs-and-du-folder-{n:04}-ayt8kbr7"),
            },
            FolderSizes {
                total: Some(253_000_000_000),
                build_outputs: Some(61_000_000_000),
                measured_at: 1_764_000_000_000,
                dirty: n % 2 == 0,
            },
        );
    }
    sizes.save().unwrap();
    let file = Sizes::dir(data.path(), project.path()).join(super::sizes::FILE);
    let written = std::fs::metadata(&file).unwrap().len();
    assert!(written > 64 * 1024, "{written} bytes");

    let restarted = Sizes::load(data.path(), project.path());

    assert_eq!(restarted, sizes, "every folder's figures came back");
}

#[cfg(unix)]
#[test]
fn a_sizes_file_past_what_a_start_reads_is_never_written() {
    // D28.13: a start reads at most 4 MiB, so a longer file is never written: it would only be
    // read as none, and logged, at every start.
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut sizes = Sizes::load(data.path(), project.path());
    let wide = "w".repeat(200);
    for n in 0..30_000 {
        sizes.set(
            Folder {
                ws: "alpha".into(),
                repo: "api".into(),
                piece: format!("{wide}-{n}"),
            },
            FolderSizes {
                total: Some(1),
                build_outputs: Some(0),
                measured_at: 5,
                dirty: false,
            },
        );
    }
    assert!(sizes.save().is_err(), "past 4 MiB, refused");
    assert_eq!(
        Sizes::load(data.path(), project.path()).folders().count(),
        0,
        "nothing written"
    );
}
