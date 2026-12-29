// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The name a held file had before it was moved** (ADR 0141): that name stays committed until the
//! file is settled, so no commit drops the file while its new name is held back.
//!
//! Asked of git once for every removed file, with its size, and only the texts that could match are
//! read, in one call. What a look found is remembered while neither side changes, so the standing's
//! next look reads no file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Stamp;
use super::blockedby::{HeldFile, HeldFor};
use crate::worktree::git;

/// The most removed files whose text is read for one held file, the likeliest first.
const TEXTS_ASKED: usize = 64;

/// The most text read of all of them.
const BYTES_ASKED: u64 = 64 << 20;

/// The shortest text that says two files are one by being wholly inside the other: a shorter one
/// (a heading alone) is in too many.
const TELLING: usize = 16;

/// The most paths one `git ls-tree` is handed.
const PATHS_AT_ONCE: usize = 256;

/// A file as `HEAD` has it.
struct Committed {
    object: String,
    size: u64,
}

/// What an answer was given for: each held file as it is on disk, and git's rows of the paths.
type Asked = (Vec<(String, Option<Stamp>)>, String);

/// The last answer for each project: the old name found for each held file.
type Answers = HashMap<PathBuf, (Asked, Vec<Option<String>>)>;

/// Names, in each of `files`, the one of `gone` it was before. In this order:
///
/// 1. A removed file of the same text: by git's own measure of a rename (half of the longer one),
///    or wholly inside the new one. One of the same file name goes first, then the most alike.
/// 2. The same file of a workspace whose folder is gone, for one in a workspace folder: a rename
///    of the workspace. Only where one such workspace had it.
/// 3. The only removed file of the same file name, where no other held file has that name.
///
/// A file `HEAD` has under its name already was moved there only where it is no longer like that
/// one, and then only the text says from where.
pub(super) fn name_before(root: &Path, files: &mut [HeldFile], gone: &[&String]) {
    // The allowlist is held under each of its names, so none of them is another file's old one.
    let gone: Vec<&str> = gone
        .iter()
        .map(|path| path.as_str())
        .filter(|path| !crate::scanallow::is_the_file(path))
        .collect();
    let mut files: Vec<&mut HeldFile> = files
        .iter_mut()
        .filter(|one| one.reason != HeldFor::Allowlist)
        .collect();
    if gone.is_empty() || files.is_empty() {
        return;
    }
    let paths: Vec<&str> = files.iter().map(|one| one.path.as_str()).collect();
    let Some((committed, rows)) = committed(root, paths.iter().chain(&gone).copied()) else {
        return;
    };
    let stamps: Vec<Option<Stamp>> = paths
        .iter()
        .map(|path| Stamp::of(&root.join(path)))
        .collect();
    let asked: Asked = (
        paths
            .iter()
            .map(|path| (*path).to_owned())
            .zip(stamps.iter().copied())
            .collect(),
        rows,
    );
    let found = answered(root, &asked).unwrap_or_else(|| {
        let found = pair(root, &paths, &gone, &committed);
        if stamps.iter().flatten().all(Stamp::settled) {
            answers().insert(root.to_path_buf(), (asked, found.clone()));
        }
        found
    });
    for (one, was) in files.iter_mut().zip(found) {
        one.was = was;
    }
}

fn answers() -> std::sync::MutexGuard<'static, Answers> {
    static ANSWERS: std::sync::OnceLock<std::sync::Mutex<Answers>> = std::sync::OnceLock::new();
    ANSWERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn answered(root: &Path, asked: &Asked) -> Option<Vec<Option<String>>> {
    answers()
        .get(root)
        .filter(|(before, _)| before == asked)
        .map(|(_, found)| found.clone())
}

/// Each of `paths` as `HEAD` has it, and git's rows as it printed them. `None` where git could not
/// say. Each path is itself and no pattern.
fn committed<'p>(
    root: &Path,
    paths: impl Iterator<Item = &'p str>,
) -> Option<(BTreeMap<String, Committed>, String)> {
    let paths: Vec<String> = paths.map(super::literally).collect();
    let (mut out, mut rows) = (BTreeMap::new(), String::new());
    for part in paths.chunks(PATHS_AT_ONCE) {
        let mut args = vec!["ls-tree", "-l", "-z", "--full-tree", "HEAD", "--"];
        args.extend(part.iter().map(String::as_str));
        let run = git::run(root, &args, git::READ).ok().filter(git::Run::ok)?;
        for row in run.out.split('\0') {
            let Some((meta, path)) = row.split_once('\t') else {
                continue;
            };
            let mut meta = meta.split_ascii_whitespace().skip(1);
            if let (Some("blob"), Some(object), Some(size)) =
                (meta.next(), meta.next(), meta.next())
                && let Ok(size) = size.parse()
            {
                let object = object.to_owned();
                out.insert(path.to_owned(), Committed { object, size });
            }
        }
        rows.push_str(&run.out);
    }
    Some((out, rows))
}

/// The old name of each of `paths` among `gone`.
fn pair(
    root: &Path,
    paths: &[&str],
    gone: &[&str],
    committed: &BTreeMap<String, Committed>,
) -> Vec<Option<String>> {
    let mut found: Vec<Option<String>> = vec![None; paths.len()];
    let mut taken: HashSet<&str> = HashSet::new();
    let own = |path: &str| committed.get(path);

    let texts: Vec<Option<Vec<u8>>> = paths.iter().map(|path| on_disk(root, path)).collect();
    let likely: Vec<Vec<&str>> = paths
        .iter()
        .zip(&texts)
        .map(|(path, text)| {
            let Some(text) = text else {
                return Vec::new();
            };
            let len = text.len() as u64;
            let mut likely: Vec<(&str, u64)> = gone
                .iter()
                .filter_map(|old| Some((*old, committed.get(*old)?.size)))
                .filter(|(_, size)| could_be_one(*size, len))
                .collect();
            likely.sort_by_key(|(old, size)| (base(old) != base(path), size.abs_diff(len)));
            likely.truncate(TEXTS_ASKED);
            likely.into_iter().map(|(old, _)| old).collect()
        })
        .collect();
    let old_texts = texts_of(
        root,
        paths
            .iter()
            .zip(&texts)
            .filter(|(path, text)| {
                own(path)
                    .zip(text.as_ref())
                    .is_some_and(|(own, text)| could_be_one(own.size, text.len() as u64))
            })
            .map(|(path, _)| *path)
            .chain(likely.iter().flatten().copied())
            .filter_map(|path| committed.get(path)),
    );
    let then = |path: &str| old_texts.get(committed.get(path)?.object.as_str());

    for (at, path) in paths.iter().enumerate() {
        let Some(now) = &texts[at] else {
            continue;
        };
        if then(path).is_some_and(|own| likeness(now, own).is_some()) {
            continue;
        }
        let mut best: Option<((bool, usize), &str)> = None;
        for old in likely[at]
            .iter()
            .copied()
            .filter(|old| !taken.contains(old))
        {
            if let Some(alike) = then(old).and_then(|before| likeness(now, before)) {
                let score = (base(old) == base(path), alike);
                // The first of two as good: the likeliest are asked first.
                if best.is_none_or(|(most, _)| score > most) {
                    best = Some((score, old));
                }
            }
        }
        if let Some((_, old)) = best {
            taken.insert(old);
            found[at] = Some(old.to_owned());
        }
    }

    for (at, path) in paths.iter().enumerate() {
        if found[at].is_some() || own(path).is_some() {
            continue;
        }
        let mut left = gone
            .iter()
            .filter(|old| !taken.contains(**old) && same_in_a_gone_workspace(root, path, old));
        if let (Some(old), None) = (left.next(), left.next()) {
            taken.insert(old);
            found[at] = Some((*old).to_owned());
        }
    }

    for (at, path) in paths.iter().enumerate() {
        if found[at].is_some() || own(path).is_some() {
            continue;
        }
        let same = |other: &&str| base(other) == base(path);
        let alone = paths
            .iter()
            .zip(&found)
            .filter(|(other, was)| was.is_none() && same(other))
            .count()
            == 1;
        let mut left = gone
            .iter()
            .filter(|old| same(old) && !taken.contains(**old) && committed.contains_key(**old));
        if let (true, Some(old), None) = (alone, left.next(), left.next()) {
            taken.insert(old);
            found[at] = Some((*old).to_owned());
        }
    }
    found
}

/// The file name of `path`.
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

/// Whether `old` is `path` in another workspace, whose folder is no longer there.
fn same_in_a_gone_workspace(root: &Path, path: &str, old: &str) -> bool {
    let parts = |path: &str| -> Option<(String, String)> {
        let (name, rest) = path.strip_prefix("workspaces/")?.split_once('/')?;
        Some((name.to_owned(), rest.to_owned()))
    };
    let (Some((name, rest)), Some((before, old_rest))) = (parts(path), parts(old)) else {
        return false;
    };
    rest == old_rest && name != before && super::nothing_at(&root.join("workspaces").join(before))
}

/// What the regular file at `path` holds, or `None` where it is none, or longer than any text
/// purlis reads.
fn on_disk(root: &Path, path: &str) -> Option<Vec<u8>> {
    let file = root.join(path);
    std::fs::symlink_metadata(&file)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= super::SCAN_LIMIT as u64)?;
    #[cfg(test)]
    super::tests::reads(&file);
    std::fs::read(&file).ok()
}

/// Whether [`likeness`] can hold of two texts of these lengths, `old` the committed one.
fn could_be_one(old: u64, now: u64) -> bool {
    // A text wholly inside another may lose the blanks at its ends.
    old <= now.saturating_add(64) || now.saturating_mul(2) >= old
}

/// How alike `now` and the committed text `old` are, in thousandths of the longer one, where that
/// says they are one file. `None` where it does not.
fn likeness(now: &[u8], old: &[u8]) -> Option<usize> {
    let longer = now.len().max(old.len()).max(1);
    let common = in_common(now, old);
    let one = (common > 0 && common * 2 >= longer) || inside(now, old);
    one.then(|| common * 1000 / longer)
}

/// Whether all of `old` but the blanks at its ends is in `now`.
fn inside(now: &[u8], old: &[u8]) -> bool {
    let (Ok(now), Ok(old)) = (std::str::from_utf8(now), std::str::from_utf8(old)) else {
        return false;
    };
    let old = old.trim();
    old.len() >= TELLING && now.contains(old)
}

/// How many bytes of two texts are lines both have.
fn in_common(one: &[u8], other: &[u8]) -> usize {
    let mut lines: HashMap<&[u8], usize> = HashMap::new();
    for line in one.split_inclusive(|byte| *byte == b'\n') {
        *lines.entry(line).or_default() += 1;
    }
    let mut common = 0;
    for line in other.split_inclusive(|byte| *byte == b'\n') {
        if let Some(left) = lines.get_mut(line).filter(|left| **left > 0) {
            *left -= 1;
            common += line.len();
        }
    }
    common
}

/// The text of each object of `wanted`, read in one call; one git could not give is left out.
fn texts_of<'c>(
    root: &Path,
    wanted: impl Iterator<Item = &'c Committed>,
) -> HashMap<String, Vec<u8>> {
    let mut asked: Vec<&str> = Vec::new();
    let mut left = BYTES_ASKED;
    for one in wanted {
        if one.size <= left && !asked.contains(&one.object.as_str()) {
            left -= one.size;
            asked.push(&one.object);
        }
    }
    let mut out = HashMap::new();
    if asked.is_empty() {
        return out;
    }
    let input = asked.join("\n") + "\n";
    let Some(run) = git::run_with_input(
        root,
        &["cat-file", "--batch"],
        input.into_bytes(),
        git::READ,
    )
    .ok()
    .filter(|run| run.code == Some(0)) else {
        return out;
    };
    // `<object> blob <size>`, the text, and a line end; `<object> missing` for one it lacks.
    let mut rest = run.out.as_slice();
    while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let mut words = header.split(' ');
        let (Some(object), Some("blob"), Some(size)) = (words.next(), words.next(), words.next())
        else {
            continue;
        };
        let Some(size) = size.parse().ok().filter(|size: &usize| *size < rest.len()) else {
            break;
        };
        out.insert(object.to_owned(), rest[..size].to_vec());
        rest = &rest[size + 1..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_note_is_known_by_being_wholly_inside_the_longer_one() {
        let note = b"# Deploy\n\nask the release chat\n";
        let longer = [note.as_slice(), &b"another line of words\n".repeat(20)].concat();
        assert!(
            in_common(&longer, note) * 2 < longer.len(),
            "the premise: under half of it"
        );
        assert!(likeness(&longer, note).is_some());
        assert!(could_be_one(note.len() as u64, longer.len() as u64));
        // A heading alone is in too many files to say so.
        assert_eq!(likeness(&longer, b"# Deploy\n"), None);
        assert_eq!(likeness(note, b"something else altogether\n"), None);
    }
}
