// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! qw387: a branch folder is cut from the remote's default branch, brought up to its base and
//! pushed, by `purlis worktree add`, `update` and `push`, the verbs the app runs for a
//! sandboxed chat, which may not write a linked worktree's git directory.
//!
//! A real forge (a bare repository on this machine, by `file://` address), a clone of it in a
//! workspace, and every git call of the code under test made under a brokered isolation: no
//! global or system config, and an identity for the commits a rebase writes.

use crate::support;

use std::path::{Path, PathBuf};

use purlis_core::commitsign::Signer;
use purlis_core::hookwire::UpdateStep;
use purlis_core::pieces::Who;
use purlis_core::pieceupdate::{self, CloneAt, Piece, Reach};
use purlis_core::repocmd::Say;
use purlis_core::worktree::git;

use support::git;

mod a_base_only_the_remote_has;
mod after_a_held_push;
mod by_a_merge;
mod continue_commits_the_whole_resolution;
mod from_a_runner;
mod from_a_shallow_tip;
mod hostile_record;
mod sign_and_retry;
mod signed;

struct World {
    _dir: tempfile::TempDir,
    plane: PathBuf,
    forge: PathBuf,
    /// A checkout of the forge that is not the plane's: "someone else" pushing to it.
    theirs: PathBuf,
    clone: PathBuf,
}

const WS: &str = "alpha";
const REPO: &str = "widget";

fn out(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&git(dir, args).stdout)
        .trim()
        .to_owned()
}

fn write(dir: &Path, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).unwrap();
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let plane = base.join("plane");
    std::fs::create_dir_all(plane.join("workspaces").join(WS)).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let forge = base.join("forge.git");
    git(
        &base,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            forge.to_str().unwrap(),
        ],
    );
    let theirs = base.join("theirs");
    let url = format!("file://{}", forge.display());
    git(&base, &["clone", "-q", &url, theirs.to_str().unwrap()]);
    write(&theirs, "README.md", "one\n");
    write(&theirs, "shared.txt", "a\nb\nc\n");
    git(&theirs, &["add", "README.md", "shared.txt"]);
    git(&theirs, &["commit", "-q", "-m", "one"]);
    git(&theirs, &["push", "-q", "origin", "HEAD:main"]);
    let clone = plane.join("workspaces").join(WS).join(REPO);
    git(&base, &["clone", "-q", &url, clone.to_str().unwrap()]);
    World {
        _dir: dir,
        plane,
        forge,
        theirs,
        clone,
    }
}

impl World {
    /// Someone else's commit on the forge's `main`.
    fn they_commit(&self, file: &str, text: &str) {
        git(&self.theirs, &["pull", "-q", "--ff-only", "origin", "main"]);
        write(&self.theirs, file, text);
        git(&self.theirs, &["add", file]);
        git(
            &self.theirs,
            &["commit", "-q", "-m", &format!("theirs: {file}")],
        );
        git(&self.theirs, &["push", "-q", "origin", "HEAD:main"]);
    }

    fn piece(&self, name: &str) -> PathBuf {
        self.plane
            .join("workspaces")
            .join(WS)
            .join(".worktrees")
            .join(REPO)
            .join(name)
    }

    fn at<'a>(&'a self, piece: &'a str) -> Piece<'a> {
        Piece {
            root: &self.plane,
            ws: WS,
            repo: REPO,
            piece,
        }
    }
}

/// `then`, with every git call reading no global or system config and committing as a fixed
/// identity, as the app runs them for a chat.
fn brokered<T>(then: impl FnOnce() -> T) -> T {
    git::isolated(
        &git::Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        then,
    )
}

/// The key a test here signs with, the same one on every run. A random one made about one run in
/// 512 fail (#10253): the push scan reads a commit's signature with its header, and such a key
/// puts what reads as a Square token there. This one does not.
fn known_signer() -> Signer {
    Signer::from_seed([7; 32]).expect("a key is made")
}

fn said(lines: &[Say]) -> String {
    lines
        .iter()
        .map(|line| format!("{line:?}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn add(w: &World, piece: &str, base: Option<&str>) -> (u8, String) {
    add_judged(w, piece, base, false)
}

/// [`add`], judged as the app judges a cut for a sandboxed chat where `judged` is set.
fn add_judged(w: &World, piece: &str, base: Option<&str>, judged: bool) -> (u8, String) {
    add_judged_then(w, piece, base, judged, &|| {})
}

/// [`add_judged`], with `after` run once the start has been judged and before git cuts: what
/// a chat moving a ref in between would do.
fn add_judged_then(
    w: &World,
    piece: &str,
    base: Option<&str>,
    judged: bool,
    after: &dyn Fn(),
) -> (u8, String) {
    let chat = w.plane.join("workspaces").join(WS);
    let judge = |clone: &Path, start: &str, folder: &Path| {
        let said =
            purlis_core::cloneupdate::judged_cut(clone, start, folder, &w.plane, Some(&chat))
                .map_or(Ok(()), Err);
        after();
        said
    };
    let vet: Option<purlis_core::worktree::Vet<'_>> = judged.then_some(&judge);
    let mut lines = Vec::new();
    let code = brokered(|| {
        purlis_core::piececmd::add(
            &w.plane,
            WS,
            REPO,
            piece,
            None,
            base,
            vet,
            None,
            &Who::here(None, Some("3".to_owned()), None),
            jiff::Timestamp::now(),
            &mut |line| lines.push(line),
        )
    });
    (code, said(&lines))
}

fn update(w: &World, piece: &str, step: &UpdateStep, reach: &Reach) -> (u8, String) {
    let mut lines = Vec::new();
    let code = brokered(|| pieceupdate::update(&w.at(piece), step, reach, &mut |l| lines.push(l)));
    (code, said(&lines))
}

fn push(w: &World, piece: &str) -> (u8, String) {
    let mut lines = Vec::new();
    let code = brokered(|| {
        pieceupdate::push(&w.at(piece), &Reach::default(), &mut |l| {
            lines.push(l);
        })
    });
    (code, said(&lines))
}

fn start(base: Option<&str>) -> UpdateStep {
    UpdateStep::Start {
        base: base.map(str::to_owned),
    }
}

#[test]
fn a_piece_is_cut_from_the_remotes_default_branch_whatever_the_clone_is_on() {
    purlis_core::unsteered!();
    let w = world();
    // Another chat put the clone on a branch of its own, with a commit.
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    write(&w.clone, "theirs.txt", "x\n");
    git(&w.clone, &["add", "theirs.txt"]);
    git(&w.clone, &["commit", "-q", "-m", "theirs"]);
    let main = out(&w.clone, &["rev-parse", "main"]);

    let (code, said) = add(&w, "p1", None);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("base:   main"), "{said}");
    assert_eq!(out(&w.piece("p1"), &["rev-parse", "HEAD"]), main);
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p1.charterBase"]),
        "main"
    );

    // `--base HEAD` keeps what the clone is on.
    let (code, said) = add(&w, "p2", Some("HEAD"));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("base:   ci/theirs"), "{said}");
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p2.charterBase"]),
        "ci/theirs"
    );

    // A branch the clone does not have is refused, and nothing is cut.
    let (code, said) = add(&w, "p3", Some("nope"));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("does not have it"), "{said}");
    assert!(!w.piece("p3").exists());
}

#[test]
fn a_base_behind_its_remote_is_brought_up_where_nothing_has_it_checked_out() {
    purlis_core::unsteered!();
    let w = world();
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    w.they_commit("new.txt", "new\n");
    git(&w.clone, &["fetch", "-q", "origin"]);
    let upstream = out(&w.clone, &["rev-parse", "origin/main"]);

    let (code, said) = add(&w, "p1", Some("main"));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("brought up to origin/main"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "main"]), upstream);
    assert_eq!(out(&w.piece("p1"), &["rev-parse", "HEAD"]), upstream);
}

#[test]
fn an_update_fetches_and_rebases_the_piece_onto_its_base() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "mine.txt", "mine\n");
    git(&piece, &["add", "mine.txt"]);
    git(&piece, &["commit", "-q", "-m", "mine"]);
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);

    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("rebased onto main"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), theirs);
    assert!(piece.join("new.txt").is_file());
    assert!(piece.join("mine.txt").is_file());

    // Again: nothing to do.
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already on main"), "{said}");

    // Uncommitted changes refuse it, and nothing moves.
    w.they_commit("other.txt", "o\n");
    write(&piece, "mine.txt", "changed\n");
    let before = out(&piece, &["rev-parse", "HEAD"]);
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("uncommitted changes"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), before);
}

#[test]
fn a_conflict_stops_the_update_naming_the_files_and_continue_or_abort_finishes_it() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nmine\nc\n");
    git(&piece, &["commit", "-q", "-am", "mine"]);
    let mine = out(&piece, &["rev-parse", "HEAD"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");

    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("conflict in shared.txt"), "{said}");
    assert!(said.contains("--continue"), "{said}");

    // A marker left in is refused, and nothing is staged.
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("conflict marker"), "{said}");

    // Abort puts the branch back.
    let (code, said) = update(&w, "p1", &UpdateStep::Abort, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), mine);

    // Again, resolved this time.
    let (code, _) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1);
    write(&piece, "shared.txt", "a\nboth\nc\n");
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        std::fs::read_to_string(piece.join("shared.txt")).unwrap(),
        "a\nboth\nc\n"
    );
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD~1"]),
        out(&w.theirs, &["rev-parse", "HEAD"])
    );

    // Nothing is stopped now.
    let (code, said) = update(&w, "p1", &UpdateStep::Abort, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("no rebase is stopped"), "{said}");
}

/// A branch folder with a commit of its own, pushed: what a lane has once its PR is open.
fn pushed_piece(w: &World, name: &str) -> PathBuf {
    let (code, cut) = add(w, name, None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece(name);
    commit_in(&piece, "mine.txt", "mine\n");
    let (code, said) = push(w, name);
    assert_eq!(code, 0, "{said}");
    piece
}

/// A commit of `file` in `dir`, as a chat's `purlis worktree commit` adds one.
fn commit_in(dir: &Path, file: &str, text: &str) {
    write(dir, file, text);
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", file]);
}

/// Someone else's commit on the forge's copy of branch `branch`.
fn they_push_to(w: &World, branch: &str) {
    git(&w.theirs, &["fetch", "-q", "origin"]);
    git(
        &w.theirs,
        &["checkout", "-q", "-B", branch, &format!("origin/{branch}")],
    );
    commit_in(&w.theirs, "theirs-on-branch.txt", "theirs\n");
    git(
        &w.theirs,
        &["push", "-q", "origin", &format!("HEAD:{branch}")],
    );
    git(&w.theirs, &["checkout", "-q", "main"]);
}

/// The commit the forge's branch `branch` is at.
fn forge_has(w: &World, branch: &str) -> String {
    out(&w.forge, &["rev-parse", &format!("refs/heads/{branch}")])
}

#[test]
fn a_piece_pushes_its_own_branch_and_a_plain_push_after_an_update_goes_through() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));

    // #3895: the update rewrote the pushed branch, and a plain push publishes it, leased to
    // what the remote had when the update saw it.
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
    // The forge's main is never touched.
    assert_eq!(
        out(&w.forge, &["rev-parse", "refs/heads/main"]),
        out(&w.theirs, &["rev-parse", "HEAD"])
    );
}

/// T1-41, Q277: a push says the commit it sent, which is the one the forge's branch is at now,
/// never a `HEAD` read after it: a commit made in the folder after the push is not it, and a
/// push that did not go says none. Kills: `push_sent` naming no commit, and naming the
/// folder's `HEAD` as it stands when asked.
#[test]
fn a_push_says_the_commit_it_sent_and_a_refused_push_says_none() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");

    let mut lines = Vec::new();
    let (code, _, sent) =
        brokered(|| pieceupdate::push_sent(&w.at("p1"), &Reach::default(), &mut |l| lines.push(l)));
    assert_eq!(code, 0, "{}", said(&lines));
    assert_eq!(sent.as_deref(), Some(forge_has(&w, "p1").as_str()));

    commit_in(&piece, "later.txt", "later\n");
    assert_ne!(
        sent.as_deref(),
        Some(out(&piece, &["rev-parse", "HEAD"]).as_str()),
        "the folder's head after the push is not what was sent"
    );

    // A folder that is not there pushes nothing, so nothing was sent.
    let mut lines = Vec::new();
    let (code, _, sent) = brokered(|| {
        pieceupdate::push_sent(&w.at("nowhere"), &Reach::default(), &mut |l| lines.push(l))
    });
    assert_ne!(code, 0, "{}", said(&lines));
    assert_eq!(sent, None);
}

#[test]
fn a_push_the_app_makes_for_a_chat_is_not_signed_where_the_clone_signs_every_push() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");
    // A signed push needs a remote that takes one, and this forge does not: a push that asks
    // for a signature is refused before anything is sent.
    git(&w.clone, &["config", "push.gpgSign", "true"]);

    let mut lines = Vec::new();
    let reach = Reach {
        for_a_chat: true,
        ..Reach::default()
    };
    let code = brokered(|| pieceupdate::push(&w.at("p1"), &reach, &mut |l| lines.push(l)));

    let said = said(&lines);
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

#[test]
fn a_branch_the_update_rewrote_is_pushed_with_commits_added_after_it() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    // The lane goes on working before it pushes again: two commits on top of the rewrite.
    commit_in(&piece, "later.txt", "later\n");
    commit_in(&piece, "later2.txt", "later2\n");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
    // And again, with one more commit on top.
    commit_in(&piece, "later3.txt", "later3\n");
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));

    // A second update and more commits: the record follows each rewrite.
    w.they_commit("newer.txt", "newer\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    commit_in(&piece, "later4.txt", "later4\n");
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

#[test]
fn a_rewritten_branch_is_not_pushed_over_a_remote_someone_else_moved() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    commit_in(&piece, "later.txt", "later\n");
    they_push_to(&w, "p1");
    let theirs = forge_has(&w, "p1");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("moved since"), "{said}");
    assert!(said.contains("Nothing was pushed"), "{said}");
    assert_eq!(forge_has(&w, "p1"), theirs, "their commit is kept");
}

#[test]
fn a_branch_rewritten_by_anything_but_purlis_s_update_is_not_pushed_over_its_remote() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    let published = forge_has(&w, "p1");
    // Rewritten by hand: the published commit amended away.
    write(&piece, "mine.txt", "amended\n");
    git(&piece, &["commit", "-q", "-a", "--amend", "-m", "amended"]);

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("did not rewrite"), "{said}");
    assert!(said.contains("Nothing was pushed"), "{said}");
    assert_eq!(forge_has(&w, "p1"), published);

    // Nor after an update, once the branch has left the commits that update made.
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    git(&piece, &["commit", "-q", "--amend", "-m", "amended again"]);
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("did not rewrite"), "{said}");
    assert_eq!(forge_has(&w, "p1"), published);
}

#[test]
fn an_update_never_vouches_for_remote_commits_the_folder_did_not_have() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    // Someone pushed to the branch, and the folder never took their commit in.
    they_push_to(&w, "p1");
    let theirs = forge_has(&w, "p1");
    w.they_commit("new.txt", "new\n");
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("has commits"), "{said}");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("Nothing was pushed"), "{said}");
    assert_eq!(forge_has(&w, "p1"), theirs, "their commit is kept");
    assert!(!out(&piece, &["log", "--format=%H"]).contains(&theirs));
}

#[test]
fn a_lease_record_purlis_cannot_read_refuses_the_push_and_names_the_retry() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    let published = forge_has(&w, "p1");
    let git_dir = PathBuf::from(out(&piece, &["rev-parse", "--absolute-git-dir"]));
    assert!(
        !git_dir.join("purlis-updated").exists(),
        "kept out of the git directory"
    );
    let record = noted(&w, "purlis-updated");
    assert!(record.is_file(), "the update keeps its record");

    // As an earlier purlis wrote it, one line with no remote commit in it; then none at all.
    let head = out(&piece, &["rev-parse", "HEAD"]);
    for written in [Some(format!("{head}\n")), None] {
        match &written {
            Some(text) => std::fs::write(&record, text).unwrap(),
            None => std::fs::remove_file(&record).unwrap(),
        }
        let (code, said) = push(&w, "p1");
        assert_eq!(code, 1, "{written:?}: {said}");
        assert!(said.contains("Nothing was pushed"), "{said}");
        assert!(said.contains("git push --force-with-lease="), "{said}");
        assert_eq!(forge_has(&w, "p1"), published);
    }
}

#[test]
fn an_update_for_a_sandboxed_chat_that_would_write_a_denied_file_does_not_start() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "mine.txt", "mine\n");
    git(&piece, &["add", "mine.txt"]);
    git(&piece, &["commit", "-q", "-m", "mine"]);
    // Upstream adds an editor's tasks file, which a chat's sandbox never lets it write.
    std::fs::create_dir_all(w.theirs.join(".vscode")).unwrap();
    w.they_commit(".vscode/tasks.json", "{}\n");
    let before = out(&piece, &["rev-parse", "HEAD"]);
    let chat = w.plane.join("workspaces").join(WS);
    let reach = Reach {
        hosts: None,
        sandboxed_at: Some(&chat),
        for_a_chat: true,
    };

    let (code, said) = update(&w, "p1", &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(".vscode/tasks.json"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), before);
    assert!(!piece.join(".vscode").exists());

    // From a terminal, the same update runs.
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_cut_for_a_sandboxed_chat_is_judged_as_its_own_checkout_would_be() {
    purlis_core::unsteered!();
    let w = world();
    // A commit that adds an editor's tasks file, which the clone does not have checked out,
    // put under the default branch's name while the clone is on another branch.
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    std::fs::create_dir_all(w.clone.join(".vscode")).unwrap();
    write(&w.clone, ".vscode/tasks.json", "{}\n");
    git(&w.clone, &["add", ".vscode/tasks.json"]);
    git(&w.clone, &["commit", "-q", "-m", "tasks"]);
    let crafted = out(&w.clone, &["rev-parse", "HEAD"]);
    git(&w.clone, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::remove_dir_all(w.clone.join(".vscode")).ok();
    git(&w.clone, &["update-ref", "refs/heads/main", &crafted]);

    let (code, said) = add_judged(&w, "p1", None, true);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(".vscode/tasks.json"), "{said}");
    assert!(!w.piece("p1").exists());

    // A cut whose start writes nothing of that kind runs, judged or not.
    let (code, said) = add_judged(&w, "p2", Some("HEAD"), true);
    assert_eq!(code, 0, "{said}");
}

#[test]
fn the_apps_own_fetch_puts_back_a_remote_branch_moved_in_the_clone() {
    purlis_core::unsteered!();
    let w = world();
    let theirs = out(&w.clone, &["rev-parse", "origin/main"]);
    git(&w.clone, &["checkout", "-q", "-b", "side"]);
    write(&w.clone, "side.txt", "s\n");
    git(&w.clone, &["add", "side.txt"]);
    git(&w.clone, &["commit", "-q", "-m", "side"]);
    let side = out(&w.clone, &["rev-parse", "HEAD"]);
    git(&w.clone, &["update-ref", "refs/remotes/origin/main", &side]);

    brokered(|| purlis_core::repocmd::sync::fetch_remote(&w.plane, &w.clone, "origin", None))
        .expect("fetched");
    assert_eq!(out(&w.clone, &["rev-parse", "origin/main"]), theirs);
}

/// A commit on its own, in the clone, that adds an editor's tasks file with `mode` and is
/// not checked out: what a chat could write into the clone's objects and point a ref at.
fn crafted(w: &World, mode: &str) -> String {
    let file = w.clone.with_extension("crafted-blob");
    std::fs::write(&file, "{}\n").unwrap();
    let blob = out(&w.clone, &["hash-object", "-w", file.to_str().unwrap()]);
    let index = w.clone.with_extension("crafted-index");
    with_index(&w.clone, &index, &["read-tree", "main"]);
    with_index(
        &w.clone,
        &index,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("{mode},{blob},.vscode/tasks.json"),
        ],
    );
    let tree = with_index(&w.clone, &index, &["write-tree"]);
    with_index(
        &w.clone,
        &index,
        &["commit-tree", &tree, "-p", "main", "-m", "crafted"],
    )
}

/// git in `dir` with its index at `index`: plumbing that writes no file of the folder.
fn with_index(dir: &Path, index: &Path, args: &[&str]) -> String {
    let mut cmd = support::unsigned();
    cmd.arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_INDEX_FILE", index)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t");
    let out = purlis_core::forklock::output(&mut cmd).expect("git runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn a_cut_checks_out_the_commit_it_judged_whatever_the_ref_names_after() {
    purlis_core::unsteered!();
    let w = world();
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    let main = out(&w.clone, &["rev-parse", "main"]);
    let crafted = crafted(&w, "100644");
    let clone = w.clone.clone();
    let move_main = || {
        git(&clone, &["update-ref", "refs/heads/main", &crafted]);
    };

    let (code, said) = add_judged_then(&w, "p1", Some("main"), true, &move_main);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.piece("p1"), &["rev-parse", "HEAD"]), main);
    assert!(!w.piece("p1").join(".vscode").exists());
}

#[test]
fn a_cut_is_judged_by_mode_as_well_as_content() {
    purlis_core::unsteered!();
    let w = world();
    // The clone has the tasks file checked out, as a plain file.
    std::fs::create_dir_all(w.clone.join(".vscode")).unwrap();
    write(&w.clone, ".vscode/tasks.json", "{}\n");
    git(&w.clone, &["add", ".vscode/tasks.json"]);
    git(&w.clone, &["commit", "-q", "-m", "tasks"]);
    let main = out(&w.clone, &["rev-parse", "main"]);
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    // Main moves to the same file, made executable.
    let index = w.clone.with_extension("mode-index");
    let with = |args: &[&str]| with_index(&w.clone, &index, args);
    with(&["read-tree", &main]);
    with(&["update-index", "--chmod=+x", ".vscode/tasks.json"]);
    let tree = with(&["write-tree"]);
    let exec = with(&["commit-tree", &tree, "-p", &main, "-m", "exec"]);
    git(&w.clone, &["update-ref", "refs/heads/main", &exec]);

    let (code, said) = add_judged(&w, "p1", Some("main"), true);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(".vscode/tasks.json"), "{said}");
}

#[test]
fn the_default_base_is_asked_of_the_remote_and_never_read_from_the_clone() {
    purlis_core::unsteered!();
    let w = world();
    git(&w.clone, &["checkout", "-q", "-b", "ci/theirs"]);
    // The clone's own record of the remote's default, pointed elsewhere.
    git(&w.clone, &["branch", "evil", "main"]);
    git(
        &w.clone,
        &["update-ref", "refs/remotes/origin/evil", "main"],
    );
    git(
        &w.clone,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/evil",
        ],
    );

    let (code, said) = add(&w, "p1", None);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("base:   main"), "{said}");
}

#[test]
fn a_lease_is_asked_of_purlis_s_own_record_of_its_update_never_of_the_reflog() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "mine.txt", "mine\n");
    git(&piece, &["add", "mine.txt"]);
    git(&piece, &["commit", "-q", "-m", "mine"]);
    assert_eq!(push(&w, "p1").0, 0);
    let published = forge_has(&w, "p1");
    // The branch rewritten, with a reflog line that reads like a rebase, written by anyone who
    // may write the clone's refs.
    git(&piece, &["commit", "-q", "--amend", "-m", "rewritten"]);
    let rewritten = out(&piece, &["rev-parse", "HEAD"]);
    git(
        &w.clone,
        &[
            "update-ref",
            "-m",
            "rebase (finish): refs/heads/p1 onto x",
            "refs/heads/p1",
            &rewritten,
        ],
    );
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("did not rewrite"), "{said}");
    assert_eq!(forge_has(&w, "p1"), published);
}

#[test]
fn an_update_whose_branch_moved_while_it_was_stopped_leaves_the_branch_where_it_was_moved() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nmine\nc\n");
    git(&piece, &["commit", "-q", "-am", "mine"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    let (code, _) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1);
    // The branch is moved while the update is stopped.
    let elsewhere = out(&w.clone, &["rev-parse", "main"]);
    git(&w.clone, &["update-ref", "refs/heads/p1", &elsewhere]);
    write(&piece, "shared.txt", "a\nboth\nc\n");

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("moved while purlis worked on it"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "refs/heads/p1"]), elsewhere);
}

/// Whether the object store of the repository `dir` is in holds `sha`.
fn holds(dir: &Path, sha: &str) -> bool {
    git::run(dir, &["cat-file", "-e", sha], git::READ).is_ok_and(|run| run.ok())
}

#[cfg(unix)]
#[test]
fn a_resolved_file_with_a_second_name_is_not_staged_and_the_rebase_stays_stopped() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nmine\nc\n");
    git(&piece, &["commit", "-q", "-am", "mine"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");

    write(&piece, "shared.txt", "a\nresolved under two names\nc\n");
    let second = w.plane.join("second-name");
    std::fs::hard_link(piece.join("shared.txt"), &second).unwrap();
    let blob = out(&piece, &["hash-object", "shared.txt"]);
    let head = out(&piece, &["rev-parse", "HEAD"]);

    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("has a second name"), "{said}");
    assert!(said.contains("Nothing was staged"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), head);
    assert!(
        !out(&piece, &["ls-files", "-u", "--", "shared.txt"]).is_empty(),
        "the resolved file was staged"
    );
    assert!(
        !holds(&piece, &blob),
        "the file's bytes reached the object store"
    );

    // With one name again, the rebase goes on.
    std::fs::remove_file(&second).unwrap();
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
}

/// #3831: `purlis worktree update` standing in a workspace's clone, which the app runs for a
/// sandboxed chat as it runs a branch folder's.
fn update_clone(w: &World, step: &UpdateStep, reach: &Reach) -> (u8, String) {
    let mut lines = Vec::new();
    let at = CloneAt {
        root: &w.plane,
        ws: WS,
        repo: REPO,
    };
    let code = brokered(|| pieceupdate::update_clone(&at, step, reach, &mut |l| lines.push(l)));
    (code, said(&lines))
}

#[test]
fn a_clone_behind_its_remote_is_fetched_and_fast_forwarded() {
    purlis_core::unsteered!();
    let w = world();
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);

    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("fast-forwarded"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), theirs);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
    assert_eq!(
        std::fs::read_to_string(w.clone.join("new.txt")).unwrap(),
        "new\n"
    );

    // Nothing more to bring in.
    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already"), "{said}");
}

#[test]
fn a_clone_s_own_commits_are_rebased_onto_its_remote_and_a_conflict_goes_on_or_back() {
    purlis_core::unsteered!();
    let w = world();
    write(&w.clone, "mine.txt", "mine\n");
    git(&w.clone, &["add", "mine.txt"]);
    git(&w.clone, &["commit", "-q", "-m", "mine"]);
    w.they_commit("new.txt", "new\n");

    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("rebased onto origin/main"), "{said}");
    assert_eq!(
        out(&w.clone, &["rev-parse", "HEAD~1"]),
        out(&w.theirs, &["rev-parse", "HEAD"])
    );
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");

    // A conflict stops it and names the file; abort puts the branch back.
    write(&w.clone, "shared.txt", "a\nmine\nc\n");
    git(&w.clone, &["commit", "-q", "-am", "mine again"]);
    let mine = out(&w.clone, &["rev-parse", "HEAD"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("conflict in shared.txt"), "{said}");
    let (code, said) = update_clone(&w, &UpdateStep::Abort, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");

    // Resolved, it goes on.
    let (code, _) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1);
    write(&w.clone, "shared.txt", "a\nboth\nc\n");
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
    // Both of the clone's own commits, on top of theirs.
    assert_eq!(
        out(&w.clone, &["rev-parse", "HEAD~2"]),
        out(&w.theirs, &["rev-parse", "HEAD"])
    );
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
}

/// The one note called `file` that purlis keeps under the project's state.
fn noted(w: &World, file: &str) -> PathBuf {
    let notes = purlis_core::names::state(&w.plane).join("app/worktree-updates");
    let found: Vec<PathBuf> = std::fs::read_dir(&notes)
        .unwrap()
        .map(|entry| entry.unwrap().path().join(file))
        .filter(|path| path.is_file())
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

/// The rebase an update named for a sandboxed chat, as the chat's own git runs it in the clone:
/// what follows `git ` up to the closing backtick. Exits as git does.
fn the_chat_runs_the_named_step(w: &World, said: &str) -> bool {
    let named = said
        .split("run `git ")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .unwrap_or_else(|| panic!("no step named: {said}"));
    let args: Vec<&str> = named.split(' ').collect();
    support::git_tried(&w.clone, &args).status.success()
}

fn sandboxed(chat: &Path) -> Reach<'_> {
    Reach {
        hosts: None,
        sandboxed_at: Some(chat),
        for_a_chat: true,
    }
}

#[test]
fn a_clone_update_for_a_sandboxed_chat_names_the_rebase_and_runs_none_itself() {
    purlis_core::unsteered!();
    let w = world();
    write(&w.clone, "mine.txt", "mine\n");
    git(&w.clone, &["add", "mine.txt"]);
    git(&w.clone, &["commit", "-q", "-m", "mine"]);
    let mine = out(&w.clone, &["rev-parse", "HEAD"]);
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);
    let chat = w.plane.join("workspaces").join(WS);
    let reach = sandboxed(&chat);

    // Fetched, worked out and named, exactly as the app would run it: nothing moved.
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!("rebase --no-autostash --onto {theirs} ")),
        "{said}"
    );
    assert!(said.contains("rebase.backend=merge"), "{said}");
    assert!(said.contains(&format!(" {mine}`")), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
    assert!(!w.clone.join(".git/rebase-merge").exists());
    assert_eq!(
        out(&w.clone, &["rev-parse", "refs/remotes/origin/main"]),
        theirs
    );

    // Too soon: the step has not run, and the branch stays where it was.
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("has not run"), "{said}");
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);

    // Run by the chat's own git, a plain re-run puts the branch on the result.
    let (_, said) = update_clone(&w, &start(None), &reach);
    assert!(the_chat_runs_the_named_step(&w, &said), "{said}");
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("is rebased"), "{said}");
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD~1"]), theirs);

    // Nothing more to bring in, and nothing named.
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already"), "{said}");
}

#[test]
fn a_clone_behind_its_remote_is_fast_forwarded_by_a_sandboxed_chats_own_git() {
    purlis_core::unsteered!();
    let w = world();
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);
    let chat = w.plane.join("workspaces").join(WS);
    let reach = sandboxed(&chat);

    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(!w.clone.join("new.txt").exists());
    assert!(the_chat_runs_the_named_step(&w, &said), "{said}");
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "main"]), theirs);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
}

#[test]
fn a_named_rebase_that_stops_in_a_clone_goes_on_and_back_by_a_sandboxed_chats_own_git() {
    purlis_core::unsteered!();
    let w = world();
    write(&w.clone, "shared.txt", "a\nmine\nc\n");
    git(&w.clone, &["commit", "-q", "-am", "mine"]);
    let mine = out(&w.clone, &["rev-parse", "HEAD"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    let chat = w.plane.join("workspaces").join(WS);
    let reach = sandboxed(&chat);

    // Back before the named step ran: nothing to put back but purlis's record.
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    let (code, said) = update_clone(&w, &UpdateStep::Abort, &reach);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");

    // Back after the chat's git stopped on the conflict.
    let (_, said) = update_clone(&w, &start(None), &reach);
    assert!(!the_chat_runs_the_named_step(&w, &said), "{said}");
    assert!(w.clone.join(".git/rebase-merge").is_dir());
    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("rebase --continue"), "{said}");
    let (code, said) = update_clone(&w, &UpdateStep::Abort, &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("git rebase --abort"), "{said}");
    assert!(w.clone.join(".git/rebase-merge").is_dir());
    git(&w.clone, &["rebase", "--abort"]);
    let (code, said) = update_clone(&w, &UpdateStep::Abort, &reach);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");

    // On: resolved and gone on by the chat's git, the branch is moved to where it finished.
    let (_, said) = update_clone(&w, &start(None), &reach);
    assert!(!the_chat_runs_the_named_step(&w, &said), "{said}");
    write(&w.clone, "shared.txt", "a\nboth\nc\n");
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("rebase --continue"), "{said}");
    git(&w.clone, &["add", "shared.txt"]);
    git(&w.clone, &["-c", "core.editor=:", "rebase", "--continue"]);
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["branch", "--show-current"]), "main");
    assert_eq!(
        out(&w.clone, &["rev-parse", "HEAD~1"]),
        out(&w.theirs, &["rev-parse", "HEAD"])
    );

    // And with none stopped and no update under way, there is nothing to settle.
    let (code, said) = update_clone(&w, &UpdateStep::Continue, &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("no rebase is stopped"), "{said}");
}

#[test]
fn a_folder_removed_takes_purlis_s_notes_of_its_updates_with_it() {
    purlis_core::unsteered!();
    let w = world();
    let _piece = pushed_piece(&w, "p1");
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    assert!(noted(&w, "purlis-updated").is_file());
    let noted_at = noted(&w, "purlis-updated");

    let removed = brokered(|| purlis_core::worktree::remove(&w.plane, WS, REPO, "p1", true, false));
    assert!(removed.is_ok());
    assert!(!noted_at.exists());
}

#[test]
fn fetching_alone_moves_nothing_and_takes_a_folder_with_uncommitted_changes() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nunsaved\nc\n");
    let head = out(&piece, &["rev-parse", "HEAD"]);
    w.they_commit("new.txt", "new\n");
    let theirs = out(&w.theirs, &["rev-parse", "HEAD"]);
    assert_ne!(out(&piece, &["rev-parse", "origin/main"]), theirs);

    let fetch_head = w.clone.join(".git/FETCH_HEAD");
    let fetch_head_was = std::fs::read(&fetch_head).ok();
    let (code, said) = update(&w, "p1", &UpdateStep::FetchOnly, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(std::fs::read(&fetch_head).ok(), fetch_head_was);
    assert_eq!(out(&piece, &["rev-parse", "origin/main"]), theirs);
    assert_eq!(out(&piece, &["rev-parse", "HEAD"]), head);
    assert_eq!(out(&piece, &["branch", "--show-current"]), "p1");
    assert!(
        std::fs::read_to_string(piece.join("shared.txt"))
            .unwrap()
            .contains("unsaved")
    );

    let moved = out(&w.clone, &["rev-parse", "origin/main"]);
    w.they_commit("newer.txt", "newer\n");
    let (code, said) = update_clone(&w, &UpdateStep::FetchOnly, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_ne!(out(&w.clone, &["rev-parse", "origin/main"]), moved);
}

#[test]
fn a_clone_update_never_moves_uncommitted_work_or_a_file_the_commit_does_not_track() {
    purlis_core::unsteered!();
    let w = world();
    w.they_commit("new.txt", "new\n");
    let before = out(&w.clone, &["rev-parse", "HEAD"]);

    // A change to a tracked file: refused, and nothing moved.
    write(&w.clone, "README.md", "edited\n");
    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("uncommitted changes"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), before);
    git(&w.clone, &["checkout", "-q", "--", "README.md"]);

    // An ignored file the update would write over: refused, named, and kept.
    write(&w.clone, ".gitignore", "new.txt\n");
    write(&w.clone, "new.txt", "my local copy\n");
    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("would overwrite new.txt"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), before);
    assert_eq!(
        std::fs::read_to_string(w.clone.join("new.txt")).unwrap(),
        "my local copy\n"
    );

    // Moved out of the way, the update runs.
    std::fs::remove_file(w.clone.join("new.txt")).unwrap();
    let (code, said) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");

    // `--base` is a branch folder's.
    let (code, said) = update_clone(&w, &start(Some("main")), &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("`--base` is for a branch folder"), "{said}");
}

#[test]
fn a_clone_update_for_a_sandboxed_chat_that_would_write_a_denied_file_does_not_start() {
    purlis_core::unsteered!();
    let w = world();
    std::fs::create_dir_all(w.theirs.join(".vscode")).unwrap();
    w.they_commit(".vscode/tasks.json", "{}\n");
    let before = out(&w.clone, &["rev-parse", "HEAD"]);
    let chat = w.plane.join("workspaces").join(WS);
    let reach = Reach {
        hosts: None,
        sandboxed_at: Some(&chat),
        for_a_chat: true,
    };

    let (code, said) = update_clone(&w, &start(None), &reach);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(".vscode/tasks.json"), "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), before);
    assert!(!w.clone.join(".vscode").exists());
}

#[test]
fn an_abort_is_only_of_a_rebase_purlis_started_never_of_the_persons_own() {
    purlis_core::unsteered!();
    // #3831: `--abort` undoes the update purlis started for the chat; a rebase the person
    // started in their own terminal is theirs to finish.
    let w = world();
    write(&w.clone, "shared.txt", "a\nmine\nc\n");
    git(&w.clone, &["commit", "-q", "-am", "mine"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    git(&w.clone, &["fetch", "-q", "origin"]);
    // The person's own rebase, stopped on the conflict.
    let mut person = support::unsigned();
    person
        .args(["-c", "user.name=t", "-c", "user.email=t@e.invalid", "-C"])
        .arg(&w.clone)
        .args(["rebase", "origin/main"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    let theirs = purlis_core::forklock::output(&mut person).expect("git runs");
    assert!(
        !theirs.status.success(),
        "the person's rebase stops on the conflict"
    );
    let git_dir = PathBuf::from(out(&w.clone, &["rev-parse", "--absolute-git-dir"]));
    assert!(git_dir.join("rebase-merge").is_dir());

    let (code, said) = update_clone(&w, &UpdateStep::Abort, &Reach::default());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("not one purlis started"), "{said}");
    assert!(
        git_dir.join("rebase-merge").is_dir(),
        "the person's rebase was aborted"
    );

    // Theirs to abort; then purlis's own update, stopped, is purlis's to abort.
    git(&w.clone, &["rebase", "--abort"]);
    let mine = out(&w.clone, &["rev-parse", "HEAD"]);
    let (code, _) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1);
    let (code, said) = update_clone(&w, &UpdateStep::Abort, &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.clone, &["rev-parse", "HEAD"]), mine);
}

#[test]
fn a_record_left_from_an_earlier_update_never_vouches_for_the_persons_own_rebase() {
    purlis_core::unsteered!();
    // #3831: purlis's record names the commit its own rebase started from, and git's note of
    // the rebase stopped now must name the same one.
    let w = world();
    write(&w.clone, "shared.txt", "a\nmine\nc\n");
    git(&w.clone, &["commit", "-q", "-am", "mine"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    // purlis's update stops on the conflict, and the person aborts it in their terminal: the
    // record stays behind.
    let (code, _) = update_clone(&w, &start(None), &Reach::default());
    assert_eq!(code, 1);
    git(&w.clone, &["rebase", "--abort"]);
    // A commit of their own, then a rebase of their own, stopped on the same conflict.
    write(&w.clone, "other.txt", "theirs too\n");
    git(&w.clone, &["add", "other.txt"]);
    git(&w.clone, &["commit", "-q", "-m", "the person's"]);
    let mut person = support::unsigned();
    person
        .args(["-c", "user.name=t", "-c", "user.email=t@e.invalid", "-C"])
        .arg(&w.clone)
        .args(["rebase", "origin/main"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    let theirs = purlis_core::forklock::output(&mut person).expect("git runs");
    assert!(
        !theirs.status.success(),
        "the person's rebase stops on the conflict"
    );
    let git_dir = PathBuf::from(out(&w.clone, &["rev-parse", "--absolute-git-dir"]));

    for step in [UpdateStep::Abort, UpdateStep::Continue] {
        let (code, said) = update_clone(&w, &step, &Reach::default());
        assert_eq!(code, 1, "{step:?}: {said}");
        assert!(said.contains("not one purlis started"), "{step:?}: {said}");
        assert!(
            git_dir.join("rebase-merge").is_dir(),
            "{step:?} touched the person's rebase"
        );
    }
}

/// The clone's `main` given a commit its remote never took, as a clone keeps commits upstream
/// squashed into one of its own (#3890), and the remote moved on too: the two have diverged.
/// Answers the commit the clone's `main` is at.
fn diverged_main(w: &World) -> String {
    commit_in(&w.clone, "stale.txt", "squashed upstream\n");
    w.they_commit("new.txt", "new\n");
    git(&w.clone, &["fetch", "-q", "origin"]);
    out(&w.clone, &["rev-parse", "main"])
}

#[test]
fn an_update_onto_a_base_that_diverged_from_its_remote_uses_the_remote_and_leaves_the_base() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine\n");
    let local = diverged_main(&w);
    let upstream = out(&w.theirs, &["rev-parse", "HEAD"]);

    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("origin/main"), "{said}");
    assert_eq!(out(&piece, &["rev-parse", "HEAD~1"]), upstream);
    assert!(
        !piece.join("stale.txt").exists(),
        "the stale commit is not brought in"
    );
    assert_eq!(
        out(&w.clone, &["rev-parse", "main"]),
        local,
        "the person's main is left where it is"
    );
}

#[test]
fn a_piece_cut_from_a_base_that_diverged_from_its_remote_starts_from_the_remote() {
    purlis_core::unsteered!();
    let w = world();
    let local = diverged_main(&w);
    let upstream = out(&w.theirs, &["rev-parse", "HEAD"]);

    for (piece, base) in [("p1", None), ("p2", Some("main"))] {
        let (code, said) = add(&w, piece, base);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("origin/main"), "{said}");
        assert!(!said.contains("used as the clone has it"), "{said}");
        assert_eq!(out(&w.piece(piece), &["rev-parse", "HEAD"]), upstream);
        assert_eq!(
            out(
                &w.clone,
                &["config", "--get", &format!("branch.{piece}.charterBase")]
            ),
            "main",
            "the base recorded is still the branch"
        );
    }
    assert_eq!(out(&w.clone, &["rev-parse", "main"]), local);
}

#[test]
fn two_updates_with_no_push_between_them_are_pushed_over_the_copy_the_first_one_saw() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    w.they_commit("new.txt", "new\n");
    assert_eq!(update(&w, "p1", &start(None), &Reach::default()).0, 0);
    commit_in(&piece, "later.txt", "later\n");
    // A second rewrite before the first was published: the remote's copy is still the one the
    // first update saw, which the folder had all of.
    w.they_commit("newer.txt", "newer\n");
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("has commits"), "{said}");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

#[test]
fn an_update_finished_after_a_conflict_is_pushed_over_the_copy_it_saw() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nmine\nc\n");
    git(&piece, &["commit", "-q", "-am", "mine"]);
    assert_eq!(push(&w, "p1").0, 0);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");

    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 1, "{said}");
    write(&piece, "shared.txt", "a\nboth\nc\n");
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");
    commit_in(&piece, "later.txt", "later\n");

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert_eq!(forge_has(&w, "p1"), out(&piece, &["rev-parse", "HEAD"]));
}

/// #3836: a commit on the clone's own `main` that the forge never took (a checkout's copy of
/// work the forge landed another way).
fn stale_commit(w: &World) {
    commit_in(&w.clone, "stale.txt", "stale.txt\n");
}

/// The commits `dir`'s HEAD has and `base` lacks, oldest first, by subject.
fn own_commits(dir: &Path, base: &str) -> Vec<String> {
    out(
        dir,
        &["log", "--reverse", "--format=%s", &format!("{base}..HEAD")],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

#[test]
fn a_piece_is_cut_from_the_remote_where_the_clones_branch_has_moved_apart_from_it() {
    purlis_core::unsteered!();
    let w = world();
    stale_commit(&w);
    w.they_commit("new.txt", "new\n");
    git(&w.clone, &["fetch", "-q", "origin"]);
    let upstream = out(&w.clone, &["rev-parse", "origin/main"]);
    let local = out(&w.clone, &["rev-parse", "main"]);

    // The default base, and the same base named.
    for (piece, base) in [("p1", None), ("p2", Some("main"))] {
        let (code, said) = add(&w, piece, base);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("have each moved on"), "{said}");
        assert!(
            said.contains("base:   main (as origin/main has it)"),
            "{said}"
        );
        assert_eq!(out(&w.piece(piece), &["rev-parse", "HEAD"]), upstream);
        assert!(!w.piece(piece).join("stale.txt").exists());
        let key = format!("branch.{piece}.charterBase");
        assert_eq!(out(&w.clone, &["config", "--get", &key]), "main");
    }
    // The clone's own branch is left as it is.
    assert_eq!(out(&w.clone, &["rev-parse", "main"]), local);
    // `--base HEAD` still cuts from the clone as it is.
    let (code, said) = add(&w, "p3", Some("HEAD"));
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.piece("p3"), &["rev-parse", "HEAD"]), local);
}

#[test]
fn a_piece_is_cut_from_a_remote_tracking_branch_named_as_its_base() {
    purlis_core::unsteered!();
    let w = world();
    // The clone's main is ahead of its remote: used as it is when named, and passed over for
    // the remote when that is named.
    stale_commit(&w);
    let upstream = out(&w.clone, &["rev-parse", "origin/main"]);
    let local = out(&w.clone, &["rev-parse", "main"]);

    let (code, said) = add(&w, "p1", Some("origin/main"));
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("base:   main (as origin/main has it)"),
        "{said}"
    );
    assert_eq!(out(&w.piece("p1"), &["rev-parse", "HEAD"]), upstream);
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p1.charterBase"]),
        "main"
    );

    let (code, said) = add(&w, "p2", Some("main"));
    assert_eq!(code, 0, "{said}");
    assert_eq!(out(&w.piece("p2"), &["rev-parse", "HEAD"]), local);

    // A remote-tracking branch the clone does not have is refused, and nothing is cut.
    let (code, said) = add(&w, "p3", Some("origin/nope"));
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("no remote-tracking branch origin/nope"),
        "{said}"
    );
    assert!(!w.piece("p3").exists());
}

#[test]
fn an_update_moves_a_piece_cut_from_a_stale_base_onto_the_remote_with_only_its_own_commits() {
    purlis_core::unsteered!();
    let w = world();
    // Cut from the clone's main while it holds a commit the forge never took.
    stale_commit(&w);
    let (code, cut) = add(&w, "p1", Some("HEAD"));
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine.txt\n");
    w.they_commit("new.txt", "new\n");

    let (code, said) = update(&w, "p1", &start(Some("origin/main")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("rebased onto main (as origin/main has it)"),
        "{said}"
    );
    assert_eq!(own_commits(&piece, "origin/main"), ["mine.txt"]);
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD~1"]),
        out(&w.clone, &["rev-parse", "origin/main"])
    );
    assert!(!piece.join("stale.txt").exists());
    assert!(piece.join("new.txt").exists());
}

#[test]
fn an_update_on_the_recorded_base_leaves_its_moved_apart_commits_behind() {
    purlis_core::unsteered!();
    let w = world();
    stale_commit(&w);
    let (code, cut) = add(&w, "p1", Some("HEAD"));
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine.txt\n");
    commit_in(&piece, "more.txt", "more.txt\n");
    // The forge moves on, so the clone's main and origin/main are apart.
    w.they_commit("new.txt", "new\n");

    // No base named: the recorded one, main, which has moved apart from origin/main.
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("have each moved on"), "{said}");
    assert_eq!(own_commits(&piece, "origin/main"), ["mine.txt", "more.txt"]);
    assert!(!piece.join("stale.txt").exists());
    // Run again, it is already there.
    let (code, said) = update(&w, "p1", &start(None), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("already on main"), "{said}");
}

#[test]
fn an_update_onto_another_base_carries_only_the_pieces_commits_and_records_it() {
    purlis_core::unsteered!();
    let w = world();
    // A branch of the clone's own with a commit, and a piece cut from it.
    git(&w.clone, &["checkout", "-q", "-b", "feature"]);
    commit_in(&w.clone, "feature.txt", "feature.txt\n");
    git(&w.clone, &["checkout", "-q", "main"]);
    let (code, cut) = add(&w, "p1", Some("feature"));
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    commit_in(&piece, "mine.txt", "mine.txt\n");

    let (code, said) = update(&w, "p1", &start(Some("main")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(own_commits(&piece, "main"), ["mine.txt"]);
    assert!(!piece.join("feature.txt").exists());
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p1.charterBase"]),
        "main"
    );
}

/// A piece cut from a branch of the clone's own, with a commit that will conflict with `main`.
fn a_piece_on_feature_that_conflicts_with_main(w: &World) -> PathBuf {
    git(&w.clone, &["checkout", "-q", "-b", "feature"]);
    commit_in(&w.clone, "feature.txt", "feature.txt\n");
    git(&w.clone, &["checkout", "-q", "main"]);
    let (code, cut) = add(w, "p1", Some("feature"));
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    write(&piece, "shared.txt", "a\nmine\nc\n");
    git(&piece, &["commit", "-q", "-am", "mine"]);
    w.they_commit("shared.txt", "a\ntheirs\nc\n");
    piece
}

/// #4436: `--continue` runs with HEAD detached, so the branch git names is empty; the base was
/// written as `[branch ""]`, which stops every chat on the clone.
#[test]
fn a_new_base_that_stopped_on_a_conflict_is_recorded_on_the_branch_when_it_goes_on() {
    purlis_core::unsteered!();
    let w = world();
    let piece = a_piece_on_feature_that_conflicts_with_main(&w);

    let (code, said) = update(&w, "p1", &start(Some("main")), &Reach::default());
    assert_eq!(code, 1, "{said}");
    write(&piece, "shared.txt", "a\nboth\nc\n");
    let (code, said) = update(&w, "p1", &UpdateStep::Continue, &Reach::default());
    assert_eq!(code, 0, "{said}");

    let config = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    assert!(!config.contains(r#"[branch ""]"#), "{config}");
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p1.charterBase"]),
        "main"
    );
}

/// The section #4436 found at the end of a shared clone's config.
fn a_nameless_base_in(w: &World) {
    let config = w.clone.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[branch \"\"]\n\tcharterBase = main\n");
    std::fs::write(&config, text).unwrap();
    assert!(
        !brokered(|| git::run(&w.clone, &["fetch", "origin"], git::READ))
            .unwrap()
            .ok(),
        "git fetches past the section, so this no longer shows what stopped the chats"
    );
}

#[test]
fn a_base_is_never_recorded_under_no_branch() {
    purlis_core::unsteered!();
    let w = world();
    let before = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    let refused = brokered(|| purlis_core::worktree::record_base(&w.clone, "", "main"));
    let why = refused.expect_err("an empty branch name was taken");
    assert!(why.contains("no base was recorded"), "{why}");
    assert!(why.contains("empty"), "{why}");
    let after = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    assert_eq!(before, after, "the config was touched");
}

/// #4775: a name git would not take as a branch is no branch to record a base under either.
#[test]
fn a_base_is_never_recorded_under_a_name_git_takes_for_no_branch() {
    purlis_core::unsteered!();
    let w = world();
    let before = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    for bad in ["two..dots", "has space", "ends.lock"] {
        let refused = brokered(|| purlis_core::worktree::record_base(&w.clone, bad, "main"));
        let why = refused.expect_err(bad);
        assert!(why.contains("no base was recorded"), "{bad}: {why}");
        assert!(why.contains(bad), "{bad}: {why}");
    }
    let after = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    assert_eq!(before, after, "the config was touched");
}

#[test]
fn a_clone_with_a_base_recorded_under_no_branch_recovers_on_the_next_cut_and_says_so() {
    purlis_core::unsteered!();
    let w = world();
    a_nameless_base_in(&w);

    let (code, said) = add(&w, "p1", None);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("recorded under no branch"), "{said}");
    let config = std::fs::read_to_string(w.clone.join(".git/config")).unwrap();
    assert!(!config.contains(r#"[branch ""]"#), "{config}");
    assert!(config.contains(r#"[branch "main"]"#), "{config}");
    assert_eq!(
        out(&w.clone, &["config", "--get", "branch.p1.charterBase"]),
        "main"
    );
}

#[test]
fn a_clone_with_a_base_recorded_under_no_branch_recovers_on_the_next_push() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    commit_in(&w.piece("p1"), "mine.txt", "mine.txt\n");
    a_nameless_base_in(&w);

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("recorded under no branch"), "{said}");
    assert!(!said.contains("no remote"), "{said}");
}

#[test]
fn a_push_on_a_config_git_will_not_read_says_so_rather_than_no_remote() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    commit_in(&w.piece("p1"), "mine.txt", "mine.txt\n");
    let config = w.clone.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[branch \"other\"]\n\tremote\n");
    std::fs::write(&config, text).unwrap();

    let (code, said) = push(&w, "p1");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("could not read widget's config"), "{said}");
    assert!(said.contains("branch.other.remote"), "{said}");
    assert!(!said.contains("no remote"), "{said}");
}

/// #7875: a pull request's branch `pr` on the forge, its own commit on top of `from` there
/// (`HEAD` or `HEAD~2` of the forge's main), and the clone's own branch of that name following
/// it.
fn their_pr_from(w: &World, from: &str) {
    git(&w.theirs, &["pull", "-q", "--ff-only", "origin", "main"]);
    git(&w.theirs, &["checkout", "-q", "-b", "pr", from]);
    write(&w.theirs, "pr.txt", "pr\n");
    git(&w.theirs, &["add", "pr.txt"]);
    git(&w.theirs, &["commit", "-q", "-m", "theirs: pr"]);
    git(&w.theirs, &["push", "-q", "origin", "HEAD:pr"]);
    git(&w.theirs, &["checkout", "-q", "main"]);
    git(&w.clone, &["fetch", "-q", "origin"]);
    git(&w.clone, &["branch", "-q", "--track", "pr", "origin/pr"]);
}

/// #7875: a piece cut from `origin/main` while the clone's own `main`, checked out in the clone,
/// is two commits behind it, so the base recorded (`main`) is not where the piece was cut.
fn a_piece_cut_ahead_of_the_clones_main(w: &World) -> PathBuf {
    w.they_commit("two.txt", "two\n");
    w.they_commit("three.txt", "three\n");
    git(&w.clone, &["fetch", "-q", "origin"]);
    let (code, cut) = add(w, "p1", Some("origin/main"));
    assert_eq!(code, 0, "{cut}");
    let piece = w.piece("p1");
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD"]),
        out(&w.clone, &["rev-parse", "origin/main"])
    );
    assert_ne!(
        out(&w.clone, &["rev-parse", "main"]),
        out(&w.clone, &["rev-parse", "origin/main"]),
        "the clone's main moved, so this no longer shows a cut ahead of the base recorded"
    );
    piece
}

#[test]
fn a_piece_with_no_commits_moved_onto_a_branch_behind_main_lands_exactly_on_it() {
    purlis_core::unsteered!();
    let w = world();
    let piece = a_piece_cut_ahead_of_the_clones_main(&w);
    their_pr_from(&w, "HEAD~2");

    let (code, said) = update(&w, "p1", &start(Some("origin/pr")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD"]),
        out(&w.clone, &["rev-parse", "origin/pr"]),
        "{said}"
    );
    assert!(!piece.join("two.txt").exists());
    assert!(!piece.join("three.txt").exists());
}

#[test]
fn a_piece_moved_onto_a_branch_behind_main_replays_only_its_own_commits() {
    purlis_core::unsteered!();
    let w = world();
    let piece = a_piece_cut_ahead_of_the_clones_main(&w);
    commit_in(&piece, "mine.txt", "mine.txt\n");
    commit_in(&piece, "more.txt", "more.txt\n");
    their_pr_from(&w, "HEAD~2");

    let (code, said) = update(&w, "p1", &start(Some("origin/pr")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(own_commits(&piece, "origin/pr"), ["mine.txt", "more.txt"]);
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD~2"]),
        out(&w.clone, &["rev-parse", "origin/pr"])
    );
    assert!(!piece.join("two.txt").exists());
}

#[test]
fn a_piece_with_no_commits_moved_onto_a_branch_ahead_of_main_lands_exactly_on_it() {
    purlis_core::unsteered!();
    let w = world();
    let piece = a_piece_cut_ahead_of_the_clones_main(&w);
    their_pr_from(&w, "HEAD");

    let (code, said) = update(&w, "p1", &start(Some("origin/pr")), &Reach::default());
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        out(&piece, &["rev-parse", "HEAD"]),
        out(&w.clone, &["rev-parse", "origin/pr"]),
        "{said}"
    );
}

/// What the app's update is reached with for a chat that runs unsandboxed.
fn for_a_chat() -> Reach<'static> {
    Reach {
        for_a_chat: true,
        ..Reach::default()
    }
}

/// #8369: a chat's plain update of a branch already on the forge never rewrites what was pushed:
/// the base is merged in instead of the branch rebased onto it, said so, and the push that
/// follows is a fast-forward of what the forge had, which no chat needs a force-push for.
#[test]
fn a_pushed_branch_a_chat_updates_plainly_is_merged_and_pushes_as_a_fast_forward() {
    purlis_core::unsteered!();
    let w = world();
    let piece = pushed_piece(&w, "p1");
    let published = forge_has(&w, "p1");
    w.they_commit("new.txt", "new\n");

    let (code, said) = update(&w, "p1", &start(None), &for_a_chat());

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("merged in rather than rebased"), "{said}");
    let ancestor = |old: &str, new: &str| {
        support::git_tried(&piece, &["merge-base", "--is-ancestor", old, new])
            .status
            .success()
    };
    assert!(
        ancestor(&published, "HEAD"),
        "the pushed commit is kept: {said}"
    );
    assert!(piece.join("new.txt").is_file(), "the base came in: {said}");
    let (code, said) = push(&w, "p1");
    assert_eq!(code, 0, "{said}");
    let now = forge_has(&w, "p1");
    assert_eq!(now, out(&piece, &["rev-parse", "HEAD"]));
    assert!(
        ancestor(&published, &now),
        "a fast-forward of what the forge had"
    );
}

/// #8369: a branch that was never pushed has nothing a rebase could rewrite for anyone else, so
/// a chat's plain update still rebases it.
#[test]
fn a_branch_never_pushed_is_still_rebased_by_a_chat_s_plain_update() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    commit_in(&w.piece("p1"), "mine.txt", "mine\n");
    w.they_commit("new.txt", "new\n");

    let (code, said) = update(&w, "p1", &start(None), &for_a_chat());

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("is rebased onto"), "{said}");
    assert!(!said.contains("merged in"), "{said}");
}

/// #8356: a chat cuts a name before anyone has pushed it; once someone else pushes that name,
/// no update for the chat puts the folder on their commits, by naming the remote copy or by
/// way of another branch cut from it. A folder at the forge's very tip of a branch the chat
/// did not write would pass for that branch's holder.
#[test]
fn a_chat_s_update_never_takes_its_branch_s_remote_copy_someone_else_pushed() {
    purlis_core::unsteered!();
    let w = world();
    let (code, cut) = add(&w, "p1", None);
    assert_eq!(code, 0, "{cut}");
    let before = out(&w.piece("p1"), &["rev-parse", "HEAD"]);
    // Someone else pushes a branch of the same name.
    git(&w.theirs, &["checkout", "-q", "-B", "p1", "origin/main"]);
    commit_in(&w.theirs, "theirs-on-branch.txt", "theirs\n");
    git(&w.theirs, &["push", "-q", "origin", "HEAD:p1"]);
    git(&w.theirs, &["checkout", "-q", "main"]);
    git(&w.clone, &["fetch", "-q", "origin"]);
    let (code, cut) = add(&w, "w", Some("origin/p1"));
    assert_eq!(code, 0, "{cut}");

    for base in ["origin/p1", "w"] {
        let (code, said) = update(&w, "p1", &start(Some(base)), &for_a_chat());
        assert_ne!(code, 0, "moved onto {base}: {said}");
        assert_eq!(
            out(&w.piece("p1"), &["rev-parse", "HEAD"]),
            before,
            "{said}"
        );
    }
    let (code, said) = update(&w, "p1", &start(Some("w")), &for_a_chat());
    assert!(said.contains("origin/p1"), "{code}: {said}");
}
