// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-141: the automatic deleter deletes only what a mark allows**: an entry whose mark has
//! `removed`, no `deleted` and is not set aside, or a `cleared` mark's entries its
//! `clearing_entry` lines name. An unmarked folder in the trash survives every run and is
//! listed with its size and a command; a `delete_asked` mark is left to its own path; a mark not
//! yet `removed` is left; a `cleared` mark's unnamed entry stays.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

use purlis_core::sweep::child;
use purlis_core::sweep::trash;
use purlis_core::sweep::{Ended, Step, StepKind};

use super::{Bench, ts};

#[test]
fn the_deleter_takes_only_what_a_mark_allows() {
    purlis_core::unsteered!();

    // A removed entry, then a folder planted in the trash under a ULID no record names:
    // three runs leave the planted one, which is the one leftover.
    let bench = Bench::new(&["done"]);
    let (swept, mark) = bench.remove("done");
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    let planted = super::fresh();
    let at = bench.state.join("trash").join(planted.to_string());
    std::fs::create_dir_all(at.join("work")).unwrap();
    std::fs::write(at.join("work/notes.md"), "twelve bytes").unwrap();
    for run in 0..3 {
        let out = bench.child(planted);
        assert_eq!(out.code, child::REFUSED, "run {run}: {}", out.said);
        assert!(at.join("work/notes.md").is_file(), "run {run}");
    }
    let left = trash::leftovers(
        &[&bench.state, &bench.project_state],
        &bench.state,
        bench.limits.manifest_depth,
    )
    .unwrap();
    assert_eq!(left.len(), 1, "only the planted one: {left:?}");
    assert_eq!(left[0].path, at);
    assert_eq!(left[0].bytes, Some(12));
    assert!(left[0].command.starts_with("rm -rf -- "), "{left:?}");
    assert!(left[0].command.contains(&planted.to_string()), "{left:?}");

    // The person asked for Delete it…: its own path, never the child's.
    bench.append(mark, Step::DeleteAsked { ts: ts() });
    let out = bench.child(mark);
    assert!(matches!(out.ended, Some(Ended::Nothing(_))), "{out:?}");
    assert!(bench.entry(mark, "done").is_dir(), "{out:?}");
    assert!(!bench.kinds(mark).contains(&StepKind::Deleted));

    // A mark not yet removed: nothing.
    let bench = Bench::new(&["done"]);
    let (_, mark) = bench.remove("done");
    let entry = bench.entry(mark, "done");
    let without = bench.state.join("removing").join(format!("{mark}.jsonl"));
    let lines = std::fs::read_to_string(&without).unwrap();
    let kept: String = lines
        .lines()
        .filter(|line| !line.contains("\"step\":\"removed\""))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(&without, kept).unwrap();
    let out = bench.child(mark);
    assert_eq!(
        out.ended,
        Some(Ended::Nothing("it is not removed yet".to_owned())),
        "{out:?}"
    );
    assert!(entry.is_dir());

    // A cleared mark: the entries its clearing_entry lines name go, an unnamed one stays.
    let bench = Bench::new(&[]);
    let mark = super::fresh();
    let folder = bench.state.join("trash").join(mark.to_string());
    for name in ["target", "dist", "notes"] {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join("a"), "1234").unwrap();
    }
    std::fs::set_permissions(
        bench.state.join("trash"),
        std::fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    let id = |name: &str| {
        let meta = std::fs::symlink_metadata(folder.join(name)).unwrap();
        (meta.dev(), meta.ino())
    };
    bench.append(
        mark,
        Step::Clearing {
            ts: ts(),
            ws: bench.f.ws.clone(),
            repo: bench.f.repo.clone(),
            piece: "done".to_owned(),
            line: None,
        },
    );
    for name in ["target", "dist"] {
        let (dev, ino) = id(name);
        bench.append(
            mark,
            Step::ClearingEntry {
                path: name.to_owned(),
                dev,
                ino,
                bytes: None,
                in_place: false,
            },
        );
    }
    bench.append(mark, Step::Cleared { ts: ts(), bytes: 8 });
    let out = bench.child(mark);
    assert_eq!(out.ended, Some(Ended::Deleted(8)), "{out:?}");
    assert!(!folder.join("target").exists());
    assert!(!folder.join("dist").exists());
    assert!(
        folder.join("notes/a").is_file(),
        "an entry no line names stays"
    );
}
