// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::*;

/// The most a commit is read for here: enough for every commit these tests write.
const MOST: u64 = 64 * 1024;

/// The committer's time every commit here is written with: 2025-11-28T18:00:00Z.
const AT: i64 = 1_764_352_800;

/// A clone of git's own shape, its `.git` a folder, with no commit yet.
fn a_clone() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path().join("clone");
    let git = clone.join(".git");
    for folder in ["objects/pack", "objects/info", "refs/heads"] {
        std::fs::create_dir_all(git.join(folder)).unwrap();
    }
    std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    (dir, clone)
}

/// The path git keeps the loose object `id` at.
fn loose_path(clone: &Path, id: &gix::ObjectId) -> PathBuf {
    let hex = id.to_string();
    clone.join(".git/objects").join(&hex[..2]).join(&hex[2..])
}

/// Writes `data` as a loose object of `kind`, as git writes one: its header and data, deflated.
fn loose(clone: &Path, kind: gix::objs::Kind, data: &[u8]) -> gix::ObjectId {
    let id = gix::objs::compute_hash(gix::hash::Kind::Sha1, kind, data).unwrap();
    let mut whole = gix::objs::encode::loose_header(kind, data.len() as u64).to_vec();
    whole.extend_from_slice(data);
    let mut deflated = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    deflated.write_all(&whole).unwrap();
    let path = loose_path(clone, &id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, deflated.finish().unwrap()).unwrap();
    id
}

/// Writes a commit of the empty tree, with `message`, committed at [`AT`] in `+0100`, and
/// points `branch` at it with a loose ref.
fn committed(clone: &Path, branch: &str, message: &str) -> gix::ObjectId {
    let tree = loose(clone, gix::objs::Kind::Tree, b"");
    let commit = format!(
        "tree {tree}\nauthor A <a@e.invalid> 1700000000 +0000\n\
         committer C <c@e.invalid> {} +0100\n\n{message}",
        AT
    );
    let id = loose(clone, gix::objs::Kind::Commit, commit.as_bytes());
    std::fs::write(
        clone.join(".git/refs/heads").join(branch),
        format!("{id}\n"),
    )
    .unwrap();
    id
}

fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(AT).unwrap()
}

mod hand_packed;

#[test]
fn a_branchs_last_commit_is_read_from_its_loose_object() {
    let (_dir, clone) = a_clone();
    let id = committed(
        &clone,
        "lane",
        "Retry the queue\nonce more\n\nWhy it is retried.\n",
    );

    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        Some(Commit {
            sha: id.to_string(),
            // Its subject as git's `%s` says it: the first paragraph, its lines joined.
            subject: "Retry the queue once more".to_owned(),
            at: at(),
        })
    );
}

#[test]
fn a_branchs_last_commit_is_read_from_a_pack() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Packed away\n");
    // git packs every object and every ref, and leaves no loose one.
    for args in [
        &["repack", "-a", "-d", "-q"][..],
        &["prune-packed"],
        &["pack-refs", "--all"],
    ] {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(
        !clone.join(".git/refs/heads/lane").exists(),
        "the ref is packed"
    );

    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        Some(Commit {
            sha: id.to_string(),
            subject: "Packed away".to_owned(),
            at: at(),
        })
    );
}

/// A commit's text, of the empty tree, with `message`, committed at [`AT`].
fn commit_text(clone: &Path, message: &str) -> Vec<u8> {
    let tree = loose(clone, gix::objs::Kind::Tree, b"");
    format!(
        "tree {tree}\nauthor A <a@e.invalid> 1700000000 +0000\n\
         committer C <c@e.invalid> {AT} +0100\n\n{message}"
    )
    .into_bytes()
}

/// Points `branch` at `id` with a loose ref.
fn branch_at(clone: &Path, branch: &str, id: &gix::ObjectId) {
    std::fs::write(
        clone.join(".git/refs/heads").join(branch),
        format!("{id}\n"),
    )
    .unwrap();
}

#[test]
fn a_loose_last_commit_is_read_only_where_git_would_read_it_for_certain() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Fine\n");
    assert!(
        last_commit_of(&clone, "lane", MOST).is_some(),
        "the control"
    );
    let path = loose_path(&clone, &id);
    let bytes = std::fs::read(&path).unwrap();

    // A commit past the bound once inflated, though its file is well within it.
    let long = loose(
        &clone,
        gix::objs::Kind::Commit,
        &commit_text(&clone, &"a".repeat(10 * 1024)),
    );
    branch_at(&clone, "long", &long);
    assert!(std::fs::metadata(loose_path(&clone, &long)).unwrap().len() < 1024);
    assert!(
        last_commit_of(&clone, "long", MOST).is_some(),
        "within the bound"
    );
    assert_eq!(
        last_commit_of(&clone, "long", 1024),
        None,
        "a commit inflated past the bound"
    );

    // A branch at an object that is not a commit, though its bytes read as one.
    let blob = loose(
        &clone,
        gix::objs::Kind::Blob,
        &commit_text(&clone, "Blob\n"),
    );
    branch_at(&clone, "blob", &blob);
    assert_eq!(last_commit_of(&clone, "blob", MOST), None, "a blob");

    #[cfg(unix)]
    {
        // A symlink to the object, and a FIFO, which a plain open would wait on for ever.
        let elsewhere = clone.join("elsewhere");
        std::fs::write(&elsewhere, &bytes).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert_eq!(
            last_commit_of(&clone, "lane", MOST),
            None,
            "a symlinked object"
        );
        std::fs::remove_file(&path).unwrap();
        let made =
            crate::forklock::status(std::process::Command::new("mkfifo").arg(&path)).unwrap();
        assert!(made.success());
        assert_eq!(last_commit_of(&clone, "lane", MOST), None, "a FIFO object");
        std::fs::remove_file(&path).unwrap();
    }

    // Defence in depth, each declined by more than one check: not deflated, cut short, and a
    // committer line that does not parse.
    std::fs::write(&path, b"not deflated").unwrap();
    assert_eq!(last_commit_of(&clone, "lane", MOST), None, "not deflated");
    let mut short = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    short.write_all(b"commit 900\0tree ").unwrap();
    std::fs::write(&path, short.finish().unwrap()).unwrap();
    assert_eq!(last_commit_of(&clone, "lane", MOST), None, "cut short");
    let tree = loose(&clone, gix::objs::Kind::Tree, b"");
    let odd = loose(
        &clone,
        gix::objs::Kind::Commit,
        format!("tree {tree}\nauthor A <a@e.invalid> 1 +0000\ncommitter nobody\n\nOdd\n")
            .as_bytes(),
    );
    branch_at(&clone, "odd", &odd);
    assert_eq!(
        last_commit_of(&clone, "odd", MOST),
        None,
        "no committer to read"
    );

    // No branch, and no clone.
    assert_eq!(
        last_commit_of(&clone, "gone", MOST),
        None,
        "a branch not there"
    );
    assert_eq!(
        last_commit_of(&clone.join("none"), "lane", MOST),
        None,
        "no clone"
    );
}

#[test]
fn a_packed_last_commit_is_read_only_from_plain_pack_files_of_the_clones_own() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Packed\n");
    // A blob whose bytes read as a commit, which git packs as the branch it is on.
    let blob = loose(
        &clone,
        gix::objs::Kind::Blob,
        &commit_text(&clone, "Blob\n"),
    );
    branch_at(&clone, "blob", &blob);
    for args in [&["repack", "-a", "-d", "-q"][..], &["prune-packed"]] {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(!loose_path(&clone, &blob).exists(), "the blob is packed");
    assert!(
        last_commit_of(&clone, "lane", MOST).is_some(),
        "the control"
    );
    assert_eq!(
        last_commit_of(&clone, "lane", 8),
        None,
        "a packed commit over the bound"
    );
    assert_eq!(last_commit_of(&clone, "blob", MOST), None, "a packed blob");

    #[cfg(unix)]
    {
        // A pack that is a link out of the clone, its real index beside it.
        let pack = std::fs::read_dir(clone.join(".git/objects/pack"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|ext| ext == "pack"))
            .expect("a pack");
        let away = clone.parent().unwrap().join("away.pack");
        std::fs::rename(&pack, &away).unwrap();
        std::os::unix::fs::symlink(&away, &pack).unwrap();
        assert_eq!(
            last_commit_of(&clone, "lane", MOST),
            None,
            "a pack that is a link"
        );
        std::fs::remove_file(&pack).unwrap();
        std::fs::rename(&away, &pack).unwrap();
        assert!(last_commit_of(&clone, "lane", MOST).is_some(), "put back");

        // A FIFO in the pack folder, which the store's plain open could wait on for ever.
        let fifo = clone.join(".git/objects/pack/pack-0000.idx");
        let made =
            crate::forklock::status(std::process::Command::new("mkfifo").arg(&fifo)).unwrap();
        assert!(made.success());
        assert_eq!(
            last_commit_of(&clone, "lane", MOST),
            None,
            "a FIFO in the pack folder"
        );
        std::fs::remove_file(&fifo).unwrap();
    }

    // Objects borrowed from another store: the commit is there, and not the clone's own.
    let other = clone.parent().unwrap().join("other-objects");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::rename(clone.join(".git/objects/pack"), other.join("pack")).unwrap();
    std::fs::create_dir(clone.join(".git/objects/pack")).unwrap();
    std::fs::write(
        clone.join(".git/objects/info/alternates"),
        format!("{}\n", other.display()),
    )
    .unwrap();
    assert_eq!(
        last_commit_of(&clone, "lane", MOST),
        None,
        "a clone that borrows its objects"
    );
}

/// The subject a branch's last commit is read with, its message `message`.
fn subject_of(message: &str) -> String {
    let (_dir, clone) = a_clone();
    committed(&clone, "lane", message);
    last_commit_of(&clone, "lane", MOST)
        .expect("the commit is read")
        .subject
}

/// **A subject's control characters part its words** (D28.14): a bell or an escape a chat
/// wrote never reaches the window.
#[test]
fn a_subjects_control_characters_part_its_words() {
    assert_eq!(subject_of("Fix\u{7}the\u{1b}queue\n"), "Fix the queue");
}

/// **A subject's bidi controls go** (D28.14): "Fix gnp.exe" is never drawn turned around.
#[test]
fn a_subjects_bidi_controls_go() {
    assert_eq!(subject_of("Fix \u{202e}gnp.exe\u{202c}\n"), "Fix gnp.exe");
}

/// **What a subject draws as nothing goes** (D28.14): a zero-width space hides nothing.
#[test]
fn what_a_subject_draws_as_nothing_goes() {
    assert_eq!(subject_of("Re\u{200b}try\u{feff} once\n"), "Retry once");
}

/// **An oversized subject is cut at a word, to at most 80 characters, with an ellipsis**
/// (D28.14).
#[test]
fn an_oversized_subject_is_cut_at_a_word() {
    let subject = subject_of(&format!("Retry {}\n", "word ".repeat(400)));
    assert!(subject.chars().count() <= 80, "{subject:?}");
    assert!(subject.ends_with(" word…"), "{subject:?}");
}

/// **A subject of many lines is one line** (D28.14): its first paragraph's lines, and any
/// line end inside them, join with a space.
#[test]
fn a_subject_of_many_lines_is_one_line() {
    assert_eq!(
        subject_of("Retry\r\nthe\u{b}queue\u{85}once\n\nWhy.\n"),
        "Retry the queue once"
    );
}

/// **A clone's pack store is opened once for all its branches** (#8995): each packed commit
/// is one read of it, and the pack folder's indexes are read at its one opening.
#[test]
fn a_clones_pack_store_is_opened_once_for_all_its_branches() {
    let (_dir, clone) = a_clone();
    for branch in ["one", "two", "three"] {
        committed(&clone, branch, &format!("On {branch}\n"));
    }
    for args in [&["repack", "-a", "-d", "-q"][..], &["prune-packed"]] {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
    let commits = Commits::of(&clone, MOST);

    let (read, tally) = crate::forklock::counting::counted(|| {
        ["one", "two", "three"].map(|branch| commits.last_commit(branch))
    });

    assert!(read.iter().all(Option::is_some), "{read:?}");
    assert_eq!(tally.started, 0, "no process");
    // Each branch: its loose ref, its loose object looked for, its packed object; and the
    // store's one opening, and the clone's `config`, read once for its object format (#9071).
    assert_eq!(tally.git_file_reads, 3 * 3 + 1 + 1);
}

/// **A last commit is never read through a linked `objects` folder** (#8995): as `tip_of`
/// holds `.git` to a plain folder, the reader holds `objects` to one, loose or packed.
#[cfg(unix)]
#[test]
fn a_last_commit_is_never_read_through_a_linked_objects_folder() {
    let (_dir, clone) = a_clone();
    committed(&clone, "lane", "Linked\n");
    assert!(
        last_commit_of(&clone, "lane", MOST).is_some(),
        "the control"
    );
    let objects = clone.join(".git/objects");
    let away = clone.parent().unwrap().join("away-objects");
    std::fs::rename(&objects, &away).unwrap();
    std::os::unix::fs::symlink(&away, &objects).unwrap();

    assert_eq!(last_commit_of(&clone, "lane", MOST), None);
}

/// **A subject made only of what draws as nothing is said as nothing** (D28.14): the row
/// keeps its commit, with an empty subject.
#[test]
fn a_subject_of_nothing_visible_is_empty_and_the_commit_is_kept() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "\u{202e}\u{200b}\u{feff}\u{2066}\u{2069}\n");
    let commit = last_commit_of(&clone, "lane", MOST).expect("the commit is read");
    assert_eq!(commit.sha, id.to_string());
    assert_eq!(commit.subject, "");
}

/// The packs in the clone's pack folder.
fn packs(clone: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(clone.join(".git/objects/pack"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}

/// **A pass reads only the packs its store was opened on** (#8995): a pack, or an
/// alternates file, that appears after a pass's first packed read is not read in that pass,
/// as it was not checked; the next pass's store reads what it can check.
#[test]
fn a_pack_or_alternates_that_appears_within_a_pass_is_not_read_in_it() {
    let (_dir, clone) = a_clone();
    let git = |args: &[&str]| {
        let done = crate::testgit::run(&clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    };
    committed(&clone, "one", "One\n");
    git(&["repack", "-a", "-d", "-q"]);
    git(&["prune-packed"]);
    let pass = Commits::of(&clone, MOST);
    assert!(pass.last_commit("one").is_some(), "the store is opened");

    // A new pack, holding only `two`, after the pass opened its store.
    let before = packs(&clone);
    committed(&clone, "two", "Two\n");
    git(&["repack", "-d", "-q"]);
    git(&["prune-packed"]);
    assert_eq!(
        pass.last_commit("two"),
        None,
        "a pack that appeared within the pass"
    );
    assert!(
        Commits::of(&clone, MOST).last_commit("two").is_some(),
        "the control: the next pass reads it"
    );

    // The same pack moved to another store the clone then borrows from.
    let pass = Commits::of(&clone, MOST);
    assert!(pass.last_commit("one").is_some(), "the store is opened");
    let other = clone.parent().unwrap().join("other-objects/pack");
    std::fs::create_dir_all(&other).unwrap();
    for new in packs(&clone)
        .into_iter()
        .filter(|path| !before.contains(path))
    {
        std::fs::rename(&new, other.join(new.file_name().unwrap())).unwrap();
    }
    std::fs::write(
        clone.join(".git/objects/info/alternates"),
        format!("{}\n", other.parent().unwrap().display()),
    )
    .unwrap();
    assert_eq!(
        pass.last_commit("two"),
        None,
        "an alternates file that appeared within the pass"
    );
}

/// Packs everything git can pack, as a gc does, with deltas up to `depth` deep.
fn packed_with_depth(clone: &Path, depth: u32) {
    let depth = format!("--depth={depth}");
    let window = "--window=50";
    for args in [
        &["repack", "-a", "-d", "-f", "-q", &depth, window][..],
        &["prune-packed"],
    ] {
        let done = crate::testgit::run(clone, args);
        assert!(done.ok(), "git {args:?}: {done:?}");
    }
}

/// How many deltas deep the packed object `id` is, as the store says.
fn deltas_of(clone: &Path, id: &gix::ObjectId) -> u32 {
    let store = gix::odb::at(clone.join(".git/objects"), gix::hash::Kind::Sha1).unwrap();
    match store.try_header(id).unwrap().expect("a packed object") {
        gix::odb::find::Header::Packed(outcome) => outcome.num_deltas,
        other => panic!("not packed: {other:?}"),
    }
}

/// A message that deltas well against its neighbours: twelve lines, the first `n` of them
/// marked, so each message is one mark from the next and `pack-objects` chains them.
fn like_its_siblings(n: usize) -> String {
    let lines: String = (0..12)
        .map(|line| {
            let mark = if line < n { 'Y' } else { 'X' };
            format!(
                "Line {line} {mark} {}\n",
                "of the shared story, told again ".repeat(3)
            )
        })
        .collect();
    format!("Sibling\n\n{lines}")
}

/// **A packed commit's delta chain is bounded in depth** (#9112): `pack-objects` chains a commit
/// against another, up to `pack.depth`; a chain past the asked depth is not rebuilt, and the
/// row shows no commit.
#[test]
fn a_packed_commit_whose_delta_chain_is_too_deep_is_not_read() {
    let (_dir, clone) = a_clone();
    let ids: Vec<_> = (0..12)
        .map(|n| committed(&clone, &format!("b{n}"), &like_its_siblings(n)))
        .collect();
    packed_with_depth(&clone, 20);
    let (deepest, depth) = ids
        .iter()
        .map(|id| (id, deltas_of(&clone, id)))
        .max_by_key(|(_, depth)| *depth)
        .unwrap();
    assert!(
        depth >= 3,
        "git chained them ({depth} deep): {:?}",
        ids.iter()
            .map(|id| deltas_of(&clone, id))
            .collect::<Vec<_>>()
    );
    let at = ids.iter().position(|id| id == deepest).unwrap();
    let branch = format!("b{at}");

    assert!(
        Commits::of(&clone, MOST)
            .chain_at_most(depth)
            .last_commit(&branch)
            .is_some(),
        "the control: a chain of exactly the depth"
    );
    assert_eq!(
        Commits::of(&clone, MOST)
            .chain_at_most(depth - 1)
            .last_commit(&branch),
        None,
        "a chain one deeper than asked"
    );
}

/// **A packed commit's delta bases are bounded in bytes** (#9112): `most` bounds the one buffer
/// the commit is rebuilt in, its base among it, so a small commit on a large base is not read.
#[test]
fn a_packed_commit_rebuilt_from_a_base_over_the_bound_is_not_read() {
    let (_dir, clone) = a_clone();
    // A large commit, and a small one that is a part of it: git packs the small as a delta of
    // the large, which is the base.
    let long = "a long shared message body that deltas well\n".repeat(500);
    let _big = committed(&clone, "big", &long);
    let small = committed(&clone, "small", &long[..900]);
    packed_with_depth(&clone, 10);
    assert!(
        deltas_of(&clone, &small) >= 1,
        "the small commit is a delta"
    );
    let most = 4 * 1024;

    assert!(
        Commits::of(&clone, 64 * 1024)
            .last_commit("small")
            .is_some(),
        "the control: with room for the base"
    );
    assert_eq!(
        Commits::of(&clone, most).last_commit("small"),
        None,
        "a base of 22 KB under a bound of 4 KB"
    );
}

/// **A detached folder's commit is read by the sha its HEAD names** (#9112), with the reader's
/// own limits, and only a whole lower-case sha is a sha.
#[test]
fn a_commit_is_read_by_the_sha_a_detached_head_names() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Where HEAD is\n");
    let commits = Commits::of(&clone, MOST);

    assert_eq!(
        commits.commit(&id.to_string()),
        Some(Commit {
            sha: id.to_string(),
            subject: "Where HEAD is".to_owned(),
            at: at(),
        })
    );
    for not_a_sha in [
        "",
        "lane",
        &id.to_string()[..39],
        &id.to_string().to_uppercase(),
        &format!("{id}0"),
        "refs/heads/lane",
    ] {
        assert_eq!(commits.commit(not_a_sha), None, "{not_a_sha:?}");
    }
    assert_eq!(
        Commits::of(&clone, 8).commit(&id.to_string()),
        None,
        "the same bound"
    );
    // A SHA-256-long id, the commit's own file put where git would keep one so named: the clone
    // is SHA-1, so it is no sha here, though gitoxide parses one where it is built for SHA-256.
    let long = format!("{id}{}", "0".repeat(24));
    let at_long = clone.join(".git/objects").join(&long[..2]).join(&long[2..]);
    std::fs::create_dir_all(at_long.parent().unwrap()).unwrap();
    std::fs::copy(loose_path(&clone, &id), &at_long).unwrap();
    assert_eq!(commits.commit(&long), None, "64 hex digits");

    // Packed, through the same store.
    packed_with_depth(&clone, 10);
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(Commits::of(&clone, MOST).commit(&id.to_string()).is_some());
}

/// **A clone that borrows its objects says so** (#9112, D41): a commit that is not among its own
/// loose objects is not read, and the answer says it borrows. Only an alternates file that is
/// there says it, a link among them.
#[test]
fn a_clone_that_borrows_its_objects_says_so() {
    let (_dir, clone) = a_clone();
    let id = committed(&clone, "lane", "Own\n");
    packed_with_depth(&clone, 10);
    assert!(!loose_path(&clone, &id).exists(), "the commit is packed");
    assert!(
        Commits::of(&clone, MOST).last_commit_or_why("lane").is_ok(),
        "the control: its own pack is read"
    );

    let alternates = clone.join(".git/objects/info/alternates");
    std::fs::write(&alternates, "/somewhere/else/objects\n").unwrap();
    let commits = Commits::of(&clone, MOST);
    assert_eq!(
        commits.last_commit_or_why("lane"),
        Err(Unread::Borrows),
        "a file"
    );
    assert_eq!(
        commits.commit_or_why(&id.to_string()),
        Err(Unread::Borrows),
        "detached"
    );

    std::fs::remove_file(&alternates).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/nowhere", &alternates).unwrap();
        assert_eq!(
            Commits::of(&clone, MOST).last_commit_or_why("lane"),
            Err(Unread::Borrows),
            "a link"
        );
    }
}

/// **Only the alternates guard says a clone borrows** (#9112, D41): in a clone that borrows,
/// its own loose commit refused for its own reason (over the bound), a ref that names nothing,
/// and a sha that is not one are unread for that reason, never "borrows objects".
#[test]
fn a_commit_refused_for_its_own_reason_in_a_borrowing_clone_does_not_say_it_borrows() {
    let (_dir, clone) = a_clone();
    let id = committed(
        &clone,
        "big",
        &"An own loose commit, over the bound\n".repeat(64),
    );
    std::fs::write(
        clone.join(".git/objects/info/alternates"),
        "/somewhere/else/objects\n",
    )
    .unwrap();
    assert!(
        Commits::of(&clone, MOST).last_commit("big").is_some(),
        "the control: its own loose commit is read under a bound it fits"
    );

    let commits = Commits::of(&clone, 256);
    assert_eq!(
        commits.last_commit_or_why("big"),
        Err(Unread::Other),
        "over the bound"
    );
    assert_eq!(
        commits.commit_or_why(&id.to_string()),
        Err(Unread::Other),
        "detached, over the bound"
    );
    assert_eq!(
        commits.last_commit_or_why("none"),
        Err(Unread::Other),
        "no such branch"
    );
    assert_eq!(
        commits.commit_or_why("lane"),
        Err(Unread::Other),
        "not a sha"
    );
}
