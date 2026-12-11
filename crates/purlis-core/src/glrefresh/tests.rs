// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use serde_json::json;

fn taken(text: &str) -> Option<u64> {
    let value: Value = serde_json::from_str(text).unwrap();
    change_or_none(Some(&value))
}

#[test]
fn a_change_is_coerced_the_way_python_coerces_it_and_refused_the_way_python_refuses() {
    assert_eq!(taken("41"), Some(41));
    // Coerced, not type-checked: a forge that serialises its id as a string is still
    // answering the question.
    assert_eq!(taken("\"42\""), Some(42));
    assert_eq!(taken("\" 42 \""), Some(42), "int() strips whitespace");
    assert_eq!(taken("\"1_0\""), Some(10), "int() takes digit separators");
    assert_eq!(taken("12.9"), Some(12), "int() truncates toward zero");
    // Not an identifier on any forge charter speaks to.
    assert_eq!(taken("0"), None);
    assert_eq!(taken("-3"), None);
    assert_eq!(taken("\"-3\""), None);
    assert_eq!(taken("null"), None);
    assert_eq!(taken("[]"), None);
    assert_eq!(taken("{}"), None);
    assert_eq!(taken("\"\""), None);
    assert_eq!(taken("\"1__0\""), None);
    assert_eq!(taken("\"0x10\""), None);
    // The one #326 is about: an escape sequence where a number was promised.
    assert_eq!(taken("\"\\u001b[2J\""), None);
    // `int(True)` is 1, and a boolean is not a change. Without the bool arm ahead of the
    // number arm this is `Some(1)` and every repo grows a phantom `#1`.
    assert_eq!(taken("true"), None);
    assert_eq!(change_or_none(None), None);
}

/// `int()` of a string, each answer read off CPython: a separator only BETWEEN digits,
/// and a sign with no digits after it is no number.
#[test]
fn a_string_is_read_the_way_python_int_reads_it() {
    assert_eq!(python_int("7"), Some(7));
    assert_eq!(python_int(" -7 "), Some(-7));
    assert_eq!(python_int("+7"), Some(7));
    assert_eq!(python_int("1_000"), Some(1000));
    for refused in ["", " ", "-", "+", "_1", "1_", "-_1", "1__0", "1.5", "٣x"] {
        assert_eq!(python_int(refused), None, "{refused:?}");
    }
}

#[test]
fn a_branch_is_the_ref_name_with_its_slashes_kept() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("clone");
    std::fs::create_dir_all(tree.join(".git")).unwrap();

    std::fs::write(tree.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    assert_eq!(branch_of(&tree), "main");

    std::fs::write(tree.join(".git/HEAD"), "ref: refs/heads/release/1.2\n").unwrap();
    assert_eq!(
        branch_of(&tree),
        "release/1.2",
        "only refs/heads/ is stripped"
    );

    std::fs::write(tree.join(".git/HEAD"), "ref: refs/heads/\n").unwrap();
    assert_eq!(branch_of(&tree), "?", "a ref pointing at no branch");

    // Python splits the whole line at the first two slashes and takes the rest, so a HEAD
    // that names no ref path comes back as it was written. Not a shape git produces — and
    // the point is that the two charters answer a file neither of them wrote identically.
    std::fs::write(tree.join(".git/HEAD"), "ref: main\n").unwrap();
    assert_eq!(branch_of(&tree), "ref: main");

    std::fs::write(tree.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
    assert_eq!(
        branch_of(&tree),
        "0123456",
        "a detached HEAD is a short sha"
    );

    std::fs::write(tree.join(".git/HEAD"), "\n").unwrap();
    assert_eq!(branch_of(&tree), "?");

    std::fs::remove_file(tree.join(".git/HEAD")).unwrap();
    assert_eq!(branch_of(&tree), "?");
}

#[test]
fn branch_on_names_a_branch_and_never_a_detached_heads_commit() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path();
    std::fs::create_dir_all(tree.join(".git")).unwrap();
    std::fs::write(tree.join(".git/HEAD"), "ref: refs/heads/release/1.2\n").unwrap();
    assert_eq!(branch_on(tree).as_deref(), Some("release/1.2"));

    std::fs::write(tree.join(".git/HEAD"), "0123456789abcdef\n").unwrap();
    assert_eq!(branch_on(tree), None, "a detached HEAD is on no branch");

    std::fs::write(tree.join(".git/HEAD"), "ref: refs/heads/\n").unwrap();
    assert_eq!(branch_on(tree), None, "a ref pointing at no branch");

    std::fs::remove_file(tree.join(".git/HEAD")).unwrap();
    assert_eq!(branch_on(tree), None);
}

#[test]
fn a_linked_worktrees_branch_is_read_through_its_gitdir_file() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("store/worktrees/piece");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("HEAD"), "ref: refs/heads/piece-x\n").unwrap();
    let tree = dir.path().join("piece");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();

    // Without the file form every linked worktree reads `?`, which is the whole branch
    // column of a monorepo plane.
    assert_eq!(branch_of(&tree), "piece-x");
}

/// **An entry names the commit its CI word is about, and only where the forge named one**
/// (#8855): last, after the fields Python writes, so an entry with none is Python's, byte
/// for byte.
#[test]
fn an_entry_names_the_commit_its_ci_is_about_only_where_the_forge_named_one() {
    let sha = "1111111111111111111111111111111111111111";
    let state = State {
        change: Some(41),
        ci: Some("success".into()),
        sigil: "#".into(),
        sha: Some(sha.into()),
    };
    let written = crate::pyjson::dumps(&entry("main", 1777980737.0, &state), None, ", ", ": ");
    assert_eq!(
        written,
        format!(
            r##"{{"branch": "main", "ts": 1777980737.0, "change": 41, "ci": "success", "sigil": "#", "sha": "{sha}"}}"##
        )
    );
}

/// **A branch's tip is read from its clone's files alone, as git reads it, or not at all**
/// (#8855, the #8988 delta reviews): `refs/heads/<branch>` as a loose file in the clone's own
/// `.git`, and, only where that file is not there or is a directory, its `packed-refs`. A
/// file that is there but is declined is no tip, never a reason to read another source: one
/// too large, not text, a symlink or a FIFO (which a plain read would block on). Nor is a
/// branch `packed-refs` names twice, a ref that holds no whole commit id, or a name that
/// climbs out of `refs/heads/` or holds a backslash.
#[test]
fn a_branch_s_tip_is_read_from_its_clone_as_git_reads_it_or_not_at_all() {
    let one = "1111111111111111111111111111111111111111";
    let two = "2222222222222222222222222222222222222222";
    let three = "3333333333333333333333333333333333333333";
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path().join("clone");
    let git = clone.join(".git");
    let write = |path: &std::path::Path, bytes: &[u8]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let loose = |branch: &str| git.join("refs/heads").join(branch);
    write(&git.join("HEAD"), b"ref: refs/heads/lane\n");

    // A loose ref, and a packed one for a branch with no loose file.
    write(&loose("lane"), format!("{one}\n").as_bytes());
    let mut packed = format!(
        "# pack-refs with: peeled fully-peeled sorted\n{two} refs/heads/packed\n^{three}\n"
    );
    for branch in ["big", "bytes", "linked", "fifo", "folder"] {
        packed.push_str(&format!("{three} refs/heads/{branch}\n"));
    }
    packed.push_str(&format!("{one} refs/heads/twice\n{two} refs/heads/twice\n"));
    write(&git.join("packed-refs"), packed.as_bytes());
    assert_eq!(tip_of(&clone, "lane").as_deref(), Some(one), "a loose ref");
    assert_eq!(
        tip_of(&clone, "packed").as_deref(),
        Some(two),
        "a packed ref"
    );

    // A directory where the loose ref would be: git reads the packed entry, and so does this.
    std::fs::create_dir_all(loose("folder").join("deeper")).unwrap();
    assert_eq!(
        tip_of(&clone, "folder").as_deref(),
        Some(three),
        "a directory is no ref"
    );

    // Declined loose refs, each with an older packed entry, give no tip.
    let mut padded = format!("{one}\n").into_bytes();
    padded.resize(64 * 1024, b' ');
    write(&loose("big"), &padded);
    assert_eq!(tip_of(&clone, "big"), None, "an oversized loose ref");
    let mut bytes = format!("{one}\n").into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    write(&loose("bytes"), &bytes);
    assert_eq!(
        tip_of(&clone, "bytes"),
        None,
        "a loose ref that is not text"
    );
    write(&dir.path().join("elsewhere"), format!("{one}\n").as_bytes());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("elsewhere"), loose("linked")).unwrap();
        assert_eq!(tip_of(&clone, "linked"), None, "a symlinked loose ref");
        let fifo = loose("fifo");
        let mut command = std::process::Command::new("mkfifo");
        command.arg(&fifo);
        let made = crate::forklock::output(&mut command).expect("mkfifo runs");
        assert!(made.status.success(), "{made:?}");
        assert_eq!(tip_of(&clone, "fifo"), None, "a FIFO loose ref");
    }

    // A branch packed twice, nothing there, not a commit id, and names that are no branch.
    assert_eq!(tip_of(&clone, "twice"), None, "a branch packed twice");
    assert_eq!(tip_of(&clone, "gone"), None, "a branch that is not there");
    write(&loose("odd"), b"not-a-commit\n");
    assert_eq!(tip_of(&clone, "odd"), None, "a ref that holds no commit id");
    write(&loose("a\\b"), format!("{one}\n").as_bytes());
    for name in ["../other/lane", "", "a//b", "./lane", "a\\b"] {
        assert_eq!(tip_of(&clone, name), None, "{name:?} names no branch");
    }
    assert_eq!(
        tip_of(&dir.path().join("none"), "lane"),
        None,
        "no clone at all"
    );

    // A clone whose `.git` is a file is not one this reads: its branches are elsewhere.
    let pointed = dir.path().join("pointed");
    write(
        &pointed.join(".git"),
        format!("gitdir: {}\n", git.display()).as_bytes(),
    );
    assert_eq!(
        tip_of(&pointed, "lane"),
        None,
        "a .git file is not followed"
    );
}

/// A clone at `dir/clone` with a `HEAD`, and a writer of files under it.
fn a_clone(dir: &std::path::Path) -> (std::path::PathBuf, impl Fn(&str, &[u8]) + '_) {
    let clone = dir.join("clone");
    let git = clone.join(".git");
    let write = move |rel: &str, bytes: &[u8]| {
        let path = dir.join("clone/.git").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("HEAD"), b"ref: refs/heads/lane\n").unwrap();
    (clone, write)
}

const TIP: &str = "1111111111111111111111111111111111111111";

/// **A branch name `git check-ref-format` refuses has no tip**, though a file of that name is
/// there: git does not read it as a branch (#9071).
#[test]
fn a_branch_name_git_check_ref_format_refuses_has_no_tip() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    write("refs/heads/fine", format!("{TIP}\n").as_bytes());
    assert_eq!(
        tip_of(&clone, "fine").as_deref(),
        Some(TIP),
        "a name git takes"
    );
    for name in [
        "lane.lock",
        "a.lock/b",
        "lane.",
        "a/.hidden",
        ".hidden",
        "a..b",
        "a b",
        "a~1",
        "a^b",
        "a:b",
        "a?b",
        "a*b",
        "a[b",
        "a@{b",
        "a\u{1}b",
        "a\u{7f}b",
    ] {
        write(&format!("refs/heads/{name}"), format!("{TIP}\n").as_bytes());
        assert_eq!(tip_of(&clone, name), None, "{name:?} is no branch to git");
    }
}

/// **A loose ref with whitespace before its commit id has no tip**: git trims only what
/// follows the id (#9071).
#[test]
fn a_loose_ref_with_leading_whitespace_has_no_tip() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    write("refs/heads/after", format!("{TIP} \t\n").as_bytes());
    assert_eq!(
        tip_of(&clone, "after").as_deref(),
        Some(TIP),
        "whitespace after the id is git's to trim"
    );
    for lead in [" ", "\t", "\n"] {
        write("refs/heads/lane", format!("{lead}{TIP}\n").as_bytes());
        assert_eq!(tip_of(&clone, "lane"), None, "{lead:?} before the id");
    }
}

/// **A `packed-refs` line ending in a carriage return names another ref**: git splits the file
/// on `\n` alone, so the `\r` is part of the name and the branch is not packed (#9071).
#[test]
fn a_packed_refs_line_ending_in_cr_names_no_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    write(
        "packed-refs",
        format!("{TIP} refs/heads/plain\n{TIP} refs/heads/lane\r\n").as_bytes(),
    );
    assert_eq!(
        tip_of(&clone, "plain").as_deref(),
        Some(TIP),
        "a plain line"
    );
    assert_eq!(tip_of(&clone, "lane"), None, "a line ending in CR");
}

/// **A `packed-refs` whose last line has no newline names no branch**: git refuses the
/// unterminated line, and so the whole file (#9071, the #9109 review).
#[test]
fn a_packed_refs_whose_last_line_has_no_newline_names_no_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    write("packed-refs", format!("{TIP} refs/heads/lane\n").as_bytes());
    assert_eq!(
        tip_of(&clone, "lane").as_deref(),
        Some(TIP),
        "a terminated line"
    );
    write(
        "packed-refs",
        format!("{TIP} refs/heads/plain\n{TIP} refs/heads/lane").as_bytes(),
    );
    assert_eq!(tip_of(&clone, "lane"), None, "the unterminated line");
    assert_eq!(tip_of(&clone, "plain"), None, "a line before it");
}

/// **A `packed-refs` holding a line that is not a header, a ref or a peeled line names no
/// branch**: such a file is refused whole. Git refuses only the lines it reaches, so this is
/// stricter than git, never looser (#9071, the #9109 reviews).
#[test]
fn a_packed_refs_holding_a_line_that_is_not_a_ref_names_no_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    let header = "# pack-refs with: peeled fully-peeled sorted\n";
    let peeled = "^2222222222222222222222222222222222222222\n";
    write(
        "packed-refs",
        format!("{header}{TIP} refs/heads/lane\n{peeled}{TIP} refs/heads/other\n").as_bytes(),
    );
    assert_eq!(
        tip_of(&clone, "lane").as_deref(),
        Some(TIP),
        "a header, refs and a peeled line"
    );
    for garbage in [
        "garbage\n",
        "# a comment past the header\n",
        "1234 refs/heads/short\n",
        "^not-hex\n",
        "\n",
    ] {
        write(
            "packed-refs",
            format!("{header}{TIP} refs/heads/lane\n{garbage}{TIP} refs/heads/other\n").as_bytes(),
        );
        assert_eq!(tip_of(&clone, "lane"), None, "beside {garbage:?}");
    }
}

/// **A commit id of the wrong length for the repository is no tip**: a SHA-1 repository's ids
/// are 40 digits, and a SHA-256 one's 64, as its `extensions.objectFormat` says; git refuses
/// the other length, loose or packed (#9071, the #9109 review).
#[test]
fn a_commit_id_of_the_wrong_length_for_the_repository_is_no_tip() {
    let long = "3".repeat(64);
    let dir = tempfile::tempdir().unwrap();
    let (clone, write) = a_clone(dir.path());
    write("config", b"[core]\n\trepositoryformatversion = 0\n");
    write("refs/heads/loose", format!("{long}\n").as_bytes());
    write(
        "packed-refs",
        format!("{long} refs/heads/packed\n").as_bytes(),
    );
    assert_eq!(tip_of(&clone, "loose"), None, "64 digits, loose, SHA-1");
    assert_eq!(tip_of(&clone, "packed"), None, "64 digits, packed, SHA-1");

    write(
        "config",
        b"[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha256\n",
    );
    assert_eq!(
        tip_of(&clone, "loose").as_deref(),
        Some(long.as_str()),
        "SHA-256, loose"
    );
    assert_eq!(
        tip_of(&clone, "packed").as_deref(),
        Some(long.as_str()),
        "SHA-256, packed"
    );
    write("refs/heads/short", format!("{TIP}\n").as_bytes());
    assert_eq!(tip_of(&clone, "short"), None, "40 digits, SHA-256");
}

#[test]
fn an_entry_is_written_in_the_order_python_builds_it() {
    let state = State {
        change: Some(41),
        ci: Some("success".into()),
        sigil: "#".into(),
        sha: None,
    };
    let written = crate::pyjson::dumps(&entry("main", 1777980737.0, &state), None, ", ", ": ");

    // Verified against CPython:
    // json.dumps({"branch": "main", "ts": 1777980737.0, "change": 41,
    //             "ci": "success", "sigil": "#"})
    assert_eq!(
        written,
        r##"{"branch": "main", "ts": 1777980737.0, "change": 41, "ci": "success", "sigil": "#"}"##
    );
}

#[test]
fn an_entry_with_nothing_fetched_still_names_the_branch_and_the_instant() {
    let written = crate::pyjson::dumps(&entry("main", 1777980737.0, &empty()), None, ", ", ": ");

    assert_eq!(
        written,
        r#"{"branch": "main", "ts": 1777980737.0, "change": null, "ci": null, "sigil": ""}"#
    );
}

#[test]
fn the_cache_and_the_lock_are_private_and_the_reader_finds_the_cache_where_it_looks() {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    let mut cache = Map::new();
    cache.insert("/x/svc".into(), json!({"branch": "main"}));

    save(&plane, &cache).unwrap();
    mark_done(&plane);

    assert_eq!(
        std::fs::read_to_string(super::cache(&plane)).unwrap(),
        r#"{"/x/svc": {"branch": "main"}}"#
    );
    assert_eq!(std::fs::read_to_string(lock(&plane)).unwrap(), "");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for named in [super::cache(&plane), lock(&plane)] {
            let mode = std::fs::metadata(&named).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{} is {mode:o}", named.display());
        }
    }
}

#[test]
fn a_cache_reached_through_a_link_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let here = std::fs::canonicalize(dir.path()).unwrap();
    let plane = here.join("plane");
    let outside = here.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(plane.join(".charter")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, plane.join(".charter/cache")).unwrap();

    // A link at a DIRECTORY on the way. `private_dir` refuses it and the write never
    // starts.
    assert!(save(&plane, &Map::new()).is_err());
    assert!(!outside.join("glstate.json").exists());
}

#[test]
fn a_cache_that_is_itself_a_link_is_not_written_through() {
    // **The other half, and the one a check on the parent cannot see.** `cistate` says it
    // about the read side in as many words — "a link at `glstate.json` redirects the read
    // exactly as one at the directory does, and a check on the parent cannot see it" —
    // and the write side is the same path with the arrow reversed. `.charter/cache/` here
    // is an ordinary directory; only the file is a link.
    //
    // It is held by TWO things at once, deliberately: the walk in `rewrite::replace` and
    // the rename, which replaces a name rather than following it (#434). The walk answers
    // about a path and does not hold it; a link that arrives after it is replaced, never
    // written through — so neither alone going missing shows up here.
    // What this pins is the property, and what a mutation of ONE of them proves is only
    // that the other is still there.
    let dir = tempfile::tempdir().unwrap();
    let here = std::fs::canonicalize(dir.path()).unwrap();
    let plane = here.join("plane");
    let outside = here.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("theirs.json"), "NOT CHARTER'S\n").unwrap();
    std::fs::create_dir_all(plane.join(".charter/cache")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.join("theirs.json"), super::cache(&plane)).unwrap();

    assert!(save(&plane, &Map::new()).is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join("theirs.json")).unwrap(),
        "NOT CHARTER'S\n",
        "the cache was written through the link"
    );
}

#[test]
fn a_cache_write_that_dies_before_its_rename_leaves_the_old_cache_whole() {
    // #434: the cache and the lock are replaced whole, not truncated and refilled in
    // place, so a refresh killed mid-write leaves the previous cache readable.
    let dir = tempfile::tempdir().unwrap();
    let plane = dir.path().to_path_buf();
    std::fs::create_dir_all(plane.join(".charter/cache")).unwrap();
    std::fs::write(super::cache(&plane), "{\"old\": 1}").unwrap();
    let _killed = crate::rewrite::hook::set(|_, _| Err(io::Error::other("killed")));

    assert!(save(&plane, &Map::new()).is_err());

    assert_eq!(
        std::fs::read_to_string(super::cache(&plane)).unwrap(),
        "{\"old\": 1}"
    );
}
