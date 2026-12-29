// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-150**: a clearing that dies after any line of its mark, or after any rename, is finished
//! by one recovery and the deleting child: exactly the outputs recorded and renamed are deleted,
//! the rest stay where they are, an entry planted beside them stays, recovery renames nothing,
//! and one Removed line says it where something went. A second recovery has nothing to do.

use std::fs::File;
use std::io;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::sweep::intent::{RealDisk, StateRecords, Volume};
use purlis_core::sweep::{Ended, Recovered, StepKind};
use purlis_same_user::PrivateDirectory;

use super::{Ask, Bench, DIES, Scripted};

/// **A disk on which the process dies just after its `after`th line is synced.**
struct Dying {
    after: usize,
    synced: AtomicUsize,
}

impl Volume for Dying {
    fn append(&self, file: &File, bytes: &[u8]) -> io::Result<()> {
        RealDisk.append(file, bytes)
    }
    fn sync_data(&self, file: &File) -> io::Result<()> {
        RealDisk.sync_data(file)?;
        let synced = self.synced.fetch_add(1, Ordering::SeqCst) + 1;
        assert_ne!(synced, self.after, "the process died after a line");
        Ok(())
    }
    fn sync_dir(&self, dir: &PrivateDirectory) -> io::Result<()> {
        RealDisk.sync_dir(dir)
    }
    fn put(&self, dir: &PrivateDirectory, name: &str, bytes: &[u8]) -> io::Result<()> {
        RealDisk.put(dir, name, bytes)
    }
    fn remove(&self, dir: &PrivateDirectory, name: &str) -> io::Result<()> {
        RealDisk.remove(dir, name)
    }
}

const OUTPUTS: [&str; 2] = ["target", "node_modules"];

/// A clearing of both outputs that dies after line `line`, or at `renames`' [`DIES`]; what one
/// recovery and the child then make of it. `went` is how many of the outputs had moved.
fn died(line: usize, renames: &[i32], went: usize) {
    let said = format!("line {line}, renames {renames:?}");
    let mut bench = Bench::built(&OUTPUTS);
    bench.rename = Scripted::answering(renames);
    let paths = OUTPUTS.map(|below| bench.at("one").join(below));
    let now = bench.later();
    let sizes = bench.sizes("one", &[("target", 1000), ("node_modules", 500)]);
    let dying = StateRecords::on(
        &bench.state,
        Arc::new(Dying {
            after: line,
            synced: AtomicUsize::new(0),
        }),
        64,
    )
    .with_project(&bench.project_state)
    .with_plane(&bench.plane);
    let ran = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let ask = Ask {
            sizes: Some(&sizes),
            ..Ask::default()
        };
        bench.clear_in(&dying, "one", &ask, &paths, now)
    }));
    assert!(ran.is_err(), "{said}: it finished");
    let there = |paths: &[PathBuf; 2]| paths.iter().filter(|p| p.is_dir()).count();
    assert_eq!(there(&paths), 2 - went, "{said}");
    assert!(bench.handed().is_empty());
    // Something no line names, in its mark's folder where there is one.
    let (mark, _) = bench.marks().remove(0);
    let folder = bench.state.join("trash").join(mark.id.to_string());
    let planted = folder.is_dir().then(|| folder.join("planted"));
    if let Some(planted) = &planted {
        std::fs::create_dir(planted).unwrap();
    }
    let renamed = bench.rename.renamed.lock().unwrap().len();

    bench.recover(&bench.records, now);

    assert_eq!(bench.kinds().last(), Some(&StepKind::Cleared), "{said}");
    assert_eq!(there(&paths), 2 - went, "{said}: it moves nothing");
    assert_eq!(bench.rename.renamed.lock().unwrap().len(), renamed);
    let lines: Vec<_> = bench.removed(now).iter().map(|l| l.bytes_freed).collect();
    let freed = match went {
        0 => vec![],
        1 => vec![Some(1000)],
        _ => vec![Some(1500)],
    };
    assert_eq!(lines, freed, "{said}");

    // Handed to the child, which deletes only what the lines name and the trash holds.
    assert_eq!(bench.handed(), [mark.id], "{said}");
    let bytes = u64::try_from(went * 4).unwrap();
    let out = bench.child(mark.id, now);
    assert_eq!(out.ended, Some(Ended::Deleted(bytes)), "{said}: {out:?}");
    assert_eq!(there(&paths), 2 - went, "{said}");
    if let Some(planted) = &planted {
        assert!(planted.is_dir(), "{said}: what no line names stays");
    }
    assert_eq!(
        bench.recover(&bench.records, now),
        Recovered::default(),
        "{said}"
    );
    assert_eq!(bench.removed(now).len(), usize::from(went > 0), "{said}");
}

#[test]
fn a_clearing_rolls_forward_from_a_stop_after_every_write() {
    purlis_core::unsteered!();
    // `clearing`; each `clearing_entry`, before its rename; `cleared`.
    died(1, &[], 0);
    died(2, &[], 0);
    died(3, &[], 1);
    died(4, &[], 2);
    // After each rename.
    died(usize::MAX, &[DIES], 1);
    died(usize::MAX, &[0, DIES], 2);
}

#[test]
fn a_clearing_whose_removed_line_was_written_and_never_handed_on_is_handed_on_once() {
    purlis_core::unsteered!();
    let bench = Bench::built(&OUTPUTS);
    let now = bench.later();
    let cleared = bench.clear(&Ask::default(), &[bench.at("one").join("target")], now);
    assert_eq!(cleared.entries.len(), 1, "{cleared:?}");
    let handed = bench.handed();

    // The app died before the child ran: the next recovery hands the mark on again, and writes
    // no second line.
    bench.recover(&bench.records, now);
    assert_eq!(bench.handed(), handed);
    assert_eq!(bench.removed(now).len(), 1);
    assert_eq!(bench.child(handed[0], now).ended, Some(Ended::Deleted(4)));
}
