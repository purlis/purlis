// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The generated project: the same seed gives the same project, and purlis-core reads it as
//! a project of that size.

use std::collections::BTreeMap;
use std::path::Path;

use scale_project::{Plan, Size, generate};

fn plan(seed: u64) -> Plan {
    Plan {
        seed,
        size: Size::small(),
        at: purlis_core::wallclock::day(2026, 11, 6)
            .map(|day| day.at(12, 0, 0, 0))
            .expect("a moment"),
    }
}

/// Every file under `root`, by its path relative to it, with its bytes.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).expect("a readable directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(root, &path, into);
            } else {
                let name = path.strip_prefix(root).expect("under the root");
                into.insert(
                    name.to_string_lossy().into_owned(),
                    std::fs::read(&path).expect("a readable file"),
                );
            }
        }
    }
    let mut into = BTreeMap::new();
    walk(root, root, &mut into);
    into
}

fn generated(seed: u64) -> (tempfile::TempDir, BTreeMap<String, Vec<u8>>) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    generate(&plan(seed), dir.path()).expect("the project is written");
    let files = tree(dir.path());
    (dir, files)
}

#[test]
fn the_same_seed_writes_the_same_project_byte_for_byte() {
    let (_one, first) = generated(5497);
    let (_two, second) = generated(5497);
    assert!(
        first.len() > 50,
        "a project of a few files: {:?}",
        first.keys()
    );
    assert_eq!(
        first.keys().collect::<Vec<_>>(),
        second.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in &first {
        assert_eq!(Some(bytes), second.get(name), "{name} differs");
    }
}

#[test]
fn a_different_seed_writes_a_different_project() {
    let (_one, first) = generated(5497);
    let (_two, second) = generated(5498);
    assert_ne!(first, second);
}

#[test]
fn purlis_core_reads_the_project_at_the_size_planned() {
    use purlis_core::workspaces::Plane;

    let dir = tempfile::tempdir().expect("a temporary directory");
    let root = dir.path();
    let plan = plan(5497);
    generate(&plan, root).expect("the project is written");
    let size = plan.size;

    let model = purlis_core::planemodel::Model::read(root);
    assert_eq!(
        model.rows().expect("workspaces listed").count(),
        size.workspaces
    );
    let personas = model.personas().expect("personas listed");
    assert_eq!(
        personas
            .iter()
            .filter(|name| !name.starts_with('_'))
            .count(),
        size.personas,
        "{personas:?}"
    );

    let plane = Plane::open(root);
    let (mut memories, mut todos, mut sessions) = (0, 0, 0);
    for name in plane.workspaces().expect("workspaces") {
        assert!(plane.is_live(&name), "{name} is LIVE");
        let workspace = plane.workspace(&name).expect("a workspace");
        memories += workspace.memories().expect("memories").len();
        todos += workspace.todos().expect("todos").len();
        sessions += purlis_core::sessionrecord::list(
            root,
            &purlis_core::active::Place::Workspace(name.clone()),
        )
        .len();
        let (missing, unlisted) =
            purlis_core::memstore::index_drift(root, &workspace.dir().join("memory"))
                .expect("its memory is readable");
        assert!(
            missing.is_empty() && unlisted.is_empty(),
            "{name}'s index drifts"
        );
    }
    assert_eq!(memories, size.workspace_memories);
    assert_eq!(todos, size.todos_per_workspace * size.workspaces);
    assert_eq!(sessions, size.sessions_per_workspace * size.workspaces);

    let in_personas: usize = personas
        .iter()
        .filter(|name| !name.starts_with('_'))
        .map(|name| purlis_core::personas::memory_count(root, name))
        .sum();
    assert_eq!(in_personas, size.persona_memories);
    assert_eq!(
        purlis_core::personas::memory_count(root, "_shared"),
        size.shared_memories
    );

    let records = purlis_core::dispatchrecord::list(root);
    assert_eq!(records.len(), size.dispatches);
    assert_eq!(
        records.iter().filter(|record| record.running()).count(),
        size.running_dispatches
    );
}

#[test]
fn every_text_of_the_project_is_masked_as_asking_the_scanner_whole_and_by_line_masked_it() {
    // The index reads a text's secrets whole and a line at a time in one call (#5672); it must
    // flag exactly what asking `leak_spans` each time flagged, on what the scale run indexes.
    use purlis_core::secretshape::{leak_spans, leak_spans_whole_and_by_line};
    let (_dir, files) = generated(5497);
    let mut texts = 0;
    for (name, bytes) in &files {
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        let mut asked = leak_spans(text);
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            asked.extend(
                leak_spans(line)
                    .into_iter()
                    .map(|(span, kind)| (span.start + at..span.end + at, kind)),
            );
            at += line.len();
        }
        assert_eq!(leak_spans_whole_and_by_line(text), asked, "{name}");
        texts += 1;
    }
    assert!(texts > 50, "{texts} texts read");
}

/// What seed 5497 wrote at 2026-11-06 12:00 when its times were chrono's (#7089), file by file:
/// `generated.sha256`, one `<sha256>  <path>` line each, as `shasum -a 256` writes them. A change
/// of time crate, or of anything else, that moves one byte of a record names that record here.
/// Set `SCALE_PROJECT_BLESS=1` to write the file from this build instead, then read its diff.
/// In a sandboxed chat (`PURLIS_SANDBOXED=1`) no `workspace.json` is written (#2046), so bless
/// and compare with `PURLIS_SANDBOXED=0`, as CI and a person's machine run.
#[test]
fn a_project_is_written_with_the_bytes_it_had_before_the_move_to_jiff() {
    use sha2::{Digest, Sha256};
    let (_dir, files) = generated(5497);
    let written: String = files
        .iter()
        .map(|(name, bytes)| {
            let hex: String = Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!("{hex}  {name}\n")
        })
        .collect();
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/generated.sha256");
    if purlis_core::bless::var("SCALE_PROJECT_BLESS").is_some() {
        std::fs::write(&kept, &written).expect("the digests are written");
    }
    let before = std::fs::read_to_string(&kept).expect("the digests chrono's build wrote");
    let differs: Vec<&str> = written
        .lines()
        .filter(|line| !before.lines().any(|kept| kept == *line))
        .chain(
            before
                .lines()
                .filter(|line| !written.lines().any(|now| now == *line)),
        )
        .collect();
    assert!(differs.is_empty(), "moved or missing: {differs:#?}");
}
