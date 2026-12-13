// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Packs written by hand** (#9112): the shapes `git pack-objects` never writes, a delta cycle
//! and a declared size of 2^40, and a delta chain of an exact depth, each written byte for byte as
//! git's pack format (version 2) and its index (version 2) say, so the reader's bounds are seen
//! against them. A read that does not answer within [`ANSWERS_WITHIN`] fails the test: a cycle
//! followed for ever is a hang, not a `None`.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use sha1::Digest as _;

use super::super::Commits;
use super::{MOST, a_clone};

/// How long a read may take before it counts as a hang.
const ANSWERS_WITHIN: Duration = Duration::from_secs(20);

/// One entry of a hand-made pack.
enum Entry {
    /// An object stored whole, its header declaring `declared` bytes (its data's own length
    /// where `None`).
    Whole {
        kind: u8,
        data: Vec<u8>,
        declared: Option<u64>,
    },
    /// A delta of the entry at index `base` of the same pack, by offset; `base` may be the
    /// entry itself, a distance of 0.
    Ofs { base: usize, delta: Vec<u8> },
    /// A delta of the object `base`, by id.
    Ref { base: gix::ObjectId, delta: Vec<u8> },
}

const COMMIT: u8 = 1;
const OFS_DELTA: u8 = 6;
const REF_DELTA: u8 = 7;

/// git's size varint in a delta's header: seven bits a byte, least first.
fn varint(mut n: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// A delta that makes `result` bytes from a base of `base` bytes: a copy of the base's first
/// `copy` bytes, then `insert`.
fn delta(base: u64, result: u64, copy: u16, insert: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(base, &mut out);
    varint(result, &mut out);
    if copy > 0 {
        let [low, high] = copy.to_le_bytes();
        out.extend_from_slice(&[0x80 | 0x10 | 0x20, low, high]);
    }
    for chunk in insert.chunks(127) {
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
    }
    out
}

/// An entry's header: its type and its declared size, four bits then seven a byte.
fn entry_header(kind: u8, size: u64) -> Vec<u8> {
    let mut out = vec![(kind << 4) | (size & 0x0f) as u8];
    let mut rest = size >> 4;
    while rest != 0 {
        *out.last_mut().unwrap() |= 0x80;
        out.push((rest & 0x7f) as u8);
        rest >>= 7;
    }
    out
}

/// An ofs-delta's distance back to its base, as git encodes it.
fn distance(mut n: u64) -> Vec<u8> {
    let mut out = vec![(n & 0x7f) as u8];
    n >>= 7;
    while n != 0 {
        n -= 1;
        out.push(0x80 | (n & 0x7f) as u8);
        n >>= 7;
    }
    out.reverse();
    out
}

fn deflated(data: &[u8]) -> Vec<u8> {
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(data).unwrap();
    out.finish().unwrap()
}

/// Writes `entries`, each under its id, as the clone's one pack and its index.
fn pack(clone: &Path, entries: Vec<(gix::ObjectId, Entry)>) {
    let mut pack = b"PACK".to_vec();
    pack.extend_from_slice(&2u32.to_be_bytes());
    pack.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    let mut offsets: Vec<u64> = Vec::new();
    let mut indexed = Vec::new();
    for (id, entry) in entries {
        let at = pack.len() as u64;
        offsets.push(at);
        let bytes = match entry {
            Entry::Whole {
                kind,
                data,
                declared,
            } => {
                let mut bytes = entry_header(kind, declared.unwrap_or(data.len() as u64));
                bytes.extend(deflated(&data));
                bytes
            }
            Entry::Ofs { base, delta } => {
                let mut bytes = entry_header(OFS_DELTA, delta.len() as u64);
                bytes.extend(distance(at - offsets[base]));
                bytes.extend(deflated(&delta));
                bytes
            }
            Entry::Ref { base, delta } => {
                let mut bytes = entry_header(REF_DELTA, delta.len() as u64);
                bytes.extend_from_slice(base.as_slice());
                bytes.extend(deflated(&delta));
                bytes
            }
        };
        let mut crc = flate2::Crc::new();
        crc.update(&bytes);
        indexed.push((id, crc.sum(), at as u32));
        pack.extend(bytes);
    }
    let checksum = sha1::Sha1::digest(&pack);
    pack.extend_from_slice(&checksum);

    indexed.sort_by_key(|(id, _, _)| *id);
    let mut idx = vec![0xff, b't', b'O', b'c'];
    idx.extend_from_slice(&2u32.to_be_bytes());
    for first in 0..=255u8 {
        let below = indexed
            .iter()
            .filter(|(id, _, _)| id.as_slice()[0] <= first);
        idx.extend_from_slice(&(below.count() as u32).to_be_bytes());
    }
    for (id, _, _) in &indexed {
        idx.extend_from_slice(id.as_slice());
    }
    for (_, crc, _) in &indexed {
        idx.extend_from_slice(&crc.to_be_bytes());
    }
    for (_, _, at) in &indexed {
        idx.extend_from_slice(&at.to_be_bytes());
    }
    idx.extend_from_slice(&checksum);
    let own = sha1::Sha1::digest(&idx);
    idx.extend_from_slice(&own);

    let name = format!("pack-{}", gix::ObjectId::from_bytes_or_panic(&checksum));
    let folder = clone.join(".git/objects/pack");
    std::fs::write(folder.join(format!("{name}.pack")), pack).unwrap();
    std::fs::write(folder.join(format!("{name}.idx")), idx).unwrap();
}

/// Points `branch` at `id` with a loose ref.
fn branch_at(clone: &Path, branch: &str, id: &gix::ObjectId) {
    std::fs::write(
        clone.join(".git/refs/heads").join(branch),
        format!("{id}\n"),
    )
    .unwrap();
}

/// A commit's text, of the empty tree, with `message`.
fn commit_text(message: &str) -> Vec<u8> {
    format!(
        "tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\n\
         author A <a@e.invalid> 1700000000 +0000\n\
         committer C <c@e.invalid> 1700000000 +0000\n\n{message}\n"
    )
    .into_bytes()
}

fn id_of(data: &[u8]) -> gix::ObjectId {
    gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::objs::Kind::Commit, data).unwrap()
}

/// `branch`'s last commit in a new pass over `clone`, read on its own thread: whether it was
/// read, or a panic if it does not answer within [`ANSWERS_WITHIN`].
fn read_in_time(clone: &Path, branch: &str, chain: Option<u32>) -> bool {
    let (clone, asked) = (clone.to_owned(), branch.to_owned());
    let (send, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let branch = asked;
        let commits = Commits::of(&clone, MOST);
        let commits = match chain {
            Some(chain) => commits.chain_at_most(chain),
            None => commits,
        };
        let _ = send.send(commits.last_commit(&branch).is_some());
    });
    answer
        .recv_timeout(ANSWERS_WITHIN)
        .unwrap_or_else(|_| panic!("{branch}: the read hangs"))
}

/// **A ref-delta cycle is refused, and in time** (#9112): two entries each a delta of the other.
#[test]
fn a_ref_delta_cycle_is_not_read_and_does_not_hang() {
    let (_dir, clone) = a_clone();
    let one = id_of(b"one");
    let two = id_of(b"two");
    let each = || delta(16, 16, 16, b"");
    pack(
        &clone,
        vec![
            (
                one,
                Entry::Ref {
                    base: two,
                    delta: each(),
                },
            ),
            (
                two,
                Entry::Ref {
                    base: one,
                    delta: each(),
                },
            ),
        ],
    );
    branch_at(&clone, "one", &one);
    assert!(!read_in_time(&clone, "one", None));
}

/// **An ofs-delta cycle is refused, and in time** (#9112): an ofs-delta points only back, so a
/// cycle is an entry that is its own base (a distance of 0), or one closed by a ref-delta.
#[test]
fn an_ofs_delta_cycle_is_not_read_and_does_not_hang() {
    let (_dir, clone) = a_clone();
    let own = id_of(b"own");
    let back = id_of(b"back");
    let forth = id_of(b"forth");
    let each = || delta(16, 16, 16, b"");
    pack(
        &clone,
        vec![
            (
                own,
                Entry::Ofs {
                    base: 0,
                    delta: each(),
                },
            ),
            (
                back,
                Entry::Ref {
                    base: forth,
                    delta: each(),
                },
            ),
            (
                forth,
                Entry::Ofs {
                    base: 1,
                    delta: each(),
                },
            ),
        ],
    );
    branch_at(&clone, "own", &own);
    branch_at(&clone, "forth", &forth);
    assert!(!read_in_time(&clone, "own", None), "its own base");
    assert!(
        !read_in_time(&clone, "forth", None),
        "closed by a ref-delta"
    );
}

/// **A chain of exactly the default depth is read, one deeper is not** (#9112,
/// [`crate::sweep::Limits::last_commit_chain`], 50): a whole commit and 51 ofs-deltas, each the
/// one before with a line added.
#[test]
fn a_chain_of_fifty_is_read_and_of_fifty_one_is_not() {
    let (_dir, clone) = a_clone();
    let chain = crate::sweep::Limits::default().last_commit_chain;
    assert_eq!(chain, 50, "the default this test is named for");
    let mut text = commit_text("Deep");
    let mut entries = vec![(
        id_of(&text),
        Entry::Whole {
            kind: COMMIT,
            data: text.clone(),
            declared: None,
        },
    )];
    for depth in 1..=chain as usize + 1 {
        let base = text.len() as u64;
        let line = format!("line {depth}\n");
        let d = delta(base, base + line.len() as u64, base as u16, line.as_bytes());
        text.extend_from_slice(line.as_bytes());
        entries.push((
            id_of(&text),
            Entry::Ofs {
                base: depth - 1,
                delta: d,
            },
        ));
        branch_at(&clone, &format!("d{depth}"), &entries[depth].0);
    }
    pack(&clone, entries);

    assert!(read_in_time(&clone, "d1", None), "the control: one deep");
    assert!(read_in_time(&clone, "d50", None), "exactly 50 deep");
    assert!(!read_in_time(&clone, "d51", None), "51 deep");
}

/// **A declared size of 2^40 is refused before anything that size is made** (#9112): a whole
/// commit that says it is, a delta whose result says it is, and a small delta of a base that
/// says it is. A read that tried to hold 1 TiB would abort the test.
#[test]
fn a_declared_size_of_two_to_the_forty_is_not_read() {
    let (_dir, clone) = a_clone();
    let huge = 1u64 << 40;
    let small = commit_text("Small");
    let whole = id_of(b"whole");
    let result = id_of(b"result");
    let base = id_of(b"base");
    let on_huge = id_of(&small);
    pack(
        &clone,
        vec![
            (
                whole,
                Entry::Whole {
                    kind: COMMIT,
                    data: small.clone(),
                    declared: Some(huge),
                },
            ),
            (
                result,
                Entry::Ofs {
                    base: 0,
                    delta: delta(huge, huge, 0, b"x"),
                },
            ),
            (
                base,
                Entry::Whole {
                    kind: COMMIT,
                    data: small.clone(),
                    declared: Some(huge),
                },
            ),
            (
                on_huge,
                Entry::Ofs {
                    base: 2,
                    delta: delta(huge, small.len() as u64, 0, &small),
                },
            ),
        ],
    );
    for (branch, id) in [
        ("whole", whole),
        ("result", result),
        ("base", base),
        ("on-huge", on_huge),
    ] {
        branch_at(&clone, branch, &id);
        assert!(!read_in_time(&clone, branch, None), "{branch}");
    }
}
