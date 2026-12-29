// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Code over the link against real repositories: a desktop's clone, and a runner's repository
//! made for it. Each bundle is moved as a file, as the link's code stream carries its bytes.

use std::path::{Path, PathBuf};

use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

/// A test's own identity, as git is given it, signing nothing.
const AS_THE_TEST: [&str; 8] = [
    "-c",
    "user.name=Test",
    "-c",
    "user.email=test@example.invalid",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "tag.gpgsign=false",
];

/// `git <args>` in `dir`, by a test's own identity.
fn as_the_test(dir: &Path, args: &[&str]) -> String {
    let mut all = AS_THE_TEST.to_vec();
    all.extend(args);
    git(dir, &all)
}

/// A commit in `dir` with `file` holding `text`, by a test's own identity, never signed.
fn commit(dir: &Path, file: &str, text: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    as_the_test(dir, &["commit", "-q", "-m", text]);
    git(dir, &["rev-parse", "HEAD"])
}

/// An annotated tag object in `dir` of the commit `at`, which no ref of `dir` names.
fn a_tag_object(dir: &Path, at: &str) -> String {
    as_the_test(dir, &["tag", "-a", "-m", "a note", "noted", at]);
    let tag = git(dir, &["rev-parse", "refs/tags/noted"]);
    git(dir, &["tag", "-d", "noted"]);
    tag
}

struct World {
    _dir: tempfile::TempDir,
    top: PathBuf,
    /// The desktop's clone.
    desktop: PathBuf,
    /// The runner's held project, where its repositories are made.
    project: PathBuf,
}

impl World {
    /// A desktop clone on `fix`, cut from `main`, one commit each.
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let desktop = top.join("desktop/workspaces/app/web");
        std::fs::create_dir_all(&desktop).unwrap();
        git(&desktop, &["init", "-q", "-b", "main", "."]);
        commit(&desktop, "README", "one\n");
        git(&desktop, &["checkout", "-q", "-b", "fix"]);
        commit(&desktop, "fix.txt", "fixed\n");
        let project = top.join("runner/projects/01J9PRJCT00000000000000000");
        std::fs::create_dir_all(&project).unwrap();
        World {
            _dir: dir,
            top,
            desktop,
            project,
        }
    }

    fn runner_repo(&self) -> PathBuf {
        repo_in(&self.project, "workspaces/app/web").unwrap()
    }

    fn scratch(&self) -> PathBuf {
        let scratch = self.top.join("scratch");
        std::fs::create_dir_all(&scratch).unwrap();
        scratch
    }

    fn bundle_path(&self, name: &str) -> PathBuf {
        self.scratch().join(name)
    }

    /// The desktop sends `fix`, with its work tree's uncommitted work, to the runner.
    fn push_fix(&self, have: &[String]) -> Vec<Ref> {
        let into = self.bundle_path("fix.bundle");
        let sent = bundle_branch(
            &self.desktop,
            Some((self.desktop.as_path(), &[][..])),
            "fix",
            have,
            &into,
            &self.scratch(),
        )
        .unwrap();
        let bundle = (sent.bundled == Bundled::Wrote).then_some(into.as_path());
        receive(&self.runner_repo(), bundle, &sent.refs, None).unwrap()
    }
}

fn named<'a>(refs: &'a [Ref], name: &str) -> Option<&'a Ref> {
    refs.iter().find(|one| one.name == name)
}

#[test]
fn a_branch_and_its_uncommitted_work_reach_the_runner_under_the_refs_named() {
    let world = World::new();
    let fix = git(&world.desktop, &["rev-parse", "fix"]);
    // Uncommitted: a changed file, a staged one and a new one git does not track yet.
    std::fs::write(world.desktop.join("fix.txt"), "fixed better\n").unwrap();
    std::fs::write(world.desktop.join("README"), "two\n").unwrap();
    git(&world.desktop, &["add", "README"]);
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    let status_before = git(&world.desktop, &["status", "--porcelain"]);

    let held = world.push_fix(&[]);

    assert_eq!(
        named(&held, "refs/heads/fix").map(|r| r.oid.as_str()),
        Some(fix.as_str())
    );
    let snapshot = named(&held, "refs/purlis/snapshots/fix").expect("the snapshot is held");
    let runner = world.runner_repo();
    let shown = |path: &str| git(&runner, &["show", &format!("{}:{path}", snapshot.oid)]);
    assert_eq!(shown("fix.txt"), "fixed better");
    assert_eq!(shown("README"), "two");
    assert_eq!(shown("new.txt"), "brand new");
    assert_eq!(
        git(&runner, &["rev-parse", &format!("{}^", snapshot.oid)]),
        fix,
        "the snapshot sits on the branch it is of"
    );
    // The desktop's branch, index and work tree are as they were, and it keeps no snapshot ref.
    assert_eq!(git(&world.desktop, &["rev-parse", "fix"]), fix);
    assert_eq!(
        git(&world.desktop, &["status", "--porcelain"]),
        status_before
    );
    assert_eq!(
        git(&world.desktop, &["for-each-ref", "refs/purlis/"]),
        "",
        "the snapshot's ref is kept only while its bundle is made"
    );
    // Nothing but what was named: no `main`, which the bundle never carried as a ref.
    assert!(named(&held, "refs/heads/main").is_none(), "{held:?}");
}

#[test]
fn a_second_push_sends_only_what_the_runner_lacks_and_none_when_it_lacks_nothing() {
    let world = World::new();
    let first = world.push_fix(&[]);
    let have: Vec<String> = first.iter().map(|one| one.oid.clone()).collect();

    let newer = commit(&world.desktop, "fix.txt", "fixed again\n");
    let held = world.push_fix(&have);
    assert_eq!(named(&held, "refs/heads/fix").unwrap().oid, newer);

    // Nothing new to send: the bundle is empty, and the ref is moved from what the runner holds.
    let have: Vec<String> = held.iter().map(|one| one.oid.clone()).collect();
    let into = world.bundle_path("none.bundle");
    let sent = bundle_branch(&world.desktop, None, "fix", &have, &into, &world.scratch()).unwrap();
    assert_eq!(sent.bundled, Bundled::Nothing);
    assert!(!into.exists());
    let other = Ref {
        name: "refs/heads/also".into(),
        oid: newer.clone(),
    };
    let held = receive(&world.runner_repo(), None, &[other], None).unwrap();
    assert_eq!(named(&held, "refs/heads/also").unwrap().oid, newer);
}

/// **A runner names what a take there answers** (1.100, #7866): its branches and snapshots; and
/// none for a folder that is no repository of its own, though one holds it.
#[test]
fn the_heads_a_runner_holds_are_what_a_take_answers_and_none_where_no_repository_is() {
    let world = World::new();
    assert_eq!(heads_held(&world.runner_repo()).unwrap(), Vec::<Ref>::new());
    std::fs::write(world.desktop.join("fix.txt"), "uncommitted\n").unwrap();
    let taken = world.push_fix(&[]);
    assert!(named(&taken, &format!("{SNAPSHOTS}fix")).is_some());

    assert_eq!(heads_held(&world.runner_repo()).unwrap(), taken);
    let inside = world.desktop.join("nested");
    std::fs::create_dir_all(&inside).unwrap();
    assert_eq!(heads_held(&inside).unwrap(), Vec::<Ref>::new());
}

/// **The same uncommitted work is the same snapshot** (#7866): sent again to a runner that holds
/// it, it sends nothing.
#[test]
fn the_same_uncommitted_work_sent_again_sends_nothing() {
    let world = World::new();
    std::fs::write(world.desktop.join("fix.txt"), "uncommitted\n").unwrap();
    let held = world.push_fix(&[]);
    let have: Vec<String> = held.iter().map(|one| one.oid.clone()).collect();
    // A second later, as a clock would have it move between two sends.
    std::thread::sleep(std::time::Duration::from_millis(1100));

    let into = world.bundle_path("again.bundle");
    let sent = bundle_branch(
        &world.desktop,
        Some((world.desktop.as_path(), &[][..])),
        "fix",
        &have,
        &into,
        &world.scratch(),
    )
    .unwrap();

    assert_eq!(sent.bundled, Bundled::Nothing);
    assert_eq!(
        sent.refs.len(),
        2,
        "the branch and its snapshot: {:?}",
        sent.refs
    );
}

/// **A bundle cut short is refused, and the runner's refs stay where they were** (#3070). This
/// is the guard only before 1.103: from 1.103 a host takes nothing from a stream shorter than the
/// length its client named, and git never sees it. Where no length reaches the host (one before
/// 1.103, or a relay before it on the way, which drops the field), git's own check of the pack
/// refuses what a send given up on leaves.
#[test]
fn a_bundle_cut_short_is_refused_and_the_runners_refs_stay_where_they_were() {
    let world = World::new();
    let first = world.push_fix(&[]);
    let held_before = held_refs(&world.runner_repo()).unwrap();
    let have: Vec<String> = first.iter().map(|one| one.oid.clone()).collect();
    let newer = commit(&world.desktop, "fix.txt", "fixed again\n");
    let into = world.bundle_path("cut.bundle");
    let sent = bundle_branch(&world.desktop, None, "fix", &have, &into, &world.scratch()).unwrap();
    assert_eq!(sent.bundled, Bundled::Wrote);
    // Its last bytes never came: the pack's tail and its checksum.
    let whole = std::fs::metadata(&into).unwrap().len();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&into)
        .unwrap()
        .set_len(whole - 10)
        .unwrap();
    let fix = Ref {
        name: "refs/heads/fix".into(),
        oid: newer,
    };

    let refused = receive(&world.runner_repo(), Some(&into), &[fix], None);

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), held_before);
}

/// **A bundle whose base the runner lacks is refused `missing_base` by its prerequisite**
/// (#9345, D8.8 of #9337): the commit the bundle was cut against is not held, which the runner
/// finds by reading the bundle's own prerequisite lines and asking git for each commit by exit
/// status, never by git's words; it names the commits, and nothing moves.
#[test]
fn a_bundle_whose_base_the_runner_lacks_is_refused_missing_base_by_its_prerequisite() {
    let world = World::new();
    let main = git(&world.desktop, &["rev-parse", "main"]);
    let into = world.bundle_path("based.bundle");
    let sent = bundle_branch(
        &world.desktop,
        None,
        "fix",
        std::slice::from_ref(&main),
        &into,
        &world.scratch(),
    )
    .unwrap();
    assert_eq!(sent.bundled, Bundled::Wrote);

    let refused = receive(&world.runner_repo(), Some(&into), &sent.refs, None);

    assert_eq!(
        refused,
        Err(Refused::MissingBase {
            reason: Base::Prerequisite,
            oids: vec![main],
        })
    );
    assert!(held_refs(&world.runner_repo()).unwrap().is_empty());
}

/// **A bundle whose base commit the runner holds without its objects is refused `missing_base`
/// by its objects** (#9345): git takes such a bundle and leaves a repository that cannot check
/// it out, so the runner asks git, by exit status, whether every object of each prerequisite's
/// tree is held before it takes anything.
#[test]
fn a_bundle_whose_bases_objects_the_runner_lacks_is_refused_missing_base_by_its_objects() {
    let world = World::new();
    let first = world.push_fix(&[]);
    let held_before = held_refs(&world.runner_repo()).unwrap();
    let base = named(&first, "refs/heads/fix").unwrap().oid.clone();
    let tree = git(
        &world.runner_repo(),
        &["rev-parse", &format!("{base}^{{tree}}")],
    );
    loosened(&world.runner_repo());
    let loose = world
        .runner_repo()
        .join(".git/objects")
        .join(&tree[..2])
        .join(&tree[2..]);
    std::fs::remove_file(&loose).expect("the base's tree was a loose object");
    commit(&world.desktop, "fix.txt", "fixed again\n");
    let into = world.bundle_path("objects.bundle");
    let sent = bundle_branch(
        &world.desktop,
        None,
        "fix",
        std::slice::from_ref(&base),
        &into,
        &world.scratch(),
    )
    .unwrap();

    let refused = receive(&world.runner_repo(), Some(&into), &sent.refs, None);

    assert_eq!(
        refused,
        Err(Refused::MissingBase {
            reason: Base::Objects,
            oids: vec![base],
        })
    );
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), held_before);
}

/// Every object `repo` holds in a pack, held loose instead, so a test can remove one.
fn loosened(repo: &Path) {
    let packs = repo.join(".git/objects/pack");
    for entry in std::fs::read_dir(&packs).unwrap() {
        let pack = entry.unwrap().path();
        if pack.extension().is_none_or(|ext| ext != "pack") {
            continue;
        }
        let moved = repo.with_file_name("moved.pack");
        std::fs::rename(&pack, &moved).unwrap();
        std::fs::remove_file(pack.with_extension("idx")).unwrap();
        let mut unpacking = std::process::Command::new("git");
        unpacking
            .args(["unpack-objects", "-q"])
            .current_dir(repo)
            .stdin(std::fs::File::open(&moved).unwrap());
        let unpacked = crate::forklock::status(&mut unpacking).unwrap();
        assert!(unpacked.success());
        std::fs::remove_file(&moved).unwrap();
    }
}

/// **Only the prerequisites that are short are named** (#9345, review of #9526): of two base
/// commits the runner holds, the one whose tree is gone is named, and the whole one is not.
#[test]
fn only_the_base_commits_whose_objects_are_short_are_named() {
    let world = World::new();
    let first = world.push_fix(&[]);
    let whole = named(&first, "refs/heads/fix").unwrap().oid.clone();
    let main = git(&world.desktop, &["rev-parse", "main"]);
    let runner = world.runner_repo();
    receive(
        &runner,
        None,
        &[Ref {
            name: "refs/heads/main".into(),
            oid: main.clone(),
        }],
        None,
    )
    .unwrap();
    loosened(&runner);
    // `fix` was cut from `main` with a file of its own, so its tree differs from main's.
    let tree = git(&runner, &["rev-parse", &format!("{main}^{{tree}}")]);
    std::fs::remove_file(
        runner
            .join(".git/objects")
            .join(&tree[..2])
            .join(&tree[2..]),
    )
    .expect("main's tree was a loose object");

    assert_eq!(objects_short(&runner, &[whole, main.clone()]), vec![main]);
}

/// **A base whose every commit is whole on its own is not refused** (#9345, review of #9532):
/// where the walk over all of them failed and each commit's own passes, no commit is short, so
/// nothing is refused as one that holds "0 commits"; a short one is refused naming it.
#[test]
fn a_base_with_no_commit_short_is_not_refused_and_a_short_one_is_named() {
    assert_eq!(objects_refused(Vec::new()), Ok(()));
    assert_eq!(
        objects_refused(vec!["1".repeat(40)]),
        Err(Refused::MissingBase {
            reason: Base::Objects,
            oids: vec!["1".repeat(40)],
        })
    );
}

/// **A missing base's sentence names a few commits, never all** (#9345, review of #9526): a
/// person reads it in the step's line; the data carries every one.
#[test]
fn a_missing_bases_sentence_names_how_many_and_the_first_few() {
    let oids: Vec<String> = (0..5).map(|digit| digit.to_string().repeat(40)).collect();

    let said = missing_base_said(Base::Prerequisite, &oids);

    assert!(said.contains(&oids[0]), "{said}");
    assert!(said.contains(&oids[1]), "{said}");
    assert!(!said.contains(&oids[2]), "{said}");
    assert!(said.contains("5 commits"), "{said}");
    assert!(said.contains("3 more"), "{said}");
    let one = missing_base_said(Base::Objects, &oids[..1]);
    assert!(!one.contains("commits"), "{one}");
    assert!(one.contains(&oids[0]), "{one}");
}

/// **A bundle that takes nothing is not refused for its base** (#9345, review of #9526): every
/// head it carries is checked out on the runner, so nothing is fetched and its base is never
/// stood on.
#[test]
fn a_bundle_that_takes_nothing_is_not_refused_for_a_base_the_runner_lacks() {
    let world = World::new();
    let runner = world.runner_repo();
    made(&runner).unwrap();
    let fix = git(&world.desktop, &["rev-parse", "fix"]);
    let tree = world.project.join("workspaces/app/.worktrees/web/fix");
    // The runner's chat has `fix` checked out, at a commit of its own, and holds no `main`.
    git(&runner, &["checkout", "-q", "--orphan", "own"]);
    commit(&runner, "own.txt", "the runner's own\n");
    git(&runner, &["branch", "fix"]);
    git(&runner, &["checkout", "-q", "--detach"]);
    git(
        &runner,
        &["worktree", "add", "-q", tree.to_str().unwrap(), "fix"],
    );
    let main = git(&world.desktop, &["rev-parse", "main"]);
    let into = world.bundle_path("based.bundle");
    let sent = bundle_branch(
        &world.desktop,
        None,
        "fix",
        std::slice::from_ref(&main),
        &into,
        &world.scratch(),
    )
    .unwrap();
    assert_eq!(sent.bundled, Bundled::Wrote);
    assert!(sent.refs.iter().any(|one| one.oid == fix));

    let taken = receive(&runner, Some(&into), &sent.refs, None);

    assert!(taken.is_ok(), "{taken:?}");
}

/// **The runner's binary says a missing base by its code, with its reason and commits as data**
/// (#9345): what crosses the link to the window, which reads it by code.
#[cfg(unix)]
#[test]
fn a_missing_base_is_refused_to_the_window_by_its_code_with_its_commits() {
    use purlis_host::protocol::session;
    let refusal = code_refused(Refused::MissingBase {
        reason: Base::Objects,
        oids: vec!["2".repeat(40)],
    });
    assert_eq!(refusal.code, session::MISSING_BASE);
    let data = refusal.data();
    assert_eq!(data.reason, Some(session::RefusalReason::Objects));
    assert_eq!(data.oids, vec!["2".repeat(40)]);
}

#[test]
fn a_bundle_that_carries_a_ref_it_did_not_name_is_refused_and_nothing_moves() {
    let world = World::new();
    let into = world.bundle_path("both.bundle");
    assert_eq!(
        bundle(
            &world.desktop,
            &["refs/heads/fix", "refs/heads/main"],
            &[],
            &into
        )
        .unwrap(),
        Bundled::Wrote
    );
    let fix = Ref {
        name: "refs/heads/fix".into(),
        oid: git(&world.desktop, &["rev-parse", "fix"]),
    };
    let refused = receive(&world.runner_repo(), Some(&into), &[fix], None).unwrap_err();
    assert!(
        matches!(&refused, Refused::NotAllowed(why) if why.contains("refs/heads/main")),
        "{refused:?}"
    );
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), Vec::new());
}

/// A file's, a folder's and a tag's object, made in `dir` alone, the tag of the commit `at`.
fn what_is_no_commit(dir: &Path, at: &str) -> [String; 3] {
    let file = dir.join("no-commit");
    std::fs::write(&file, "a file, and no commit\n").unwrap();
    let blob = git(dir, &["hash-object", "-w", file.to_str().unwrap()]);
    std::fs::remove_file(&file).unwrap();
    let tree = git(dir, &["hash-object", "-w", "-t", "tree", "/dev/null"]);
    [blob, tree, a_tag_object(dir, at)]
}

/// #10490: a runner's bundle that itself carries a branch at a file, a folder or a tag is refused,
/// and none of the branches beside it is kept. git refuses such a ref under `refs/heads/` alone.
#[test]
fn a_runners_bundle_that_carries_a_branch_at_no_commit_is_refused_and_nothing_is_kept() {
    let world = World::new();
    world.push_fix(&[]);
    let runner = world.runner_repo();
    let fix = git(&runner, &["rev-parse", "refs/heads/fix"]);
    let into = world.bundle_path("odd.bundle");
    for other in what_is_no_commit(&runner, &fix) {
        let heads = [
            (fix.as_str(), "refs/heads/fix"),
            (other.as_str(), "refs/heads/odd"),
        ];
        let listed = format!("{fix}\n{other}\n");
        a_bundle_by_hand(&runner, &into, &[], &heads, &["--revs"], &listed);
        let heads = heads.map(|(oid, name)| Ref {
            name: name.into(),
            oid: oid.into(),
        });

        let refused = take_back(&world.desktop, "builds", Some(&into), &heads);

        assert!(
            matches!(&refused, Err(Refused::NotAllowed(why)) if why.contains("refs/heads/odd")),
            "{other}: {refused:?}"
        );
        assert_eq!(git(&world.desktop, &["for-each-ref", "refs/remotes"]), "");
    }
}

/// #10490: a bundle sent to a runner that carries a snapshot at a file, a folder or a tag is
/// refused, and the branch beside it does not move either.
#[test]
fn a_bundle_that_carries_a_snapshot_at_no_commit_is_refused_by_the_runner_and_nothing_moves() {
    let world = World::new();
    let desktop = &world.desktop;
    let fix = git(desktop, &["rev-parse", "fix"]);
    let into = world.bundle_path("odd.bundle");
    let runner = world.runner_repo();
    for other in what_is_no_commit(desktop, &fix) {
        let heads = [
            (fix.as_str(), "refs/heads/fix"),
            (other.as_str(), "refs/purlis/snapshots/fix"),
        ];
        let listed = format!("{fix}\n{other}\n");
        a_bundle_by_hand(desktop, &into, &[], &heads, &["--revs"], &listed);
        let refs = heads.map(|(oid, name)| Ref {
            name: name.into(),
            oid: oid.into(),
        });

        let refused = receive(&runner, Some(&into), &refs, None);

        assert!(
            matches!(&refused, Err(Refused::NotAllowed(why)) if why.contains("snapshots/fix")),
            "{other}: {refused:?}"
        );
        assert_eq!(held_refs(&runner).unwrap(), Vec::new());
    }
}

#[test]
fn a_bundle_naming_a_ref_at_another_commit_than_the_bundle_carries_is_refused() {
    let world = World::new();
    let into = world.bundle_path("fix.bundle");
    bundle(&world.desktop, &["refs/heads/fix"], &[], &into).unwrap();
    let wrong = Ref {
        name: "refs/heads/fix".into(),
        oid: git(&world.desktop, &["rev-parse", "main"]),
    };
    assert!(matches!(
        receive(&world.runner_repo(), Some(&into), &[wrong], None),
        Err(Refused::NotAllowed(_))
    ));
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), Vec::new());
}

#[test]
fn only_branches_and_their_snapshots_are_carried_under_names_git_takes() {
    for fine in [
        "refs/heads/fix",
        "refs/heads/team/fix-2",
        "refs/purlis/snapshots/fix",
    ] {
        assert_eq!(carried(fine), Ok(()), "{fine}");
    }
    for refused in [
        "HEAD",
        "refs/heads/",
        "refs/tags/v1",
        "refs/remotes/origin/main",
        "refs/purlis/other/fix",
        "refs/heads/../config",
        "refs/heads/a..b",
        "refs/heads/fix.lock",
        "refs/heads/.hidden",
        "refs/heads/a b",
        "refs/heads/a~1",
        "refs/heads/a:b",
        "refs/heads/a//b",
        "refs/heads/a/",
        "refs/heads/@{-1}",
        "refs/heads/purlis/held",
        "refs/heads/a\u{7f}",
    ] {
        assert!(
            matches!(carried(refused), Err(Refused::NotAllowed(_))),
            "{refused}"
        );
    }
}

#[test]
fn a_ref_whose_commit_is_not_a_full_name_is_refused() {
    let world = World::new();
    let short = Ref {
        name: "refs/heads/fix".into(),
        oid: "HEAD".into(),
    };
    assert!(matches!(
        receive(&world.runner_repo(), None, &[short], None),
        Err(Refused::NotAllowed(_))
    ));
}

#[test]
fn a_branch_checked_out_on_the_runner_is_never_moved_under_it() {
    let world = World::new();
    world.push_fix(&[]);
    let runner = world.runner_repo();
    let tree = world.project.join("workspaces/app/.worktrees/web/fix");
    git(
        &runner,
        &["worktree", "add", "-q", tree.to_str().unwrap(), "fix"],
    );
    let at_first = git(&runner, &["rev-parse", "fix"]);
    // Sent again, with a newer commit, by bundle and by a commit the runner holds.
    let have: Vec<String> = held_refs(&runner)
        .unwrap()
        .into_iter()
        .map(|one| one.oid)
        .collect();
    commit(&world.desktop, "fix.txt", "newer here\n");
    world.push_fix(&have);
    let main = Ref {
        name: "refs/heads/fix".into(),
        oid: git(&world.desktop, &["rev-parse", "main"]),
    };
    receive(&runner, None, &[main], None).unwrap();
    assert_eq!(
        git(&runner, &["rev-parse", "fix"]),
        at_first,
        "the runner chat's branch is its own"
    );
}

#[test]
fn no_hook_of_the_runners_repository_runs_as_it_takes_a_bundle() {
    let world = World::new();
    world.push_fix(&[]);
    let runner = world.runner_repo();
    let mark = world.top.join("hook-ran");
    let hooks = world.top.join("planted-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    for hook in [
        "reference-transaction",
        "post-checkout",
        "post-merge",
        "pre-auto-gc",
    ] {
        let script = hooks.join(hook);
        std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    git(
        &runner,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    let held = held_refs(&runner).unwrap();
    let have: Vec<String> = held.iter().map(|one| one.oid.clone()).collect();
    commit(&world.desktop, "fix.txt", "more\n");
    world.push_fix(&have);
    assert!(!mark.exists(), "a hook of the runner's repository ran");
}

#[test]
fn the_desktop_takes_a_runners_branches_back_under_its_pool_and_touches_nothing_of_its_own() {
    let world = World::new();
    world.push_fix(&[]);
    let runner = world.runner_repo();
    // The runner's chat commits on `fix`, in a work tree of its own there.
    let tree = world.project.join("workspaces/app/.worktrees/web/fix");
    git(
        &runner,
        &["worktree", "add", "-q", tree.to_str().unwrap(), "fix"],
    );
    let on_the_runner = commit(&tree, "fix.txt", "fixed on the runner\n");

    // The desktop: a hook planted where its fetch would run one, and work of its own.
    let mark = world.top.join("hook-ran");
    let hooks = world.top.join("desktop-hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let script = hooks.join("reference-transaction");
    std::fs::write(&script, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    git(
        &world.desktop,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    std::fs::write(world.desktop.join("fix.txt"), "the person's own work\n").unwrap();
    let fix_here = git(&world.desktop, &["rev-parse", "fix"]);
    let status_here = git(&world.desktop, &["status", "--porcelain"]);

    let have = vec![fix_here.clone()];
    let into = world.bundle_path("back.bundle");
    let (heads, bundled) = give(&runner, &have, &into).unwrap();
    assert_eq!(bundled, Bundled::Wrote);
    let kept = take_back(&world.desktop, "builds", Some(&into), &heads).unwrap();

    assert_eq!(
        named(&kept, "refs/remotes/builds/fix").map(|r| r.oid.as_str()),
        Some(on_the_runner.as_str())
    );
    assert_eq!(git(&world.desktop, &["rev-parse", "fix"]), fix_here);
    assert_eq!(git(&world.desktop, &["status", "--porcelain"]), status_here);
    assert_eq!(
        std::fs::read_to_string(world.desktop.join("fix.txt")).unwrap(),
        "the person's own work\n"
    );
    assert!(!mark.exists(), "a hook of the desktop's repository ran");

    // A branch the runner no longer has goes from the pool's refs, and only from there.
    let kept = take_back(&world.desktop, "builds", None, &[]).unwrap();
    assert_eq!(kept, Vec::new());
    assert_eq!(git(&world.desktop, &["rev-parse", "fix"]), fix_here);
}

#[test]
fn a_bundle_from_the_runner_that_carries_a_ref_it_did_not_name_is_refused() {
    let world = World::new();
    let into = world.bundle_path("sneaky.bundle");
    bundle(
        &world.desktop,
        &["refs/heads/fix", "refs/heads/main"],
        &[],
        &into,
    )
    .unwrap();
    let fix = Ref {
        name: "refs/heads/fix".into(),
        oid: git(&world.desktop, &["rev-parse", "fix"]),
    };
    assert!(matches!(
        take_back(&world.desktop, "builds", Some(&into), &[fix]),
        Err(Refused::NotAllowed(_))
    ));
    assert_eq!(git(&world.desktop, &["for-each-ref", "refs/remotes/"]), "");
}

#[test]
fn a_runner_naming_anything_but_a_branch_is_refused_by_the_desktop() {
    let world = World::new();
    let main = git(&world.desktop, &["rev-parse", "main"]);
    for name in [
        "refs/purlis/snapshots/fix",
        "refs/tags/v1",
        "HEAD",
        "refs/heads/../x",
    ] {
        let one = Ref {
            name: name.into(),
            oid: main.clone(),
        };
        assert!(
            matches!(
                take_back(&world.desktop, "builds", None, &[one]),
                Err(Refused::NotAllowed(_))
            ),
            "{name}"
        );
    }
    for pool in ["", "../x", "a b", "a..b", ".hidden"] {
        assert!(
            matches!(
                take_back(&world.desktop, pool, None, &[]),
                Err(Refused::NotAllowed(_))
            ),
            "{pool:?}"
        );
    }
    assert_eq!(git(&world.desktop, &["for-each-ref", "refs/remotes/"]), "");
}

#[test]
fn a_repositorys_folder_is_the_projects_own_or_a_workspaces_repo_reached_through_no_link() {
    let world = World::new();
    assert_eq!(repo_in(&world.project, "").unwrap(), world.project);
    assert_eq!(
        repo_in(&world.project, "workspaces/app/web").unwrap(),
        world.project.join("workspaces/app/web")
    );
    for refused in [
        "..",
        "../other",
        "/etc",
        "workspaces",
        "workspaces/app",
        "workspaces/app/web/.git",
        "workspaces/../web",
        "workspaces/app/..",
        "personas/steward/web",
        "workspaces/.hidden/web",
    ] {
        assert!(
            matches!(
                repo_in(&world.project, refused),
                Err(Refused::NotAllowed(_))
            ),
            "{refused}"
        );
    }
    // A link a chat put in the project's folders sends nothing elsewhere.
    let elsewhere = world.top.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(world.project.join("workspaces")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, world.project.join("workspaces/linked")).unwrap();
    assert!(matches!(
        repo_in(&world.project, "workspaces/linked/web"),
        Err(Refused::NotAllowed(_))
    ));
}

#[test]
fn a_workspaces_repo_is_answered_where_this_machine_holds_it_in_either_layout() {
    let world = World::new();
    let workspace = world.project.join("workspaces/app");
    let in_repos = workspace.join("repos/web");
    std::fs::create_dir_all(&in_repos).unwrap();
    git(&in_repos, &["init", "-q", "-b", "main", "."]);
    let at_the_root = workspace.join("api");
    std::fs::create_dir_all(&at_the_root).unwrap();
    git(&at_the_root, &["init", "-q", "-b", "main", "."]);

    // The transfer names the repo; this machine says which of its places holds it.
    assert_eq!(
        repo_in(&world.project, "workspaces/app/web").unwrap(),
        in_repos
    );
    assert_eq!(
        repo_in(&world.project, "workspaces/app/api").unwrap(),
        at_the_root
    );
    // A repo not here yet is answered where an old one would be, as it always was.
    assert_eq!(
        repo_in(&world.project, "workspaces/app/new").unwrap(),
        workspace.join("new")
    );
}

/// **A repository new to this machine goes in `repos/`** (#5534, ADR 0114): a transfer that makes
/// one is answered where every new clone lands, whatever the old place holds, and refused where
/// no new repo can go.
#[test]
fn a_repository_new_to_this_machine_is_answered_in_repos_whatever_is_at_the_old_place() {
    let world = World::new();
    let workspace = world.project.join("workspaces/app");
    std::fs::create_dir_all(&workspace).unwrap();

    assert_eq!(
        new_repo_in(&world.project, "workspaces/app/api").unwrap(),
        workspace.join("repos/api")
    );
    // A folder of the person's that only shares the name is no clone, and is left alone.
    std::fs::create_dir_all(workspace.join("notes")).unwrap();
    assert_eq!(
        new_repo_in(&world.project, "workspaces/app/notes").unwrap(),
        workspace.join("repos/notes")
    );
    for refused in [
        "",
        "workspaces/app",
        "workspaces/app/repos",
        "workspaces/app/memory",
        "workspaces/app/web/.git",
        "workspaces/../web",
    ] {
        assert!(
            matches!(
                new_repo_in(&world.project, refused),
                Err(Refused::NotAllowed(_))
            ),
            "{refused}"
        );
    }
    // An old clone named `repos` stands where new ones go, and says how to move it.
    let old = workspace.join("repos");
    std::fs::create_dir_all(&old).unwrap();
    git(&old, &["init", "-q", "-b", "main", "."]);
    let said = new_repo_in(&world.project, "workspaces/app/api").unwrap_err();
    assert!(said.to_string().contains("rename"), "{said}");
}

/// **Where each clone a runner holds came from** (1.54, #3985): its own `origin`, as its git
/// keeps it, only where that is a forge's HTTPS or SSH address with no sign-in in it. Never a
/// local path, another transport or a token, nothing an included file names, and nothing for a
/// name that is not a clone of the workspace.
#[test]
fn a_runner_names_each_clones_origin_only_where_it_is_a_forges_address_with_no_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap().join("project");
    let workspace = project.join("workspaces/app");
    let origins = [
        ("api", Some("https://github.com/owner/api.git")),
        ("web", Some("git@github.com:owner/web.git")),
        ("local", Some("/srv/git/local.git")),
        ("file", Some("file:///srv/git/file.git")),
        ("ext", Some("ext::sh -c touch% /tmp/ran")),
        (
            "token",
            Some(concat!(
                "https://",
                "a-token",
                "@",
                "github.com/owner/token.git"
            )),
        ),
        ("plain", Some("http://example.com/owner/plain.git")),
        ("none", None),
        ("included", None),
    ];
    for (repo, origin) in origins {
        let clone = workspace.join(repo);
        std::fs::create_dir_all(&clone).unwrap();
        git(&clone, &["init", "-q", "-b", "main"]);
        commit(&clone, "README", repo);
        if let Some(url) = origin {
            git(&clone, &["config", "remote.origin.url", url]);
        }
    }
    let included = workspace.join("included");
    std::fs::write(
        dir.path().join("origin.inc"),
        "[remote \"origin\"]\n\turl = https://github.com/owner/included.git\n",
    )
    .unwrap();
    git(
        &included,
        &[
            "config",
            "include.path",
            &dir.path().join("origin.inc").display().to_string(),
        ],
    );

    // A `.git` file naming another repository's folder is not read: that repository's
    // configuration is not this clone's.
    let pointed = workspace.join("pointed");
    std::fs::create_dir_all(&pointed).unwrap();
    git(&pointed, &["init", "-q", "-b", "main"]);
    commit(&pointed, "README", "pointed");
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q", "-b", "main"]);
    commit(&other, "README", "other");
    git(
        &other,
        &[
            "config",
            "remote.origin.url",
            "https://github.com/private/other.git",
        ],
    );
    std::fs::remove_dir_all(pointed.join(".git")).unwrap();
    std::fs::rename(other.join(".git"), dir.path().join("other.git")).unwrap();
    std::fs::write(
        pointed.join(".git"),
        format!("gitdir: {}\n", dir.path().join("other.git").display()),
    )
    .unwrap();

    // Nor a `.git` folder of its own that shares another's through `commondir`: only the
    // clone's own config file is read.
    let shared = workspace.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    git(&shared, &["init", "-q", "-b", "main"]);
    commit(&shared, "README", "shared");
    std::fs::write(
        shared.join(".git/commondir"),
        format!("{}\n", dir.path().join("other.git").display()),
    )
    .unwrap();

    let mut asked: Vec<String> = origins.iter().map(|(repo, _)| (*repo).to_owned()).collect();
    asked.push("pointed".to_owned());
    asked.push("shared".to_owned());
    asked.push("../outside".to_owned());
    asked.push("memory".to_owned());
    assert_eq!(
        origins_in(&project, "app", &asked),
        std::collections::BTreeMap::from([
            (
                "api".to_owned(),
                "https://github.com/owner/api.git".to_owned()
            ),
            ("web".to_owned(), "git@github.com:owner/web.git".to_owned()),
        ])
    );
    assert!(origins_in(&project, "..", &asked).is_empty());
}

/// **The runner's `origin` is offered for a clone made fresh from its work** (1.54, #3985), held
/// to the rules a URL pasted here is held to, and to characters a shell takes as they are, as
/// the tab offers it in a command. Anything else, or a pool's branches kept under `origin`, is
/// refused in a sentence.
#[test]
fn the_runners_origin_is_offered_only_where_a_pasted_url_would_be_taken() {
    for refused in [
        "ext::sh -c touch% /tmp/ran",
        "file:///srv/git/api.git",
        "/srv/git/api.git",
        "./api",
        "http://example.com/owner/api.git",
        concat!("https://", "a-token", "@", "github.com/owner/api.git"),
        concat!("https://", "user:pass", "@", "github.com/owner/api.git"),
        "-oProxyCommand=sh:owner/api",
        "ssh://-oProxyCommand=sh/owner/api",
        concat!("ssh://", "-oProxyCommand=sh", "@", "github.com/owner/api"),
        "https://github.com/owner/api.git\n[core]\n\tfsmonitor = sh",
        "HTTPS://github.com/owner/api.git",
        "SSH://github.com/owner/api.git",
        "https://g\u{456}thub.com/owner/api.git",
        "https://github.com/owner/\u{202e}tig.ipa",
        "https://github.com/owner/$(id).git",
        "https://github.com/owner/api.git;id",
        "https://github.com/owner/`id`.git",
        "https://github.com/owner/api.git|id",
        "https://github.com/owner/api'.git",
        "~root:owner/api.git",
        "~:owner/api.git",
        "https://github.com%2eevil.example/owner/api.git",
        "",
    ] {
        let offered = offered_origin("builds", refused);
        assert!(
            matches!(offered, Err(Refused::NotAllowed(_))),
            "{refused:?}: {offered:?}"
        );
    }
    let long = format!("https://github.com/owner/{}.git", "a".repeat(4096));
    assert!(offered_origin("builds", &long).is_err());
    assert!(
        offered_origin("Origin", "https://github.com/owner/api.git").is_err(),
        "a pool named origin keeps its branches under refs/remotes/origin/"
    );
    for taken in [
        "git@github.com:owner/api.git",
        "https://github.com/owner/api.git",
        "ssh://git@gitlab.example.com:2222/group/sub/api.git",
    ] {
        assert_eq!(offered_origin("builds", taken).as_deref().ok(), Some(taken));
    }
}

/// **The clones a runner holds in a workspace** (1.51, #3811): each repository's folder in it,
/// by its name, and nothing reached through a link, nothing that is not a repository, no name a
/// repository's folder may not have and none the workspace keeps for its own.
#[test]
fn a_runner_names_the_clones_it_holds_in_a_workspace_and_none_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().canonicalize().unwrap().join("project");
    let workspace = project.join("workspaces/app");
    assert_eq!(clones_in(&project, "app").unwrap(), Vec::<String>::new());
    for repo in [
        "web", "api", "notes", ".hidden", "memory", "Todos", "unborn", "detached",
    ] {
        std::fs::create_dir_all(workspace.join(repo)).unwrap();
    }
    // A repository at a name the workspace keeps for its own is never a clone, nor one whose
    // work a move cannot give: on no branch, or with no commit yet.
    for repo in [
        "web", "api", ".hidden", "memory", "Todos", "unborn", "detached",
    ] {
        git(&workspace.join(repo), &["init", "-q", "-b", "main"]);
    }
    for repo in ["web", "api", ".hidden", "memory", "Todos", "detached"] {
        commit(&workspace.join(repo), "README", repo);
    }
    git(&workspace.join("detached"), &["checkout", "-q", "--detach"]);
    std::fs::write(workspace.join("README"), "a file\n").unwrap();
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join(".git")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, workspace.join("linked")).unwrap();

    assert_eq!(clones_in(&project, "app").unwrap(), ["api", "web"]);
    for refused in ["..", "", "app/web", ".hidden"] {
        assert!(
            matches!(clones_in(&project, refused), Err(Refused::NotAllowed(_))),
            "{refused:?}"
        );
    }

    // A workspace reached through a link is not listed.
    std::fs::create_dir_all(elsewhere.join("web")).unwrap();
    git(&elsewhere.join("web"), &["init", "-q", "-b", "main"]);
    std::os::unix::fs::symlink(&elsewhere, project.join("workspaces/other")).unwrap();
    assert!(matches!(
        clones_in(&project, "other"),
        Err(Refused::NotAllowed(_))
    ));
}

#[test]
fn no_filter_the_work_tree_names_runs_on_its_snapshot() {
    let world = World::new();
    let mark = world.top.join("filter-ran");
    std::fs::write(world.desktop.join(".gitattributes"), "*.txt filter=mark\n").unwrap();
    git(
        &world.desktop,
        &[
            "config",
            "filter.mark.clean",
            &format!("sh -c 'touch {}; cat'", mark.display()),
        ],
    );
    std::fs::write(world.desktop.join("fix.txt"), "dirty\n").unwrap();
    let snapshot = snapshot(&world.desktop, &world.scratch(), &[])
        .unwrap()
        .expect("dirty");
    assert!(!mark.exists(), "a clean filter ran on the snapshot");
    assert_eq!(
        git(&world.desktop, &["show", &format!("{snapshot}:fix.txt")]),
        "dirty"
    );
}

#[test]
fn a_clean_work_tree_has_no_snapshot() {
    let world = World::new();
    assert_eq!(
        snapshot(&world.desktop, &world.scratch(), &[]).unwrap(),
        None
    );
}

#[test]
fn a_fresh_repository_is_checked_out_at_the_branch_with_its_uncommitted_work_and_never_again() {
    let world = World::new();
    std::fs::write(world.desktop.join("fix.txt"), "fixed better\n").unwrap();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    std::fs::remove_file(world.desktop.join("README")).unwrap();
    let fix = git(&world.desktop, &["rev-parse", "fix"]);
    let into = world.bundle_path("fix.bundle");
    let sent = bundle_branch(
        &world.desktop,
        Some((world.desktop.as_path(), &[][..])),
        "fix",
        &[],
        &into,
        &world.scratch(),
    )
    .unwrap();
    let runner = world.runner_repo();
    receive(&runner, Some(&into), &sent.refs, Some("refs/heads/fix")).unwrap();

    assert_eq!(git(&runner, &["rev-parse", "HEAD"]), fix);
    assert_eq!(
        git(&runner, &["symbolic-ref", "-q", "HEAD"]),
        "refs/heads/fix"
    );
    let read = |file: &str| std::fs::read_to_string(runner.join(file)).ok();
    assert_eq!(read("fix.txt").as_deref(), Some("fixed better\n"));
    assert_eq!(read("new.txt").as_deref(), Some("brand new\n"));
    assert_eq!(read("README"), None);
    // Read untrimmed: a line's first column says whether the change is staged.
    let status = crate::testgit::run(&runner, &["status", "--porcelain"]).out;
    assert!(status.contains(" M fix.txt"), "{status}");
    assert!(status.contains("?? new.txt"), "{status}");
    assert!(status.contains(" D README"), "{status}");

    // A runner chat's own work there is never checked out over.
    std::fs::write(runner.join("fix.txt"), "the runner chat's work\n").unwrap();
    let newer = commit(&world.desktop, "other.txt", "later\n");
    let have: Vec<String> = sent.refs.iter().map(|one| one.oid.clone()).collect();
    let into = world.bundle_path("later.bundle");
    let later = bundle_branch(&world.desktop, None, "fix", &have, &into, &world.scratch()).unwrap();
    let bundle = (later.bundled == Bundled::Wrote).then_some(into.as_path());
    let held = receive(&runner, bundle, &later.refs, Some("refs/heads/fix")).unwrap();
    assert_eq!(
        named(&held, "refs/heads/fix").unwrap().oid,
        fix,
        "the branch the runner has checked out is its own, and {newer} was not taken under it"
    );
    assert_eq!(read("fix.txt").as_deref(), Some("the runner chat's work\n"));
    assert_eq!(git(&runner, &["rev-parse", "HEAD"]), fix);
}

/// #10542: a chat's look on a runner does not name what its desktop sent beside it, and does name
/// what appears in it afterwards.
#[cfg(unix)]
#[test]
fn a_look_on_the_runner_does_not_name_what_the_desktop_sent() {
    use crate::sandbox::arrived;
    use purlis_host::Code as _;
    const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";
    let world = World::new();
    std::fs::create_dir_all(world.desktop.join(".vscode")).unwrap();
    commit(&world.desktop, ".vscode/tasks.json", "{}\n");
    let watched = arrived::Watched {
        folders: vec![world.project.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&world.project, CHAT, None, &watched).unwrap();
    let into = world.bundle_path("fix.bundle");
    let sent = bundle_branch(&world.desktop, None, "fix", &[], &into, &world.scratch()).unwrap();

    Moves::in_home(world.top.join("home"))
        .take(
            &world.project,
            "workspaces/app/web",
            Some(&into),
            &wire_refs(sent.refs),
            Some("refs/heads/fix"),
        )
        .expect("taken");

    let repo = world.runner_repo();
    assert!(repo.join(".vscode/tasks.json").is_file(), "checked out");
    let look = || {
        arrived::look(&world.project, CHAT, None)
            .unwrap()
            .expect("a record")
            .new
    };
    assert_eq!(look(), Vec::<String>::new());
    std::fs::write(repo.join(".envrc"), "x\n").unwrap();
    assert_eq!(look(), [repo.join(".envrc").display().to_string()]);
}

/// **The desktop sends `fix` whole, with its uncommitted work, naming it to check out**, as a
/// chat's start does into a runner that holds nothing.
fn send_fix_checked_out(world: &World) -> Result<Vec<Ref>, Refused> {
    let into = world.bundle_path("fix.bundle");
    let sent = bundle_branch(
        &world.desktop,
        Some((world.desktop.as_path(), &[][..])),
        "fix",
        &[],
        &into,
        &world.scratch(),
    )?;
    let bundle = (sent.bundled == Bundled::Wrote).then_some(into.as_path());
    receive(
        &world.runner_repo(),
        bundle,
        &sent.refs,
        Some("refs/heads/fix"),
    )
}

/// Whether HEAD names a commit in `repo`: a check-out finished there.
fn born(repo: &Path) -> bool {
    crate::testgit::run(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok()
}

#[test]
fn a_take_that_died_before_its_restore_is_checked_out_whole_by_the_next_receive() {
    let world = World::new();
    std::fs::write(world.desktop.join("fix.txt"), "fixed better\n").unwrap();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    let runner = world.runner_repo();
    a_take_dies_before_its_restore_in_a_test(&runner);

    send_fix_checked_out(&world).expect_err("the first take dies");
    assert!(!born(&runner), "a take that died leaves HEAD unborn");
    assert!(
        !runner.join("new.txt").exists(),
        "it died before its restore"
    );

    send_fix_checked_out(&world).expect("the next take");
    assert_eq!(git(&runner, &["symbolic-ref", "HEAD"]), "refs/heads/fix");
    let read = |file: &str| std::fs::read_to_string(runner.join(file)).ok();
    assert_eq!(read("fix.txt").as_deref(), Some("fixed better\n"));
    assert_eq!(read("new.txt").as_deref(), Some("brand new\n"));
}

#[test]
fn a_redo_removes_the_new_files_of_a_take_that_died_and_no_other_untracked_file() {
    let world = World::new();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    let runner = world.runner_repo();
    a_take_dies_in_a_test(&runner, DiesAt::AfterRestore);
    send_fix_checked_out(&world).expect_err("the first take dies after its restore");
    assert!(!born(&runner));
    assert!(
        runner.join("new.txt").is_file(),
        "it died with its new file written"
    );
    // A file in the runner's tree that no snapshot wrote.
    std::fs::write(runner.join("mine.txt"), "not purlis's\n").unwrap();

    // The person drops the new file and changes another before the next start.
    std::fs::remove_file(world.desktop.join("new.txt")).unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "fixed again\n").unwrap();
    send_fix_checked_out(&world).expect("the next take");

    assert!(
        !runner.join("new.txt").exists(),
        "the dead take's new file is gone with the snapshot that had it"
    );
    assert_eq!(
        std::fs::read_to_string(runner.join("mine.txt"))
            .ok()
            .as_deref(),
        Some("not purlis's\n"),
        "an untracked file no snapshot wrote is never touched"
    );
    assert_eq!(
        std::fs::read_to_string(runner.join("fix.txt"))
            .ok()
            .as_deref(),
        Some("fixed again\n")
    );
    let status = crate::testgit::run(&runner, &["status", "--porcelain"]).out;
    assert!(status.contains(" M fix.txt"), "{status}");
    assert!(status.contains("?? mine.txt"), "{status}");
}

#[cfg(unix)]
#[test]
fn a_stale_index_lock_or_head_lock_of_a_killed_git_is_cleared_while_head_is_unborn() {
    let world = World::new();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    let runner = world.runner_repo();
    a_take_dies_before_its_restore_in_a_test(&runner);
    send_fix_checked_out(&world).expect_err("the first take dies");
    // As a git killed outright leaves them.
    std::fs::write(runner.join(".git/index.lock"), "").unwrap();
    std::fs::write(runner.join(".git/HEAD.lock"), "").unwrap();

    send_fix_checked_out(&world).expect("the next take clears them and checks out");
    assert_eq!(git(&runner, &["symbolic-ref", "HEAD"]), "refs/heads/fix");
    assert!(runner.join("new.txt").is_file());
    assert!(!runner.join(".git/index.lock").exists());
    assert!(!runner.join(".git/HEAD.lock").exists());

    // Once something is checked out, a lock there is never the take's to clear.
    std::fs::write(runner.join(".git/index.lock"), "").unwrap();
    send_fix_checked_out(&world).expect("a take into a repository checked out already");
    assert!(runner.join(".git/index.lock").exists());
}

#[cfg(unix)]
#[test]
fn a_lock_file_is_cleared_only_once_no_other_take_holds_the_repository() {
    let world = World::new();
    let runner = world.runner_repo();
    a_take_dies_before_its_restore_in_a_test(&runner);
    send_fix_checked_out(&world).expect_err("the first take dies");
    std::fs::write(runner.join(".git/index.lock"), "").unwrap();

    // Another take at work in the repository, as its lock on `.git` says.
    let other = std::fs::File::open(runner.join(".git")).unwrap();
    other.lock().unwrap();
    let (done, waited) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let _ = done.send(send_fix_checked_out(&world).map(|_| ()));
        });
        assert!(
            matches!(
                waited.recv_timeout(std::time::Duration::from_millis(500)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ),
            "the take waits while another holds the repository"
        );
        assert!(
            runner.join(".git/index.lock").exists(),
            "and clears nothing meanwhile"
        );
        other.unlock().unwrap();
        waited
            .recv()
            .unwrap()
            .expect("the take goes on once the other lets go");
    });
    assert!(!runner.join(".git/index.lock").exists());
    assert_eq!(git(&runner, &["symbolic-ref", "HEAD"]), "refs/heads/fix");
}

#[test]
fn after_a_take_the_index_knows_each_files_times_so_plumbing_sees_only_the_snapshots_changes() {
    let world = World::new();
    commit(&world.desktop, "keep.txt", "kept as it is\n");
    std::fs::write(world.desktop.join("fix.txt"), "fixed better\n").unwrap();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    send_fix_checked_out(&world).expect("taken");

    // Asked before anything refreshes the index, as a chat's own tooling may ask it.
    let changed = git(&world.runner_repo(), &["diff-files", "--name-only"]);
    assert_eq!(changed, "fix.txt", "only what the snapshot changed");
}

#[cfg(unix)]
#[test]
fn a_repository_whose_git_is_a_file_is_checked_out_with_nothing_to_clear() {
    let world = World::new();
    std::fs::write(world.desktop.join("new.txt"), "brand new\n").unwrap();
    let runner = world.runner_repo();
    let elsewhere = world.top.join("runner/elsewhere.git");
    git(
        &world.top,
        &[
            "init",
            "-q",
            "-b",
            UNBORN,
            "--separate-git-dir",
            elsewhere.to_str().unwrap(),
            runner.to_str().unwrap(),
        ],
    );
    assert!(runner.join(".git").is_file());

    send_fix_checked_out(&world).expect("checked out");
    assert_eq!(git(&runner, &["symbolic-ref", "HEAD"]), "refs/heads/fix");
    assert!(runner.join("new.txt").is_file());
}

#[test]
fn a_checkout_naming_a_ref_the_transfer_does_not_carry_is_refused_and_nothing_moves() {
    let world = World::new();
    let into = world.bundle_path("fix.bundle");
    let sent = bundle_branch(&world.desktop, None, "fix", &[], &into, &world.scratch()).unwrap();
    for checkout in ["refs/heads/main", "refs/purlis/snapshots/fix", "HEAD"] {
        assert!(
            matches!(
                receive(
                    &world.runner_repo(),
                    Some(&into),
                    &sent.refs,
                    Some(checkout)
                ),
                Err(Refused::NotAllowed(_))
            ),
            "{checkout}"
        );
    }
    assert_eq!(
        held_refs(&world.runner_repo()).unwrap_or_default(),
        Vec::new()
    );
}

#[test]
fn a_snapshot_of_a_project_carries_none_of_its_state_or_local_settings() {
    let world = World::new();
    let left = plane_leaves_out();
    assert!(left.iter().any(|name| name == ".purlis"), "{left:?}");
    std::fs::create_dir_all(world.desktop.join(".purlis/vaults")).unwrap();
    std::fs::write(
        world.desktop.join(".purlis/vaults/forge.json"),
        "{\"token\":\"x\"}",
    )
    .unwrap();
    std::fs::write(world.desktop.join("purlis.local.toml"), "[sandbox]\n").unwrap();
    // Nothing but what is left out: no snapshot at all.
    assert_eq!(
        snapshot(&world.desktop, &world.scratch(), &left).unwrap(),
        None
    );

    std::fs::write(world.desktop.join("fix.txt"), "a memory\n").unwrap();
    let snapshot = snapshot(&world.desktop, &world.scratch(), &left)
        .unwrap()
        .expect("the change is carried");
    let listed = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot]);
    assert!(listed.contains("fix.txt"), "{listed}");
    assert!(!listed.contains(".purlis"), "{listed}");
    assert!(!listed.contains("purlis.local.toml"), "{listed}");
}

/// The window's two ends over the link, as the link would carry them: `take_code` into the
/// runner's repository, and `give_code` back from it.
fn sent_to(runner: &Path) -> impl FnOnce(Sending<'_>) -> Result<Vec<Ref>, String> + '_ {
    move |sending| {
        receive(
            runner,
            sending.bundle,
            &sending.refs,
            Some(&sending.checkout),
        )
        .map_err(|why| why.to_string())
    }
}

#[test]
fn a_clone_is_sent_on_its_branch_with_its_work_and_its_runner_commits_come_back() {
    let world = World::new();
    std::fs::write(world.desktop.join("fix.txt"), "half done\n").unwrap();
    let runner = world.runner_repo();

    let (held, left_out) = send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    assert_eq!(left_out, Vec::<String>::new());
    assert!(named(&held, "refs/heads/fix").is_some());
    assert_eq!(
        std::fs::read_to_string(runner.join("fix.txt")).unwrap(),
        "half done\n",
        "the runner's work tree has the uncommitted work"
    );

    // The runner's chat commits; the desktop fetches it back.
    let on_the_runner = commit(&runner, "fix.txt", "done on the runner\n");
    let scratch = world.scratch();
    let kept = fetch_back(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();
    assert!(
        kept.iter()
            .any(|one| one.name == "refs/remotes/builds/fix" && one.oid == on_the_runner),
        "{kept:?}"
    );
    assert_eq!(
        std::fs::read_to_string(world.desktop.join("fix.txt")).unwrap(),
        "half done\n",
        "the desktop's own work is untouched"
    );
    // What Changes shows of it: the runner's branch, one commit ahead of the branch here.
    assert_eq!(
        on_a_runner(&world.desktop, "builds"),
        vec![OnARunner {
            branch: "fix".into(),
            oid: on_the_runner,
            ahead: 1,
        }]
    );
    assert_eq!(on_a_runner(&world.desktop, "other"), Vec::new());
    // And once the workspace has moved off that pool, while no remote has the pool's name.
    assert_eq!(on_a_pool_left(&world.desktop, "builds").len(), 1);
    git(
        &world.desktop,
        &["remote", "add", "builds", "https://example.invalid/app.git"],
    );
    assert_eq!(on_a_pool_left(&world.desktop, "builds"), Vec::new());
}

#[test]
fn a_pool_a_workspace_left_is_told_only_what_came_back_from_it() {
    let world = World::new();
    let runner = world.runner_repo();
    send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    let back = commit(&runner, "fix.txt", "done on the runner\n");
    let scratch = world.scratch();
    fetch_back(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();
    let since = commit(&world.desktop, "since.txt", "made here since\n");

    let told = std::cell::RefCell::new(Vec::new());
    let scratch = world.scratch();
    fetch_back_left(&world.desktop, "builds", false, &scratch, |have, into| {
        told.borrow_mut().clone_from(&have);
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();
    assert!(told.borrow().contains(&back), "{told:?}");
    assert!(!told.borrow().contains(&since), "{told:?}");
}

/// The commits [`fetch_back_left`] tells `runner` the desktop has, and how many bytes came back.
fn told_to_a_left_pool(world: &World, runner: &Path) -> (Vec<String>, u64) {
    let told = std::cell::RefCell::new(Vec::new());
    let bytes = std::cell::Cell::new(0);
    let scratch = world.scratch();
    fetch_back_left(&world.desktop, "builds", false, &scratch, |have, into| {
        told.borrow_mut().clone_from(&have);
        let gave = give(runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())?;
        bytes.set(std::fs::metadata(into).map_or(0, |file| file.len()));
        Ok(gave)
    })
    .unwrap();
    (told.into_inner(), bytes.get())
}

/// A desktop with 256 KiB of history that does not compress, sent to a runner, with the one
/// commit a chat then made there: the runner, what it said it held, and that commit.
fn a_large_history_sent(world: &World) -> (PathBuf, Vec<Ref>, String) {
    let mut seed: u64 = 9793;
    let noise: Vec<u8> = (0..256 * 1024)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 56) as u8
        })
        .collect();
    std::fs::write(world.desktop.join("noise.bin"), noise).unwrap();
    git(&world.desktop, &["add", "noise.bin"]);
    commit(&world.desktop, "fix.txt", "fixed again\n");
    let runner = world.runner_repo();
    let (held, _) = send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    let made = commit(&runner, "fix.txt", "done on the runner\n");
    (runner, held, made)
}

/// #9793: a chat dispatched to a pool its workspace does not run on. Nothing has come back from
/// there yet, so the first fetch says what was sent there, and one commit comes home, not the
/// whole history: while the chat runs, after it ended, and where no branch was marked as run.
#[test]
fn the_first_fetch_from_a_pool_not_run_on_leaves_out_what_was_sent_there() {
    for prefix in [AT_RUNNER, RAN_AT_RUNNER, SENT_TO] {
        let world = World::new();
        let (runner, _, made) = a_large_history_sent(&world);
        let sent = git(&world.desktop, &["rev-parse", "fix"]);
        let marked = |pool: &str, at: &str| {
            git(
                &world.desktop,
                &["update-ref", &format!("{prefix}{pool}/fix"), at],
            );
        };
        marked("builds", &sent);
        marked("other", "main");
        let since = commit(&world.desktop, "since.txt", "made here since\n");

        let (told, bytes) = told_to_a_left_pool(&world, &runner);

        assert!(!told.contains(&since), "{prefix}");
        assert_eq!(told, [sent], "{prefix}: what was sent there alone");
        assert!(bytes < 64 * 1024, "{prefix}: {bytes} bytes came back");
        assert_eq!(
            git(&world.desktop, &["rev-parse", "refs/remotes/builds/fix"]),
            made
        );
    }
}

/// The notes of what pools were sent, one `<ref> <commit>` each.
fn notes(repo: &Path) -> Vec<String> {
    git(
        repo,
        &["for-each-ref", "--format=%(refname) %(objectname)", SENT_TO],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

fn noted(pool: &str, oid: &str) -> String {
    format!("{SENT_TO}{pool}/{oid} {oid}")
}

fn branch_at(branch: &str, oid: &str) -> Ref {
    Ref {
        name: format!("{HEADS}{branch}"),
        oid: oid.to_owned(),
    }
}

/// #9793.
#[test]
fn a_fetch_from_a_pool_offers_only_what_was_sent_there() {
    let world = World::new();
    let (runner, _, _) = a_large_history_sent(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();
    let since = commit(&world.desktop, "since.txt", "made here since\n");

    let refused = |other: &str| {
        fetch_back_left(&world.desktop, "builds", false, &world.scratch(), |_, _| {
            Ok((
                vec![branch_at("fix", &sent), branch_at("other", other)],
                false,
            ))
        })
        .expect_err("a branch that neither came nor was sent there")
        .to_string()
    };

    let nowhere = "1".repeat(40);
    assert_eq!(refused(&since), refused(&nowhere));
    assert!(refused(&since).contains("refs/heads/other"));
    assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
    assert_eq!(notes(&world.desktop), [noted("builds", &sent)]);
    let (told, _) = told_to_a_left_pool(&world, &runner);
    assert_eq!(told, [sent]);
}

/// #9793: a runner leaves a branch out of its bundle where the offer reaches it, so one at an
/// earlier commit than was sent is kept.
#[test]
fn a_pools_branch_at_an_earlier_commit_than_was_sent_is_kept() {
    let world = World::new();
    let (runner, _, _) = a_large_history_sent(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    let earlier = git(&world.desktop, &["rev-parse", "fix~1"]);
    git(&runner, &["branch", "earlier", &earlier]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();

    let (told, _) = told_to_a_left_pool(&world, &runner);

    assert_eq!(told, [sent]);
    assert_eq!(
        git(
            &world.desktop,
            &["rev-parse", "refs/remotes/builds/earlier"]
        ),
        earlier
    );
}

/// A desktop that sent `fix` to the pool `builds` and has made a commit on it since, which the
/// pool was never offered, and the runner it sent to: the desktop's commit since, and the runner.
/// What was sent is the desktop's `fix~1` after it, never its `fix`.
fn sent_and_moved_on(world: &World) -> (String, PathBuf) {
    let runner = world.runner_repo();
    send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();
    let since = commit(&world.desktop, "since.txt", "made here since\n");
    (since, runner)
}

/// The runner's branch `other` at a commit made on `base`, as `runner` holds it.
fn other_made_on(runner: &Path, base: &str) -> String {
    git(runner, &["checkout", "-q", "-b", "other", base]);
    commit(runner, "other.txt", "made on the runner\n")
}

/// What [`fetch_back_left`] from `builds` answers when the runner gives the bundle at `bundle`
/// and names `heads`.
fn left_fetch_given(world: &World, bundle: &Path, heads: Vec<Ref>) -> Result<Vec<Ref>, Refused> {
    fetch_back_left(
        &world.desktop,
        "builds",
        false,
        &world.scratch(),
        |_, into| {
            std::fs::copy(bundle, into).map_err(|why| why.to_string())?;
            Ok((heads, true))
        },
    )
}

/// A fetch from a pool keeps to what was offered: a bundle cut against a commit the pool was not
/// offered is refused in the same words whether or not this machine holds that commit.
#[test]
fn a_bundle_cut_against_a_commit_not_offered_is_refused_whether_or_not_it_is_held_here() {
    let refused = |held_here: bool| {
        let world = World::new();
        let (since, runner) = sent_and_moved_on(&world);
        let base = if held_here {
            // The runner came by the desktop's commit some other way.
            git(
                &runner,
                &["fetch", "-q", &world.desktop.to_string_lossy(), &since],
            );
            since
        } else {
            git(&runner, &["checkout", "-q", "fix"]);
            commit(&runner, "elsewhere.txt", "made on the runner alone\n")
        };
        let other = other_made_on(&runner, &base);
        let bundle = world.top.join("other.bundle");
        git(
            &runner,
            &[
                "bundle",
                "create",
                "-q",
                &bundle.to_string_lossy(),
                "refs/heads/other",
                "--not",
                &base,
            ],
        );

        let answer = left_fetch_given(&world, &bundle, vec![branch_at("other", &other)]);

        assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
        answer
            .expect_err("cut against a commit not offered")
            .to_string()
    };

    assert_eq!(refused(true), refused(false));
}

/// A bundle at `into`, as git's format writes one, that names `base` as its one prerequisite and
/// `other` at `head`, and holds the pack `pack-objects` makes in `runner` of `listed` with `args`.
fn a_bundle_made_by_hand(
    runner: &Path,
    into: &Path,
    base: &str,
    head: &str,
    args: &[&str],
    listed: &str,
) {
    a_bundle_by_hand(
        runner,
        into,
        &[base],
        &[(head, "refs/heads/other")],
        args,
        listed,
    );
}

/// A bundle at `into`, as git's format writes one, whose header names `bases` as prerequisites
/// and `heads` (each a commit and a ref's name) as what it carries, whatever the pack holds: the
/// pack `pack-objects` makes in `runner` of `listed` with `args`.
fn a_bundle_by_hand(
    runner: &Path,
    into: &Path,
    bases: &[&str],
    heads: &[(&str, &str)],
    args: &[&str],
    listed: &str,
) {
    let mut asked = vec!["pack-objects", "--quiet", "--stdout"];
    asked.extend(args);
    let packed = crate::worktree::git::run_with_input(
        runner,
        &asked,
        listed.as_bytes().to_vec(),
        crate::worktree::git::READ,
    )
    .unwrap();
    assert_eq!(packed.code, Some(0), "{packed:?}");
    let mut header = String::from("# v2 git bundle\n");
    for base in bases {
        header.push_str(&format!("-{base}\n"));
    }
    for (oid, name) in heads {
        header.push_str(&format!("{oid} {name}\n"));
    }
    header.push('\n');
    let mut bytes = header.into_bytes();
    bytes.extend(packed.out);
    std::fs::write(into, bytes).unwrap();
}

/// What a fetch keeps is held to what was offered: a bundle whose prerequisite is a tree, a
/// commit's files and no commit, is refused, in the same words whether or not this machine holds
/// that tree.
#[test]
fn a_bundle_cut_against_a_tree_is_refused_whether_or_not_it_is_held_here() {
    let refused = |held_here: bool| {
        let world = World::new();
        let (since, runner) = sent_and_moved_on(&world);
        let made = if held_here {
            // The runner came by the desktop's commit some other way.
            git(
                &runner,
                &["fetch", "-q", &world.desktop.to_string_lossy(), &since],
            );
            since
        } else {
            git(&runner, &["checkout", "-q", "fix"]);
            commit(&runner, "elsewhere.txt", "made on the runner alone\n")
        };
        let tree = git(&runner, &["rev-parse", &format!("{made}^{{tree}}")]);
        // A commit of that tree with no parent: all the pack holds.
        let other = as_the_test(&runner, &["commit-tree", "-m", "other", &tree]);
        let bundle = world.top.join("other.bundle");
        a_bundle_made_by_hand(&runner, &bundle, &tree, &other, &[], &format!("{other}\n"));

        let answer = left_fetch_given(&world, &bundle, vec![branch_at("other", &other)]);

        assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
        answer.expect_err("cut against a tree").to_string()
    };

    assert_eq!(refused(true), refused(false));
}

/// What a fetch keeps is held to what was offered: a bundle whose prerequisite is a tag, though
/// of a commit the pool was offered, is refused, in the same words whether or not this machine
/// holds that tag.
#[test]
fn a_bundle_cut_against_a_tag_of_what_was_offered_is_refused_whether_or_not_it_is_held_here() {
    let refused = |held_here: bool| {
        let world = World::new();
        let (_, runner) = sent_and_moved_on(&world);
        let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
        let tag = a_tag_object(if held_here { &world.desktop } else { &runner }, &sent);
        git(&runner, &["checkout", "-q", "-b", "other", "fix"]);
        let other = commit(&runner, "other.txt", "made on the runner\n");
        let bundle = world.top.join("other.bundle");
        a_bundle_made_by_hand(
            &runner,
            &bundle,
            &tag,
            &other,
            &["--revs"],
            &format!("{other}\n^{sent}\n"),
        );

        let answer = left_fetch_given(&world, &bundle, vec![branch_at("other", &other)]);

        assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
        answer.expect_err("cut against a tag").to_string()
    };

    assert_eq!(refused(true), refused(false));
}

/// What a fetch keeps is held to what was offered: a branch the runner names at a tag, though of
/// a commit the pool was offered, is no commit, and refuses the fetch, from a pool left or one
/// run on, in the same words whether or not this machine holds that tag.
#[test]
fn a_branch_named_at_a_tag_of_what_was_offered_is_refused_whether_or_not_it_is_held_here() {
    let world = World::new();
    sent_and_moved_on(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
    let tag = a_tag_object(&world.desktop, &sent);
    let said = |oid: &str| -> [String; 2] {
        let heads = || Ok((vec![branch_at("other", oid)], false));
        let scratch = world.scratch();
        [
            fetch_back_left(&world.desktop, "builds", false, &scratch, |_, _| heads()),
            fetch_back(&world.desktop, "builds", &scratch, |_, _| heads()),
        ]
        .map(|answer| answer.expect_err("a tag is no commit").to_string())
    };

    assert_eq!(said(&tag), said(&"1".repeat(40)));
    assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
}

/// What a fetch keeps is held to what was offered: a bundle that leaves out a file its branch
/// needs is refused, in the same words whether or not this machine holds that file elsewhere.
#[test]
fn a_bundle_that_leaves_out_a_file_its_branch_needs_is_refused_whether_or_not_it_is_held_here() {
    let refused = |held_here: bool| {
        let world = World::new();
        let (_, runner) = sent_and_moved_on(&world);
        let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
        git(&runner, &["checkout", "-q", "-b", "other", "fix"]);
        // The desktop made since.txt so, on a commit it never offered.
        let text = if held_here {
            "made here since\n"
        } else {
            "made on the runner alone\n"
        };
        let other = commit(&runner, "since.txt", text);
        let tree = git(&runner, &["rev-parse", "other^{tree}"]);
        let bundle = world.top.join("other.bundle");
        a_bundle_made_by_hand(
            &runner,
            &bundle,
            &sent,
            &other,
            &[],
            &format!("{other}\n{tree}\n"),
        );

        let answer = left_fetch_given(&world, &bundle, vec![branch_at("other", &other)]);

        assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
        answer.expect_err("a file left out").to_string()
    };

    assert_eq!(refused(true), refused(false));
}

/// What a fetch keeps is held to what was offered: a pack thin against a file the pool was not
/// offered is refused, though this machine holds that file.
#[test]
fn a_bundle_thin_against_a_file_not_offered_is_refused() {
    let world = World::new();
    let (_, runner) = sent_and_moved_on(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
    let long: String = (0..400)
        .map(|n| format!("line {n} of a text no other file of the test shares\n"))
        .collect();
    let private = commit(&world.desktop, "private.txt", &long);
    git(
        &runner,
        &["fetch", "-q", &world.desktop.to_string_lossy(), &private],
    );
    git(&runner, &["checkout", "-q", "-b", "other", "fix"]);
    let other = commit(
        &runner,
        "private.txt",
        &long.replacen("line 7 ", "line seven ", 1),
    );
    let bundle = world.top.join("other.bundle");
    // Its one delta's base is the desktop's file, which only a commit not offered holds.
    a_bundle_made_by_hand(
        &runner,
        &bundle,
        &sent,
        &other,
        &["--thin", "--shallow", "--revs"],
        &format!("{other}\n^{sent}\n^{private}\n"),
    );

    let answer = left_fetch_given(&world, &bundle, vec![branch_at("other", &other)]);

    answer.expect_err("thin against a file not offered");
    assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
}

/// A runner's honest bundle still comes home: one whose branch takes back a file from before
/// what was sent, which the bundle carries, and one where the runner has nothing new to send.
#[test]
fn a_runners_branch_back_to_an_older_file_or_with_nothing_new_still_comes_home() {
    let world = World::new();
    let (runner, _, _) = a_large_history_sent(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();
    git(&runner, &["checkout", "-q", "-b", "older", &sent]);
    let older = commit(&runner, "fix.txt", "fixed\n");
    git(&runner, &["branch", "same", &sent]);

    let (told, _) = told_to_a_left_pool(&world, &runner);

    assert_eq!(told, std::slice::from_ref(&sent));
    let at = |branch: &str| {
        git(
            &world.desktop,
            &["rev-parse", &format!("refs/remotes/builds/{branch}")],
        )
    };
    assert_eq!(at("older"), older);
    assert_eq!(at("same"), sent);

    // And where the runner sends no bundle at all.
    let nothing = fetch_back_left(&world.desktop, "builds", false, &world.scratch(), |_, _| {
        Ok((vec![branch_at("same", &sent)], false))
    })
    .unwrap();
    assert!(nothing.contains(&Ref {
        name: "refs/remotes/builds/same".into(),
        oid: sent,
    }));
}

/// A runner's honest merge of two branches the pool was sent comes home from a pool left: a
/// bundle with two prerequisites, each offered.
#[test]
fn a_runners_merge_of_two_branches_sent_comes_home_from_a_pool_left() {
    let world = World::new();
    let runner = world.runner_repo();
    git(&world.desktop, &["checkout", "-q", "-b", "two", "main"]);
    let two = commit(&world.desktop, "two.txt", "the second\n");
    git(&world.desktop, &["checkout", "-q", "fix"]);
    send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    git(
        &runner,
        &["fetch", "-q", &world.desktop.to_string_lossy(), "two"],
    );
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(
        &world.desktop,
        "builds",
        &[branch_at("fix", &sent), branch_at("two", &two)],
    )
    .unwrap();
    git(&runner, &["checkout", "-q", "-b", "other", &sent]);
    as_the_test(&runner, &["merge", "-q", "--no-ff", "--no-edit", &two]);
    let merged = git(&runner, &["rev-parse", "HEAD"]);
    let bundle = world.top.join("other.bundle");
    git(
        &runner,
        &[
            "bundle",
            "create",
            "-q",
            &bundle.to_string_lossy(),
            "refs/heads/other",
            "--not",
            &sent,
            &two,
        ],
    );
    assert_eq!(prerequisites_of(&bundle).unwrap().len(), 2);

    left_fetch_given(&world, &bundle, vec![branch_at("other", &merged)]).unwrap();

    assert_eq!(
        git(&world.desktop, &["rev-parse", "refs/remotes/builds/other"]),
        merged
    );
}

/// From a pool left, a branch the runner forced back onto what was sent comes home where the
/// runner has it now, and a branch it deleted goes.
#[test]
fn a_runners_branch_forced_back_and_one_deleted_come_home_from_a_pool_left() {
    let world = World::new();
    let (_, runner) = sent_and_moved_on(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
    git(&runner, &["checkout", "-q", "-b", "other", &sent]);
    let first = commit(&runner, "other.txt", "first\n");
    git(&runner, &["branch", "doomed", &first]);
    let at = |branch: &str| {
        git(
            &world.desktop,
            &["rev-parse", &format!("refs/remotes/builds/{branch}")],
        )
    };
    told_to_a_left_pool(&world, &runner);
    assert_eq!(at("other"), first);
    assert_eq!(at("doomed"), first);

    git(&runner, &["reset", "-q", "--hard", &sent]);
    let second = commit(&runner, "other.txt", "second\n");
    git(&runner, &["branch", "-q", "-D", "doomed"]);
    let (told, _) = told_to_a_left_pool(&world, &runner);

    assert!(told.contains(&first), "{told:?}");
    assert_eq!(at("other"), second);
    assert_eq!(
        ref_names(&world.desktop, "refs/remotes/builds/doomed"),
        Vec::<String>::new()
    );
}

/// What a fetch keeps is held to what was offered on a pool the workspace runs on too: a branch
/// the runner names at a commit it neither carried nor was offered is refused before anything is
/// kept, in the same words whether or not this machine holds that commit.
#[test]
fn a_branch_at_a_commit_neither_carried_nor_offered_is_refused_on_every_fetch_of_a_pool_run_on() {
    let world = World::new();
    // A commit this machine holds that no branch reaches: the branch it was made on is gone.
    git(&world.desktop, &["checkout", "-q", "-b", "gone"]);
    let held = commit(&world.desktop, "gone.txt", "gone\n");
    git(&world.desktop, &["checkout", "-q", "fix"]);
    git(&world.desktop, &["branch", "-q", "-D", "gone"]);
    let said = |oid: &str| -> [String; 3] {
        let heads = || Ok((vec![branch_at("other", oid)], false));
        let scratch = world.scratch();
        [
            fetch_back(&world.desktop, "builds", &scratch, |_, _| heads()),
            fetch_back_beside(&world.desktop, "builds", &scratch, |_, _| heads()),
            fetch_back_with_turns(&world.desktop, "builds", &scratch, |_, _| heads()),
        ]
        .map(|answer| {
            answer
                .expect_err("a commit neither carried nor offered")
                .to_string()
        })
    };

    assert_eq!(said(&held), said(&"1".repeat(40)));
    assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
}

/// What a fetch keeps is held to what was offered on a pool run on: a bundle whose header names
/// a branch at a commit its pack does not hold is refused, in the same words whether or not this
/// machine holds that commit.
#[test]
fn a_bundle_naming_a_branch_its_pack_does_not_hold_is_refused_on_a_pool_run_on() {
    let refused = |held_here: bool| {
        let world = World::new();
        let runner = world.runner_repo();
        send(
            &world.desktop,
            &[],
            &[],
            &world.scratch(),
            Cut::Whole,
            sent_to(&runner),
        )
        .unwrap();
        // A commit this machine holds that no branch reaches: the branch it was made on is gone.
        git(&world.desktop, &["checkout", "-q", "-b", "gone"]);
        let held = commit(&world.desktop, "gone.txt", "gone\n");
        git(&world.desktop, &["checkout", "-q", "fix"]);
        git(&world.desktop, &["branch", "-q", "-D", "gone"]);
        let named = if held_here {
            held
        } else {
            git(&runner, &["checkout", "-q", "-b", "apart", "fix"]);
            commit(&runner, "apart.txt", "made on the runner alone\n")
        };
        git(&runner, &["checkout", "-q", "--orphan", "unrelated"]);
        let unrelated = commit(&runner, "unrelated.txt", "nothing to do with it\n");
        let bundle = world.top.join("other.bundle");
        a_bundle_by_hand(
            &runner,
            &bundle,
            &[],
            &[(&named, "refs/heads/other")],
            &["--revs"],
            &format!("{unrelated}\n"),
        );

        let answer = fetch_back(&world.desktop, "builds", &world.scratch(), |_, into| {
            std::fs::copy(&bundle, into).map_err(|why| why.to_string())?;
            Ok((vec![branch_at("other", &named)], true))
        });

        assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
        answer
            .expect_err("a branch its pack does not hold")
            .to_string()
    };

    assert_eq!(refused(true), refused(false));
}

/// The names of `repo`'s refs under `prefix`.
fn ref_names(repo: &Path, prefix: &str) -> Vec<String> {
    git(repo, &["for-each-ref", "--format=%(refname)", prefix])
        .lines()
        .map(str::to_owned)
        .collect()
}

/// A pool forgotten takes its notes, its marks and the branches that came back from it. A branch
/// whose commits no local branch has is kept apart, listed as forgotten, and a pool added again
/// under the name is offered none of it.
#[test]
fn a_forgotten_pools_branches_are_kept_apart_where_nothing_here_has_them_and_never_offered() {
    let world = World::new();
    let runner = world.runner_repo();
    send(
        &world.desktop,
        &[],
        &[],
        &world.scratch(),
        Cut::Whole,
        sent_to(&runner),
    )
    .unwrap();
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();
    note_sent(&world.desktop, "tests", &[branch_at("fix", &sent)]).unwrap();
    sent_to_run(&world.desktop, "builds", "fix").unwrap();
    let made = commit(&runner, "fix.txt", "done on the runner\n");
    // A branch of the runner's that this machine's own `fix` reaches.
    git(&runner, &["branch", "reached", &sent]);
    fetch_back(&world.desktop, "builds", &world.scratch(), |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();
    assert_eq!(on_a_runner(&world.desktop, "builds").len(), 2);

    let kept = forget_pool(&world.desktop, "builds").unwrap();

    assert_eq!(kept, ["fix"]);
    for gone in [
        "refs/remotes/builds/".to_owned(),
        format!("{AT_RUNNER}builds/"),
        format!("{RAN_AT_RUNNER}builds/"),
        format!("{SENT_TO}builds/"),
    ] {
        assert_eq!(
            ref_names(&world.desktop, &gone),
            Vec::<String>::new(),
            "{gone}"
        );
    }
    assert_eq!(notes(&world.desktop), [noted("tests", &sent)]);
    let left = ref_names(&world.desktop, &format!("{LEFT}builds/"));
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].ends_with("/fix"), "{left:?}");
    assert_eq!(git(&world.desktop, &["rev-parse", &left[0]]), made);
    let listed = left_by_pools_forgotten(&world.desktop);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].pool, "builds");
    assert_eq!(
        listed[0].on,
        OnARunner {
            branch: "fix".into(),
            oid: made,
            ahead: 1,
        }
    );

    // A pool added again under the name is offered none of it.
    let (told, _) = told_to_a_left_pool(&world, &runner);
    assert_eq!(told, Vec::<String>::new());
}

/// A pool forgotten where the clone has a remote of its name leaves the remote's branches alone,
/// and its own notes still go.
#[test]
fn a_forgotten_pool_named_as_a_remote_leaves_the_remotes_branches_alone() {
    let world = World::new();
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();
    git(
        &world.desktop,
        &["remote", "add", "builds", "https://example.invalid/app.git"],
    );
    git(
        &world.desktop,
        &["update-ref", "refs/remotes/builds/main", "main"],
    );

    assert_eq!(
        forget_pool(&world.desktop, "builds").unwrap(),
        Vec::<String>::new()
    );

    assert_eq!(
        ref_names(&world.desktop, "refs/remotes/builds/"),
        ["refs/remotes/builds/main"]
    );
    assert_eq!(notes(&world.desktop), Vec::<String>::new());
    assert_eq!(ref_names(&world.desktop, LEFT), Vec::<String>::new());
}

/// A bundle whose header names a ref no transfer carries is refused as one, before git is asked
/// anything of it.
#[test]
fn a_bundle_naming_no_branch_is_refused_as_one_before_its_pack_is_checked() {
    let world = World::new();
    let (_, runner) = sent_and_moved_on(&world);
    let sent = git(&world.desktop, &["rev-parse", "fix~1"]);
    git(&runner, &["checkout", "-q", "-b", "other", "fix"]);
    let other = commit(&runner, "other.txt", "made on the runner\n");
    let bundle = world.top.join("other.bundle");
    a_bundle_by_hand(
        &runner,
        &bundle,
        &[&sent],
        &[(&other, "refs/heads/a:b")],
        &["--revs"],
        &format!("{other}\n^{sent}\n"),
    );

    let answer = left_fetch_given(
        &world,
        &bundle,
        vec![Ref {
            name: "refs/heads/a:b".into(),
            oid: other,
        }],
    );

    assert_eq!(
        answer.expect_err("no branch").to_string(),
        "the runner sent `refs/heads/a:b`, which is not a branch, so nothing was fetched"
    );
    assert_eq!(on_a_runner(&world.desktop, "builds"), Vec::new());
}

/// A pool forgotten takes the turns that came back from its runner too, and leaves another
/// pool's.
#[test]
fn a_forgotten_pools_turns_go_with_it() {
    let world = World::new();
    let sent = git(&world.desktop, &["rev-parse", "fix"]);
    for pool in ["builds", "tests"] {
        git(
            &world.desktop,
            &[
                "update-ref",
                &format!("{}chat/1/start", crate::files::turns::copies_of(pool)),
                &sent,
            ],
        );
    }

    forget_pool(&world.desktop, "builds").unwrap();

    assert_eq!(
        ref_names(&world.desktop, &crate::files::turns::copies_of("builds")),
        Vec::<String>::new()
    );
    assert_eq!(
        ref_names(&world.desktop, &crate::files::turns::copies_of("tests")).len(),
        1
    );
}

/// A pool forgotten twice under one name keeps a commit once: one a forget before kept is not
/// kept again.
#[test]
fn a_commit_kept_from_a_pool_forgotten_before_is_not_kept_again() {
    let world = World::new();
    git(&world.desktop, &["checkout", "-q", "-b", "gone"]);
    let made = commit(&world.desktop, "gone.txt", "made on the runner\n");
    git(&world.desktop, &["checkout", "-q", "fix"]);
    git(&world.desktop, &["branch", "-q", "-D", "gone"]);
    let came_back = || {
        git(
            &world.desktop,
            &["update-ref", "refs/remotes/builds/fix", &made],
        );
    };
    came_back();
    assert_eq!(forget_pool(&world.desktop, "builds").unwrap(), ["fix"]);

    came_back();

    assert_eq!(
        forget_pool(&world.desktop, "builds").unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        ref_names(&world.desktop, &format!("{LEFT}builds/")).len(),
        1
    );
    assert_eq!(
        ref_names(&world.desktop, "refs/remotes/builds/"),
        Vec::<String>::new()
    );
}

/// #9793: a pool whose branches can't be kept here is not asked for them.
#[test]
fn a_pool_named_as_a_remote_of_the_clone_is_not_asked() {
    let world = World::new();
    git(
        &world.desktop,
        &["remote", "add", "builds", "https://example.invalid/app.git"],
    );
    let asked = std::cell::Cell::new(0);
    let ask = |_: Vec<String>, _: &Path| {
        asked.set(asked.get() + 1);
        Ok((Vec::new(), false))
    };

    let scratch = world.scratch();
    let answers = [
        fetch_back_left(&world.desktop, "builds", false, &scratch, ask),
        fetch_back(&world.desktop, "builds", &scratch, ask),
        fetch_back_with_turns(&world.desktop, "builds", &scratch, ask),
        fetch_back_left(&world.desktop, "not/a pool", false, &scratch, ask),
    ];

    assert!(answers.iter().all(Result::is_err), "{answers:?}");
    assert_eq!(asked.get(), 0);
}

/// #9793: with nothing recorded of a send, a pool is offered nothing.
#[test]
fn a_pool_with_no_record_of_a_send_is_offered_nothing() {
    let world = World::new();
    let (runner, _, _) = a_large_history_sent(&world);

    let (told, _) = told_to_a_left_pool(&world, &runner);

    assert_eq!(told, Vec::<String>::new());
}

/// #9793: what a pool was sent is kept until every runner of the pool has answered a fetch.
#[test]
fn what_a_pool_was_sent_is_kept_until_every_runner_of_it_has_answered_a_fetch() {
    let world = World::new();
    let sent = git(&world.desktop, &["rev-parse", "fix"]);

    note_sent(&world.desktop, "builds", &[branch_at("fix", &sent)]).unwrap();

    assert_eq!(notes(&world.desktop), [noted("builds", &sent)]);
    let spent = ended_runs(&world.desktop, "builds").unwrap();
    retire_runs(&world.desktop, &spent);
    assert_eq!(notes(&world.desktop), Vec::<String>::new());
}

/// #9793: a later send takes the place of the notes its commits reach, and of no other: work
/// made on a branch rewritten since still has its base.
#[test]
fn a_send_replaces_the_notes_it_reaches_and_keeps_the_rest() {
    let world = World::new();
    let first = git(&world.desktop, &["rev-parse", "fix"]);
    note_sent(&world.desktop, "builds", &[branch_at("fix", &first)]).unwrap();

    let second = commit(&world.desktop, "fix.txt", "fixed again\n");
    note_sent(&world.desktop, "builds", &[branch_at("fix", &second)]).unwrap();
    assert_eq!(notes(&world.desktop), [noted("builds", &second)]);

    git(&world.desktop, &["reset", "-q", "--soft", "HEAD~"]);
    let rewritten = commit(&world.desktop, "fix.txt", "rewritten\n");
    note_sent(&world.desktop, "builds", &[branch_at("fix", &rewritten)]).unwrap();
    let mut both = [noted("builds", &second), noted("builds", &rewritten)];
    both.sort();
    assert_eq!(notes(&world.desktop), both);
}

/// #9793: branches whose names could not stand side by side as refs are both noted, nothing but
/// a branch is, and a pool forgotten takes its own notes and no other pool's.
#[test]
fn every_branch_sent_is_noted_whatever_its_name_and_a_forgotten_pools_notes_go() {
    let world = World::new();
    let fix = git(&world.desktop, &["rev-parse", "fix"]);
    git(&world.desktop, &["checkout", "-q", "-b", "apart", "main"]);
    let apart = commit(&world.desktop, "apart.txt", "apart\n");
    let unnamed = Ref {
        name: "refs/purlis/other".into(),
        oid: git(&world.desktop, &["rev-parse", "main"]),
    };

    let sent = [branch_at("a", &fix), branch_at("a/b", &apart), unnamed];
    note_sent(&world.desktop, "builds", &sent).unwrap();
    note_sent(&world.desktop, "tests", &[branch_at("a", &fix)]).unwrap();

    let mut both = [noted("builds", &fix), noted("builds", &apart)];
    both.sort();
    assert_eq!(notes(&world.desktop)[..2], both);
    forget_sent(&world.desktop, "builds").unwrap();
    assert_eq!(notes(&world.desktop), [noted("tests", &fix)]);
}

#[test]
fn a_folder_that_is_not_a_repository_sends_and_fetches_nothing_and_one_on_no_branch_says_so() {
    let world = World::new();
    let plain = world.top.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(
        send(&plain, &[], &[], &world.scratch(), Cut::Whole, |_| panic!(
            "nothing is sent"
        ))
        .unwrap(),
        (Vec::new(), Vec::new())
    );
    assert_eq!(
        fetch_back(&plain, "builds", &world.scratch(), |_, _| panic!(
            "nothing is fetched"
        ))
        .unwrap(),
        Vec::new()
    );
    let main = git(&world.desktop, &["rev-parse", "main"]);
    git(&world.desktop, &["checkout", "-q", "--detach", &main]);
    assert!(matches!(
        send(
            &world.desktop,
            &[],
            &[],
            &world.scratch(),
            Cut::Whole,
            |_| panic!("nothing is sent")
        ),
        Err(Refused::NotAllowed(_))
    ));
}

#[test]
fn a_project_that_ignores_its_state_folder_is_still_snapshotted() {
    let world = World::new();
    std::fs::write(world.desktop.join(".gitignore"), "/.purlis/\n").unwrap();
    git(&world.desktop, &["add", ".gitignore"]);
    git(
        &world.desktop,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "ignore",
        ],
    );
    std::fs::create_dir_all(world.desktop.join(".purlis")).unwrap();
    std::fs::write(world.desktop.join(".purlis/this-machine.json"), "{}").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "a memory\n").unwrap();

    let snapshot = snapshot(&world.desktop, &world.scratch(), &plane_leaves_out())
        .expect("staged, whatever the project ignores")
        .expect("the change is carried");
    let listed = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot]);
    assert!(listed.contains("fix.txt"), "{listed}");
    assert!(!listed.contains(".purlis"), "{listed}");
}

#[test]
fn a_pool_named_as_a_remote_of_the_repository_is_refused_and_its_refs_are_left_alone() {
    let world = World::new();
    git(
        &world.desktop,
        &[
            "config",
            "remote.builds.url",
            "https://example.invalid/acme/web.git",
        ],
    );
    git(
        &world.desktop,
        &["update-ref", "refs/remotes/builds/main", "refs/heads/main"],
    );
    let main = git(&world.desktop, &["rev-parse", "main"]);
    let refused = take_back(&world.desktop, "builds", None, &[]).unwrap_err();
    assert!(
        matches!(&refused, Refused::NotAllowed(why) if why.contains("remote named builds")),
        "{refused:?}"
    );
    assert_eq!(
        git(&world.desktop, &["rev-parse", "refs/remotes/builds/main"]),
        main
    );
}

#[test]
fn a_bundle_carrying_a_malformed_object_is_refused_and_nothing_moves() {
    let world = World::new();
    let empty = git(
        &world.desktop,
        &["hash-object", "-w", "-t", "tree", "/dev/null"],
    );
    let bad = world.top.join("bad-commit");
    // No committer, and an author with no address: what fsck refuses.
    std::fs::write(
        &bad,
        format!("tree {empty}\nauthor nobody\n\na bad commit\n"),
    )
    .unwrap();
    let oid = git(
        &world.desktop,
        &[
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--literally",
            bad.to_str().unwrap(),
        ],
    );
    git(&world.desktop, &["update-ref", "refs/heads/bad", &oid]);
    let into = world.bundle_path("bad.bundle");
    bundle(&world.desktop, &["refs/heads/bad"], &[], &into).unwrap();
    let refused = receive(
        &world.runner_repo(),
        Some(&into),
        &[Ref {
            name: "refs/heads/bad".into(),
            oid,
        }],
        None,
    );
    assert!(matches!(refused, Err(Refused::Git(_))), "{refused:?}");
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), Vec::new());
}

#[test]
fn a_fetch_made_as_a_bundle_is_read_reaches_no_transport_but_a_file() {
    let world = World::new();
    for url in [
        "https://example.invalid/acme/web.git",
        "ssh://example.invalid/acme/web.git",
        "git://example.invalid/acme/web.git",
    ] {
        let mut args: Vec<&str> = FETCHES_WITH.to_vec();
        args.extend([
            "fetch",
            "--quiet",
            url,
            "refs/heads/main:refs/heads/elsewhere",
        ]);
        // Through purlis's network entry, as a fetch that names another repository is run: git
        // itself refuses every transport but the file one a bundle is read through.
        let ran = git::run_network(&world.desktop, None, &args).unwrap();
        assert!(!ran.ok(), "{url} was reached: {ran:?}");
        assert!(ran.err.contains("not allowed"), "{url}: {}", ran.err);
    }
}

#[test]
fn a_snapshot_carries_no_credential_file_and_no_file_with_another_link() {
    let world = World::new();
    std::fs::write(world.desktop.join(".env"), "TOKEN=x\n").unwrap();
    std::fs::write(world.desktop.join(".env.local"), "TOKEN=y\n").unwrap();
    std::fs::write(world.desktop.join("id_ed25519"), "-----BEGIN-----\n").unwrap();
    std::fs::write(world.desktop.join("server.pem"), "-----BEGIN-----\n").unwrap();
    let outside = world.top.join("outside.txt");
    std::fs::write(&outside, "not the tree's\n").unwrap();
    std::fs::hard_link(&outside, world.desktop.join("linked.txt")).unwrap();
    std::fs::write(world.desktop.join(".env.example"), "TOKEN=\n").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();

    let snapshot = snapshot(&world.desktop, &world.scratch(), &[])
        .unwrap()
        .expect("the work is carried");
    let listed: Vec<String> = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot])
        .lines()
        .map(str::to_owned)
        .collect();
    for left in [
        ".env",
        ".env.local",
        "id_ed25519",
        "server.pem",
        "linked.txt",
    ] {
        assert!(
            !listed.iter().any(|one| one == left),
            "{left} went: {listed:?}"
        );
    }
    assert!(listed.iter().any(|one| one == ".env.example"), "{listed:?}");
    assert_eq!(
        git(&world.desktop, &["show", &format!("{snapshot}:fix.txt")]),
        "the work"
    );
}

#[test]
fn a_committed_credential_file_changed_here_goes_as_it_is_committed() {
    let world = World::new();
    commit(&world.desktop, ".env", "TOKEN=committed\n");
    std::fs::write(world.desktop.join(".env"), "TOKEN=changed\n").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();
    let snapshot = snapshot(&world.desktop, &world.scratch(), &[])
        .unwrap()
        .expect("the work is carried");
    assert_eq!(
        git(&world.desktop, &["show", &format!("{snapshot}:.env")]),
        "TOKEN=committed"
    );
}

#[test]
fn a_hard_link_whose_name_spells_pathspec_magic_is_left_out_all_the_same() {
    let world = World::new();
    let outside = world.top.join("outside.txt");
    std::fs::write(&outside, "not the tree's\n").unwrap();
    std::fs::hard_link(&outside, world.desktop.join(":linked")).unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();

    let mut left = Vec::new();
    let snapshot = snapshot_leaving(&world.desktop, &world.scratch(), &[], &mut left)
        .unwrap()
        .expect("the work is carried");
    let listed = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot]);
    assert!(!listed.lines().any(|one| one == ":linked"), "{listed}");
    assert_eq!(left, vec![":linked".to_owned()]);
}

#[test]
fn a_snapshot_leaves_out_what_a_save_to_the_forge_refuses_and_says_which() {
    let world = World::new();
    // A token by its forge's own prefix, spelled in two halves so no scanner here reads one.
    let token = format!("ghp_{}", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
    std::fs::write(
        world.desktop.join(".npmrc"),
        "//registry.example.invalid/:_authToken=abc123\n",
    )
    .unwrap();
    std::fs::write(world.desktop.join("notes.txt"), format!("use {token}\n")).unwrap();
    std::fs::write(world.desktop.join("plain.txt"), "nothing secret\n").unwrap();

    let mut left = Vec::new();
    let snapshot = snapshot_leaving(&world.desktop, &world.scratch(), &[], &mut left)
        .unwrap()
        .expect("the work is carried");
    let listed = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot]);
    for gone in [".npmrc", "notes.txt"] {
        assert!(!listed.lines().any(|one| one == gone), "{gone}: {listed}");
    }
    assert!(listed.lines().any(|one| one == "plain.txt"), "{listed}");
    left.sort();
    assert_eq!(left, vec![".npmrc".to_owned(), "notes.txt".to_owned()]);
}

#[test]
fn a_remote_that_differs_from_the_pool_in_case_alone_is_refused_too() {
    let world = World::new();
    git(
        &world.desktop,
        &[
            "config",
            "remote.Builds.url",
            "https://example.invalid/acme/web.git",
        ],
    );
    let refused = take_back(&world.desktop, "builds", None, &[]).unwrap_err();
    assert!(
        matches!(&refused, Refused::NotAllowed(why) if why.contains("remote named builds")),
        "{refused:?}"
    );
}

#[test]
fn a_file_that_vanished_from_disk_after_it_was_staged_is_left_out_of_the_send() {
    let world = World::new();
    std::fs::write(world.desktop.join("gone.txt"), "here a moment\n").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();
    let index = world.scratch().join("vanished.index");
    for args in [
        &["read-tree", "HEAD"][..],
        &["add", "--", "gone.txt", "fix.txt"][..],
    ] {
        let ran = git::run_with_index(&world.desktop, &index, args).unwrap();
        assert!(ran.ok(), "{args:?}: {ran:?}");
    }
    // Staged, then gone before it is looked at: what it was can no longer be told.
    std::fs::remove_file(world.desktop.join("gone.txt")).unwrap();

    let left = keep_secrets_out(&world.desktop, &index).unwrap();

    assert_eq!(left, vec!["gone.txt".to_owned()]);
    let staged = git::run_with_index(&world.desktop, &index, &["ls-files"]).unwrap();
    assert!(
        !staged.out.lines().any(|one| one == "gone.txt"),
        "{}",
        staged.out
    );
    assert!(
        staged.out.lines().any(|one| one == "fix.txt"),
        "{}",
        staged.out
    );
}

#[test]
fn a_name_left_out_is_matched_without_regard_to_case_where_the_repository_ignores_case() {
    let world = World::new();
    git(&world.desktop, &["config", "core.ignorecase", "true"]);
    std::fs::create_dir_all(world.desktop.join("secrets")).unwrap();
    std::fs::write(world.desktop.join("secrets/plan.txt"), "mine alone\n").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();

    let snapshot = snapshot(&world.desktop, &world.scratch(), &["Secrets".to_owned()])
        .unwrap()
        .expect("the work is carried");
    let listed = git(&world.desktop, &["ls-tree", "-r", "--name-only", &snapshot]);
    assert!(!listed.contains("secrets/"), "{listed}");
    assert!(listed.lines().any(|one| one == "fix.txt"), "{listed}");
}

#[test]
fn a_tracked_file_the_repository_ignores_is_still_left_out_by_name() {
    let world = World::new();
    std::fs::create_dir_all(world.desktop.join("config")).unwrap();
    commit(&world.desktop, "config/local.yml", "committed: yes\n");
    commit(&world.desktop, ".gitignore", "config/local.yml\n");
    std::fs::write(
        world.desktop.join("config/local.yml"),
        "changed here: yes\n",
    )
    .unwrap();

    let snapshot = snapshot(
        &world.desktop,
        &world.scratch(),
        &["config/local.yml".to_owned()],
    )
    .unwrap();
    // Its change stays here: the snapshot carries nothing else, so there is none.
    assert_eq!(snapshot, None);
}

const FRESH: &str = "builds/fresh-0123456789abcdef";

/// A runner of `world` whose task committed on `fix`, and that commit.
fn a_task_committed_on_a_runner(world: &World) -> (PathBuf, String) {
    world.push_fix(&[]);
    let runner = world.runner_repo();
    let tree = world.project.join("workspaces/app/.worktrees/web/fix");
    git(
        &runner,
        &["worktree", "add", "-q", tree.to_str().unwrap(), "fix"],
    );
    let work = commit(&tree, "task.txt", "the task's commit\n");
    (runner, work)
}

/// The branches a runner at `runner` has, taken back into the desktop under `pool`.
fn fetched_back_as(world: &World, runner: &Path, pool: &str) -> Vec<Ref> {
    let into = world.bundle_path("fresh.bundle");
    let (heads, bundled) = give(runner, &[], &into).unwrap();
    let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
    take_back(&world.desktop, pool, bundle, &heads).unwrap()
}

#[test]
fn a_fresh_runners_branches_come_back_under_its_name_and_no_fetch_of_its_pool_touches_them() {
    let world = World::new();
    let (runner, work) = a_task_committed_on_a_runner(&world);

    let kept = fetched_back_as(&world, &runner, FRESH);
    assert_eq!(
        named(&kept, &format!("refs/remotes/{FRESH}/fix")).map(|r| r.oid.as_str()),
        Some(work.as_str())
    );

    // The pool's own runner never had that branch, and its fetch removes only what it had.
    let kept = take_back(&world.desktop, "builds", None, &[]).unwrap();
    assert_eq!(
        named(&kept, &format!("refs/remotes/{FRESH}/fix")).map(|r| r.oid.as_str()),
        Some(work.as_str()),
        "the fetch of the pool's own runner removed a fresh runner's branch"
    );

    // Nor may a branch of that name on the pool's own runner write over it.
    let main = git(&world.desktop, &["rev-parse", "HEAD"]);
    let posing = Ref {
        name: "refs/heads/fresh-0123456789abcdef/fix".into(),
        oid: main,
    };
    let kept = take_back(&world.desktop, "builds", None, &[posing]).unwrap();
    assert_eq!(
        named(&kept, &format!("refs/remotes/{FRESH}/fix")).map(|r| r.oid.as_str()),
        Some(work.as_str()),
        "the pool's own runner wrote over a fresh runner's branch"
    );
}

#[test]
fn a_branch_named_like_a_runner_but_not_one_is_the_pools_as_any_other() {
    let world = World::new();
    let main = git(&world.desktop, &["rev-parse", "HEAD"]);
    let branch = Ref {
        name: "refs/heads/fresh-ideas/one".into(),
        oid: main.clone(),
    };
    let kept = take_back(&world.desktop, "builds", None, &[branch]).unwrap();
    assert_eq!(
        named(&kept, "refs/remotes/builds/fresh-ideas/one").map(|r| r.oid.as_str()),
        Some(main.as_str())
    );
    let kept = take_back(&world.desktop, "builds", None, &[]).unwrap();
    assert_eq!(kept, Vec::new());
}

#[test]
fn only_a_fresh_runner_may_be_named_under_a_pool() {
    let world = World::new();
    for pool in [
        "builds/fresh-",
        "builds/fresh-0123",
        "builds/other",
        "builds/fresh-0123456789abcdeg",
        "builds/fresh-0123456789abcdef/more",
    ] {
        assert!(
            matches!(
                take_back(&world.desktop, pool, None, &[]),
                Err(Refused::NotAllowed(_))
            ),
            "{pool}"
        );
    }
}

#[test]
fn what_a_fresh_runner_left_stays_only_where_this_machine_has_it_nowhere_else() {
    let world = World::new();
    let (runner, work) = a_task_committed_on_a_runner(&world);
    git(&runner, &["branch", "copy-of-fix", "fix~1"]);
    fetched_back_as(&world, &runner, FRESH);

    keep_only_whats_new(&world.desktop, FRESH).unwrap();

    let left = refs_under(&world.desktop, &[format!("refs/remotes/{FRESH}/").as_str()]).unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].name, format!("refs/remotes/{FRESH}/fix"));
    assert_eq!(left[0].oid, work);

    // Once a branch here has the commit, nothing is left to keep.
    git(&world.desktop, &["branch", "landed", &work]);
    keep_only_whats_new(&world.desktop, FRESH).unwrap();
    assert_eq!(
        refs_under(&world.desktop, &[format!("refs/remotes/{FRESH}/").as_str()]).unwrap(),
        Vec::new()
    );
}

/// A runner's home and the projects its host keeps, apart, as a runner's pod has them.
#[cfg(unix)]
fn a_runner_home() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let home = top.join("home");
    let projects = top.join("data/projects");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&projects).unwrap();
    (dir, home, projects)
}

/// **A host started again in the same pod still finds what a task saved before** (#4933): the
/// time its first program started is kept beside its projects, so neither the restart nor a
/// program started after it moves that time on.
#[cfg(unix)]
#[test]
fn a_file_a_task_saved_before_its_host_started_again_still_keeps_the_runner() {
    use purlis_host::Code;
    let (_dir, home, projects) = a_runner_home();
    let first = Moves::in_home(home.clone());
    first.program_starting(&projects).unwrap();
    std::fs::write(home.join("findings.md"), "what the task found\n").unwrap();
    drop(first);

    let again = Moves::in_home(home.clone());
    let (_, unread) = again.repos_held(&projects).unwrap();
    assert!(
        unread.iter().any(|one| one.contains("~/findings.md")),
        "{unread:?}"
    );

    std::thread::sleep(held::CHANGED_WITHIN + std::time::Duration::from_millis(200));
    again.program_starting(&projects).unwrap();
    let (_, unread) = again.repos_held(&projects).unwrap();
    assert!(
        unread.iter().any(|one| one.contains("~/findings.md")),
        "{unread:?}"
    );
}

/// **A runner looks beyond its home, but never through purlis's own folders there** (#4933):
/// its data home and projects are left out wherever they are, and a task's file elsewhere keeps
/// it.
#[cfg(unix)]
#[test]
fn a_runner_looks_beyond_its_home_but_not_through_purlis_own_folders() {
    use purlis_host::Code;
    let (dir, home, projects) = a_runner_home();
    let root = dir.path().canonicalize().unwrap();
    let moves = Moves::in_home(home.clone()).and_beyond(root.clone());
    moves.program_starting(&projects).unwrap();
    std::fs::create_dir_all(root.join("data/browsers")).unwrap();
    std::fs::write(root.join("data/browsers/engine"), "purlis's own\n").unwrap();

    let (_, unread) = moves.repos_held(&projects).unwrap();
    assert_eq!(unread, Vec::<String>::new());

    std::fs::create_dir_all(root.join("work")).unwrap();
    std::fs::write(root.join("work/out.txt"), "a task's\n").unwrap();
    let (_, unread) = moves.repos_held(&projects).unwrap();
    assert!(
        unread.iter().any(|one| one.contains("/work/out.txt")),
        "{unread:?}"
    );
}

/// **A host that can't mark its first program starts none** (#4933): what that program kept
/// outside its project could not be found afterwards. Anything standing at the mark lets the
/// program start, and each check says it, which keeps the runner (#5103).
#[cfg(unix)]
#[test]
fn a_host_that_cannot_mark_its_first_program_starts_none() {
    use purlis_host::Code;
    use std::os::unix::fs::PermissionsExt;
    let (dir, home, projects) = a_runner_home();
    std::os::unix::fs::symlink(dir.path().join("gone"), projects.join(held::FIRST_PROGRAM))
        .unwrap();
    let moves = Moves::in_home(home.clone());

    moves.program_starting(&projects).unwrap();
    let (_, unread) = moves.repos_held(&projects).unwrap();
    assert!(
        unread
            .iter()
            .any(|one| one.contains("not a file purlis made")),
        "{unread:?}"
    );

    if rustix::process::geteuid().is_root() {
        return; // Every folder is open to root.
    }
    std::fs::remove_file(projects.join(held::FIRST_PROGRAM)).unwrap();
    std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o555)).unwrap();
    let refused = Moves::in_home(home).program_starting(&projects);
    std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(
        refused.unwrap_err().code,
        purlis_host::protocol::session::NOT_STARTED
    );
}

/// **A mark a task removed and a later start made again keeps the host's own first start**
/// (#4933): the
/// earlier of the two is taken, so what the task saved before still keeps the runner.
#[cfg(unix)]
#[test]
fn a_mark_a_task_removed_since_keeps_the_hosts_own_first_start() {
    use purlis_host::Code;
    let (_dir, home, projects) = a_runner_home();
    let moves = Moves::in_home(home.clone());
    moves.program_starting(&projects).unwrap();
    std::fs::write(home.join("findings.md"), "what the task found\n").unwrap();
    std::thread::sleep(held::CHANGED_WITHIN + std::time::Duration::from_millis(200));

    std::fs::remove_file(projects.join(held::FIRST_PROGRAM)).unwrap();
    moves.program_starting(&projects).unwrap();

    let (_, unread) = moves.repos_held(&projects).unwrap();
    assert!(
        unread.iter().any(|one| one.contains("~/findings.md")),
        "{unread:?}"
    );
}

/// **A git that plays git 2.39** (Debian 12's, Apple Git-143's), which has no `--attr-source`
/// (#2830 used it, git 2.40+): it answers its version as 2.39 and refuses that option as 2.39
/// does, with its usage after it; every other call it hands to the machine's own git.
#[cfg(unix)]
fn a_git_before_attr_source(top: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let stand_in = top.join("old-git/git");
    std::fs::create_dir_all(stand_in.parent().unwrap()).unwrap();
    let script = format!(
        r#"#!/bin/sh
for word in "$@"; do
  case "$word" in
    --version|version) echo "git version 2.39.5"; exit 0 ;;
    --attr-source*)
      echo "unknown option: $word" >&2
      echo "usage: git [-v | --version] [-h | --help] [-C <path>] [-c <name>=<value>]" >&2
      exit 129 ;;
  esac
done
exec '{}' "$@"
"#,
        crate::worktree::git::real_binary().display()
    );
    std::fs::write(&stand_in, script).unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    stand_in
}

/// **A move with a git too old to stage with no attributes says so plainly** (the person's
/// notice of 2026-11-07: "git could not stage the uncommitted work: unknown option:
/// --attr-source=… usage: git [-v | --version] …"): which git ran, the version it is and the
/// version a move needs, and never git's own usage.
#[cfg(unix)]
#[test]
fn a_snapshot_with_a_git_before_2_40_names_that_git_and_the_version_needed() {
    let world = World::new();
    std::fs::write(world.desktop.join("fix.txt"), "the work\n").unwrap();
    let stand_in = a_git_before_attr_source(&world.top);

    let refused = crate::worktree::git::with_stand_in(&stand_in, || {
        snapshot(&world.desktop, &world.scratch(), &[])
    })
    .expect_err("a git without --attr-source cannot stage the work");

    let said = refused.to_string();
    assert!(!said.contains("usage:"), "{said}");
    assert!(!said.contains("unknown option"), "{said}");
    assert!(said.contains("2.39.5"), "{said}");
    assert!(said.contains("2.40"), "{said}");
    assert!(said.contains(&stand_in.display().to_string()), "{said}");
}

/// The runner's end too: a check-out of the work that came, with a git before 2.40, says the
/// same, so a runner's image with an older git is named as plainly.
#[cfg(unix)]
#[test]
fn a_check_out_with_a_git_before_2_40_names_that_git_and_the_version_needed() {
    let world = World::new();
    let repo = world.top.join("fresh");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "unborn", "."]);
    git(
        &repo,
        &["fetch", "-q", world.desktop.to_str().unwrap(), "fix:fix"],
    );
    let stand_in = a_git_before_attr_source(&world.top);

    let refused = crate::worktree::git::with_stand_in(&stand_in, || {
        check_out_fresh(&repo, "refs/heads/fix", None)
    })
    .expect_err("a git without --attr-source cannot check the work out");

    let said = refused.to_string();
    assert!(!said.contains("usage:"), "{said}");
    assert!(said.contains("2.39.5") && said.contains("2.40"), "{said}");
}

#[test]
fn a_gits_version_is_read_from_each_way_git_spells_it() {
    for (said, wanted) in [
        ("git version 2.39.5", Some((2, 39))),
        ("git version 2.39.3 (Apple Git-143)", Some((2, 39))),
        ("git version 2.50.1 (Apple Git-155)", Some((2, 50))),
        ("git version 2.45.1.windows.1", Some((2, 45))),
        ("git version 3.0.0", Some((3, 0))),
        ("not git at all", None),
    ] {
        assert_eq!(version_of(said), wanted, "{said}");
    }
}

/// **A bundle cut short on its way moves nothing** on either end: a code stream's end can't be
/// told from a send given up part way, so what is taken rests on git refusing a pack that is not
/// whole and a ref at a commit the repository does not hold. A send given up before its first
/// byte is read as no bundle, and its refs, at commits the runner lacks, are refused the same.
#[test]
fn a_bundle_cut_short_anywhere_is_refused_by_the_runner_and_nothing_moves() {
    let world = World::new();
    let into = world.bundle_path("fix.bundle");
    let fix = Ref {
        name: "refs/heads/fix".into(),
        oid: git(&world.desktop, &["rev-parse", "fix"]),
    };
    bundle(&world.desktop, &["refs/heads/fix"], &[], &into).unwrap();
    let whole = std::fs::read(&into).unwrap();
    let header = whole.windows(2).position(|two| two == b"\n\n").unwrap() + 2;
    let mut cuts: Vec<usize> = (1..8).map(|eighth| whole.len() * eighth / 8).collect();
    cuts.extend([header, header + 1, whole.len() - 20, whole.len() - 1]);
    let cut = world.bundle_path("cut.bundle");

    for at in cuts {
        std::fs::write(&cut, &whole[..at]).unwrap();
        let taken = receive(
            &world.runner_repo(),
            Some(&cut),
            std::slice::from_ref(&fix),
            None,
        );
        assert!(taken.is_err(), "cut at {at} of {}: {taken:?}", whole.len());
        assert_eq!(
            held_refs(&world.runner_repo()).unwrap(),
            Vec::new(),
            "cut at {at}"
        );
    }
    let unsent = receive(&world.runner_repo(), None, std::slice::from_ref(&fix), None);
    assert!(unsent.is_err(), "{unsent:?}");
    assert_eq!(held_refs(&world.runner_repo()).unwrap(), Vec::new());
}

/// [`a_bundle_cut_short_anywhere_is_refused_by_the_runner_and_nothing_moves`], on the desktop as
/// it fetches a runner's branches back.
#[test]
fn a_bundle_from_the_runner_cut_short_anywhere_is_refused_and_nothing_moves() {
    let world = World::new();
    let (runner, work) = a_task_committed_on_a_runner(&world);
    let into = world.bundle_path("back.bundle");
    bundle(&runner, &["refs/heads/fix"], &[], &into).unwrap();
    let whole = std::fs::read(&into).unwrap();
    let task = Ref {
        name: "refs/heads/fix".into(),
        oid: work,
    };
    let cut = world.bundle_path("cut-back.bundle");

    for at in [1, whole.len() / 2, whole.len() - 20, whole.len() - 1] {
        std::fs::write(&cut, &whole[..at]).unwrap();
        let taken = take_back(
            &world.desktop,
            "builds",
            Some(&cut),
            std::slice::from_ref(&task),
        );
        assert!(taken.is_err(), "cut at {at} of {}: {taken:?}", whole.len());
        assert_eq!(git(&world.desktop, &["for-each-ref", "refs/remotes/"]), "");
    }
    let unsent = take_back(&world.desktop, "builds", None, std::slice::from_ref(&task));
    assert!(unsent.is_err(), "{unsent:?}");
    assert_eq!(git(&world.desktop, &["for-each-ref", "refs/remotes/"]), "");
}

// **A successor runner seeded from its predecessor** (#9358, D13): one repository of a project,
// from one runner's home to another's on the same host.

/// The repository every seed below is of.
#[cfg(unix)]
const SEEDED: &str = "workspaces/app/web";

/// A successor runner's held project, of the same id as the predecessor's, made empty.
#[cfg(unix)]
fn a_successor(world: &World) -> PathBuf {
    let into = world
        .top
        .join("successor/projects/01J9PRJCT00000000000000000");
    std::fs::create_dir_all(&into).unwrap();
    into
}

/// [`a_successor`], holding the workspace the repository is in: a seed makes a repository in a
/// workspace the successor has, never the workspace itself.
#[cfg(unix)]
fn a_successor_holding_the_workspace(world: &World) -> PathBuf {
    let into = a_successor(world);
    std::fs::create_dir_all(into.join("workspaces/app")).unwrap();
    into
}

/// Each entry's name in `dir`, sorted; none where it is not there.
#[cfg(unix)]
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Every path under `dir`, relative to it, sorted.
#[cfg(unix)]
fn everything_in(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            found.push(path.strip_prefix(dir).unwrap().display().to_string());
            if entry.file_type().unwrap().is_dir() {
                left.push(path);
            }
        }
    }
    found.sort();
    found
}

/// An executable script at `path` that leaves `mark` behind when it runs.
#[cfg(unix)]
fn a_planted_script(path: &Path, mark: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// `path` moved to `elsewhere`, a link to it left in its place.
#[cfg(unix)]
fn linked_away(path: &Path, elsewhere: &Path) {
    std::fs::rename(path, elsewhere).unwrap();
    std::os::unix::fs::symlink(elsewhere, path).unwrap();
}

/// R-083: only `refs/heads/*` cross, by the hardened fetch, and the successor then takes a send
/// cut against them.
#[cfg(unix)]
#[test]
fn a_seed_carries_the_predecessors_branches_alone_and_nothing_a_chat_planted_follows() {
    let world = World::new();
    std::fs::write(world.desktop.join("wip.txt"), "uncommitted\n").unwrap();
    let pushed = world.push_fix(&[]);
    let snapshot = format!("{SNAPSHOTS}fix");
    assert!(named(&pushed, &snapshot).is_some(), "{pushed:?}");
    let predecessor = world.runner_repo();
    let fix = named(&pushed, "refs/heads/fix").unwrap().oid.clone();
    git(&predecessor, &["update-ref", "refs/heads/other", &fix]);
    git(
        &predecessor,
        &["update-ref", "refs/remotes/origin/fix", &fix],
    );
    git(&predecessor, &["update-ref", "refs/purlis/forge/fix", &fix]);
    git(&predecessor, &["tag", "planted", &fix]);
    let mark = world.top.join("planted-ran");
    let planted = world.top.join("planted-hooks");
    for hook in [
        "post-checkout",
        "post-update",
        "pre-auto-gc",
        "reference-transaction",
    ] {
        a_planted_script(&predecessor.join(".git/hooks").join(hook), &mark);
        a_planted_script(&planted.join(hook), &mark);
    }
    let packs = world.top.join("planted-pack-objects");
    a_planted_script(&packs, &mark);
    for (key, value) in [
        ("core.hooksPath", planted.to_str().unwrap()),
        ("uploadpack.packObjectsHook", packs.to_str().unwrap()),
        ("alias.planted", "status"),
        ("remote.origin.url", "https://example.invalid/planted.git"),
    ] {
        git(&predecessor, &["config", key, value]);
    }
    std::fs::create_dir_all(predecessor.join(".git/info")).unwrap();
    std::fs::write(
        predecessor.join(".git/info/attributes"),
        "* filter=planted\n",
    )
    .unwrap();
    std::fs::write(predecessor.join("planted.txt"), "a work tree file\n").unwrap();
    let successor = a_successor_holding_the_workspace(&world);

    let seeded = seed(&world.project, &successor, SEEDED).unwrap();

    let at = repo_in(&successor, SEEDED).unwrap();
    let heads = git(
        &predecessor,
        &[
            "for-each-ref",
            "--format=%(objectname) %(refname)",
            "refs/heads/",
        ],
    );
    assert_eq!(
        git(&at, &["for-each-ref", "--format=%(objectname) %(refname)"]),
        heads,
        "only the predecessor's branches are on the successor"
    );
    assert_eq!(seeded, Seeded::Branches(held_refs(&at).unwrap()));
    assert!(named(&held_refs(&at).unwrap(), &snapshot).is_none());
    for key in [
        "core.hooksPath",
        "uploadpack.packObjectsHook",
        "alias.planted",
        "remote.origin.url",
    ] {
        // `--local` reads the successor's own config file alone: the runner this test's git goes
        // through puts `core.hooksPath=/dev/null` on the command line (`NO_PROGRAMS`), which a
        // plain `--get` reports as the key's value though nothing was ever written to the file.
        let got = crate::testgit::run(&at, &["config", "--local", "--get", key]);
        assert!(!got.ok(), "{key} followed: {got:?}");
    }
    assert!(!at.join(".git/hooks/post-checkout").exists());
    assert!(!at.join(".git/info/attributes").exists());
    assert!(!mark.exists(), "something planted in the predecessor ran");
    assert_eq!(names_in(&at), [".git"], "no work tree file follows");
    assert_eq!(
        git(&at, &["symbolic-ref", "HEAD"]),
        format!("{HEADS}{UNBORN}")
    );

    // The first send to the successor carries only what changed, and checks out there.
    commit(&world.desktop, "fix.txt", "more\n");
    let have: Vec<String> = held_refs(&at)
        .unwrap()
        .into_iter()
        .map(|one| one.oid)
        .collect();
    let into = world.bundle_path("after-seed.bundle");
    let sent = bundle_branch(
        &world.desktop,
        Some((world.desktop.as_path(), &[][..])),
        "fix",
        &have,
        &into,
        &world.scratch(),
    )
    .unwrap();
    assert_eq!(sent.bundled, Bundled::Wrote);
    assert!(!prerequisites_of(&into).unwrap().is_empty(), "sent whole");
    receive(&at, Some(&into), &sent.refs, Some("refs/heads/fix")).unwrap();
    assert_eq!(
        std::fs::read_to_string(at.join("fix.txt")).unwrap(),
        "more\n"
    );
}

/// R-082: both ends resolve through [`repo_in`], so a link on either is never seeded through.
#[cfg(unix)]
#[test]
fn a_link_anywhere_from_the_project_down_to_the_repository_is_not_seeded() {
    for linked in [
        "workspaces",
        "workspaces/app",
        SEEDED,
        "workspaces/app/web/.git",
    ] {
        let world = World::new();
        world.push_fix(&[]);
        let successor = a_successor(&world);
        linked_away(&world.project.join(linked), &world.top.join("elsewhere"));

        let seeded = seed(&world.project, &successor, SEEDED);

        assert!(
            matches!(seeded, Err(Refused::NotAllowed(_))),
            "the predecessor's {linked}: {seeded:?}"
        );
        assert!(
            names_in(&successor).is_empty(),
            "the predecessor's {linked}"
        );
    }

    // A `.git` that names another folder as the repository is no repository of its own.
    let world = World::new();
    world.push_fix(&[]);
    let successor = a_successor(&world);
    let git_dir = world.runner_repo().join(".git");
    let elsewhere = world.top.join("elsewhere.git");
    std::fs::rename(&git_dir, &elsewhere).unwrap();
    std::fs::write(&git_dir, format!("gitdir: {}\n", elsewhere.display())).unwrap();
    let seeded = seed(&world.project, &successor, SEEDED);
    assert!(matches!(seeded, Err(Refused::NotAllowed(_))), "{seeded:?}");
    assert!(names_in(&successor).is_empty());

    for linked in ["workspaces", "workspaces/app", SEEDED] {
        let world = World::new();
        world.push_fix(&[]);
        let successor = a_successor(&world);
        let place = successor.join(linked);
        std::fs::create_dir_all(&place).unwrap();
        let elsewhere = world.top.join("elsewhere");
        linked_away(&place, &elsewhere);
        let before = everything_in(&elsewhere);

        let seeded = seed(&world.project, &successor, SEEDED);

        assert!(
            matches!(seeded, Err(Refused::NotAllowed(_))),
            "the successor's {linked}: {seeded:?}"
        );
        assert_eq!(
            everything_in(&elsewhere),
            before,
            "the successor's {linked}: written through the link"
        );
    }

    // The project's own repository goes over the link alone (D12).
    let world = World::new();
    let successor = a_successor(&world);
    git(&world.project, &["init", "-q", "-b", "main", "."]);
    commit(&world.project, "README", "own\n");
    let seeded = seed(&world.project, &successor, "");
    assert!(matches!(seeded, Err(Refused::NotAllowed(_))), "{seeded:?}");
    assert!(names_in(&successor).is_empty());
}

/// R-084: a seed runs only into a repository that does not exist yet on the successor.
#[cfg(unix)]
#[test]
fn an_existing_repository_on_the_successor_is_left_alone() {
    let world = World::new();
    world.push_fix(&[]);

    // A repository there, in either of a workspace's two places.
    let successor = a_successor(&world);
    let theirs = successor.join("workspaces/app/repos/web");
    std::fs::create_dir_all(&theirs).unwrap();
    git(&theirs, &["init", "-q", "-b", "main", "."]);
    commit(&theirs, "theirs.txt", "theirs\n");
    std::fs::write(theirs.join("untracked.txt"), "untracked\n").unwrap();
    assert_eq!(repo_in(&successor, SEEDED).unwrap(), theirs);
    let refs = git(&theirs, &["for-each-ref"]);
    let config = std::fs::read_to_string(theirs.join(".git/config")).unwrap();

    assert_eq!(
        seed(&world.project, &successor, SEEDED).unwrap(),
        Seeded::LeftAlone
    );
    assert_eq!(git(&theirs, &["for-each-ref"]), refs);
    assert_eq!(
        std::fs::read_to_string(theirs.join(".git/config")).unwrap(),
        config
    );
    assert_eq!(names_in(&theirs), [".git", "theirs.txt", "untracked.txt"]);
    assert_eq!(names_in(&successor.join("workspaces/app")), ["repos"]);

    // A folder that is no repository yet: a take may be making it.
    let world = World::new();
    world.push_fix(&[]);
    let successor = a_successor(&world);
    let making = repo_in(&successor, SEEDED).unwrap();
    std::fs::create_dir_all(&making).unwrap();
    std::fs::write(making.join("arriving"), "").unwrap();

    assert_eq!(
        seed(&world.project, &successor, SEEDED).unwrap(),
        Seeded::LeftAlone
    );
    assert_eq!(names_in(&making), ["arriving"]);
    assert_eq!(names_in(&successor.join("workspaces/app")), ["web"]);
}

/// R-084: a seed another is making now is left to it, and one a killed seed left half made is
/// cleared and made again.
#[cfg(unix)]
#[test]
fn a_seed_another_is_making_is_left_to_it_and_one_left_half_made_is_made_again() {
    let world = World::new();
    world.push_fix(&[]);
    let successor = a_successor_holding_the_workspace(&world);
    // Where a seed makes it: `new_repo_in`, the place every new clone goes.
    let at = new_repo_in(&successor, SEEDED).unwrap();
    let staged = seed::staged_beside(&at);
    std::fs::create_dir_all(&staged).unwrap();
    let held = std::fs::File::open(&staged).unwrap();
    held.lock().unwrap();

    assert_eq!(
        seed(&world.project, &successor, SEEDED).unwrap(),
        Seeded::LeftAlone
    );
    assert!(!at.exists());
    assert!(names_in(&staged).is_empty(), "the other's seed was touched");

    // That seed was killed: what it left is cleared, and the seed is made.
    drop(held);
    let mark = world.top.join("left-ran");
    a_planted_script(&staged.join(".git/hooks/post-update"), &mark);
    std::fs::write(staged.join("left.txt"), "left\n").unwrap();

    let seeded = seed(&world.project, &successor, SEEDED).unwrap();

    assert_eq!(seeded, Seeded::Branches(held_refs(&at).unwrap()));
    assert!(named(&held_refs(&at).unwrap(), "refs/heads/fix").is_some());
    assert!(!staged.exists());
    assert_eq!(names_in(&at), [".git"]);
    assert!(!at.join(".git/hooks").exists());
    assert!(!mark.exists());
    assert_eq!(names_in(&successor.join("workspaces/app")), ["repos"]);
    assert_eq!(names_in(&successor.join("workspaces/app/repos")), ["web"]);
}

/// R-083: every object is checked as it crosses, and a seed refused leaves nothing behind.
#[cfg(unix)]
#[test]
fn a_seed_whose_objects_fail_their_checks_makes_nothing_and_leaves_nothing_behind() {
    let world = World::new();
    let pushed = world.push_fix(&[]);
    let predecessor = world.runner_repo();
    let fix = named(&pushed, "refs/heads/fix").unwrap().oid.clone();
    let blob_file = world.top.join("blob");
    std::fs::write(&blob_file, "planted\n").unwrap();
    let blob = git(
        &predecessor,
        &["hash-object", "-w", blob_file.to_str().unwrap()],
    );
    // A tree with an entry named `.git`, which git's checks refuse.
    let mut tree = b"100644 .git\0".to_vec();
    tree.extend(
        (0..blob.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&blob[at..at + 2], 16).unwrap()),
    );
    let tree_file = world.top.join("tree");
    std::fs::write(&tree_file, tree).unwrap();
    let tree = git(
        &predecessor,
        &[
            "hash-object",
            "-w",
            "-t",
            "tree",
            "--literally",
            tree_file.to_str().unwrap(),
        ],
    );
    let bad = git(
        &predecessor,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit-tree",
            &tree,
            "-p",
            &fix,
            "-m",
            "a .git in a tree",
        ],
    );
    git(&predecessor, &["update-ref", "refs/heads/bad", &bad]);
    let successor = a_successor(&world);

    let seeded = seed(&world.project, &successor, SEEDED);

    assert!(seeded.is_err(), "{seeded:?}");
    let at = repo_in(&successor, SEEDED).unwrap();
    assert!(!at.exists());
    assert_eq!(names_in(at.parent().unwrap()), Vec::<String>::new());
}

/// Seeds from a predecessor whose `.git` was reshaped by `shape`, and says nothing was made.
#[cfg(unix)]
fn a_source_shaped_by(shape: impl FnOnce(&Path, &Path)) {
    let world = World::new();
    world.push_fix(&[]);
    let successor = a_successor(&world);
    let git_dir = world.runner_repo().join(".git");
    shape(&git_dir, &world.top.join("elsewhere"));

    let seeded = seed(&world.project, &successor, SEEDED);

    assert!(matches!(seeded, Err(Refused::NotAllowed(_))), "{seeded:?}");
    assert!(names_in(&successor).is_empty());
}

/// R-082: a source that names another folder's repository is not one of its own.
#[cfg(unix)]
#[test]
fn a_source_with_a_commondir_is_not_seeded() {
    a_source_shaped_by(|git_dir, _| {
        std::fs::write(git_dir.join("commondir"), "../other\n").unwrap()
    });
}

/// R-082: a source whose object store is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_objects_are_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| linked_away(&git_dir.join("objects"), elsewhere));
}

/// R-082: a source whose refs folder is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_refs_are_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| linked_away(&git_dir.join("refs"), elsewhere));
}

/// R-082: a source whose `HEAD` is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_head_is_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| linked_away(&git_dir.join("HEAD"), elsewhere));
}

/// R-082: a source that borrows another object store is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_alternates_is_not_seeded() {
    a_source_shaped_by(|git_dir, _| {
        std::fs::create_dir_all(git_dir.join("objects/info")).unwrap();
        std::fs::write(
            git_dir.join("objects/info/alternates"),
            "/elsewhere/objects\n",
        )
        .unwrap();
    });
}

/// R-082: a source whose packed refs are a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_packed_refs_are_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::write(elsewhere, "").unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("packed-refs")).unwrap();
    });
}

/// R-082: a source whose branches folder is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_branches_folder_is_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| linked_away(&git_dir.join("refs/heads"), elsewhere));
}

/// R-082: a source whose pack folder is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_whose_pack_folder_is_a_link_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| linked_away(&git_dir.join("objects/pack"), elsewhere));
}

/// R-082: a source with a link anywhere under its object store is not seeded: a fan-out folder.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_fan_out_folder_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        // A push's objects arrive in a pack (`transfer.unpackLimit`), so a loose object is
        // written here, and its fan-out folder is the one linked away.
        let blob = elsewhere.with_file_name("loose-blob");
        std::fs::write(&blob, "a loose object\n").unwrap();
        let oid = git(
            git_dir.parent().unwrap(),
            &["hash-object", "-w", blob.to_str().unwrap()],
        );
        let folder = git_dir.join("objects").join(&oid[..2]);
        assert!(
            folder.join(&oid[2..]).is_file(),
            "a loose object was written"
        );
        linked_away(&folder, elsewhere);
    });
}

/// R-082: a source with a linked file in its pack folder is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_pack_file_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::write(elsewhere, "").unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("objects/pack/pack-0.pack")).unwrap();
    });
}

/// R-082: a source with a linked branch file under its branches folder is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_branch_file_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::write(elsewhere, "").unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("refs/heads/linked")).unwrap();
    });
}

/// R-082: a source whose table folder is a link is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_table_folder_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::create_dir_all(elsewhere).unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("reftable")).unwrap();
    });
}

/// R-083: a branch of the source named as the successor's unborn one does not fail the seed.
#[cfg(unix)]
#[test]
fn a_source_branch_named_as_the_unborn_one_is_left_out_and_the_rest_seeded() {
    let world = World::new();
    let pushed = world.push_fix(&[]);
    let fix = named(&pushed, "refs/heads/fix").unwrap().oid.clone();
    git(
        &world.runner_repo(),
        &["update-ref", "refs/heads/purlis/held", &fix],
    );
    let successor = a_successor_holding_the_workspace(&world);

    let seeded = seed(&world.project, &successor, SEEDED).unwrap();

    let at = repo_in(&successor, SEEDED).unwrap();
    assert_eq!(seeded, Seeded::Branches(held_refs(&at).unwrap()));
    assert!(named(&held_refs(&at).unwrap(), "refs/heads/fix").is_some());
    assert!(named(&held_refs(&at).unwrap(), "refs/heads/purlis/held").is_none());
}

/// R-082: a source with a linked `shallow` file is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_shallow_file_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::write(elsewhere, "").unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("shallow")).unwrap();
    });
}

/// R-082: a source with a linked file under its `info` folder is not seeded.
#[cfg(unix)]
#[test]
fn a_source_with_a_linked_grafts_file_is_not_seeded() {
    a_source_shaped_by(|git_dir, elsewhere| {
        std::fs::write(elsewhere, "").unwrap();
        std::fs::create_dir_all(git_dir.join("info")).unwrap();
        std::os::unix::fs::symlink(elsewhere, git_dir.join("info/grafts")).unwrap();
    });
}

/// R-082: a seed that fails says what failed in plain words and quotes nothing from the source.
#[cfg(unix)]
#[test]
fn a_failing_seeds_refusal_quotes_nothing_from_the_source() {
    let world = World::new();
    world.push_fix(&[]);
    let successor = a_successor_holding_the_workspace(&world);
    let planted = "planted-distinctive-line-4f1c9a";
    let refs = world.runner_repo().join(".git/refs/heads");
    std::fs::write(
        refs.join(planted),
        "0123456789abcdef0123456789abcdef01234567\n",
    )
    .unwrap();

    let seeded = seed(&world.project, &successor, SEEDED);

    let Err(Refused::Git(said)) = seeded else {
        panic!("a source naming a missing object is refused: {seeded:?}");
    };
    assert!(!said.contains(planted), "{said}");
    assert!(said.contains("could not be read"), "{said}");
}

// **The same seed, over two runners' homes** (#9359): what a seed's container runs, each home
// mounted whole.

/// The project every home below keeps.
#[cfg(unix)]
const KEPT: &str = "01J9PRJCT00000000000000000";

/// A predecessor's home holding [`SEEDED`] of [`KEPT`] on `fix`, and a successor's home with its
/// data folder begun and nothing in it, as pairing leaves it.
#[cfg(unix)]
fn two_homes(world: &World) -> (PathBuf, PathBuf, Want) {
    world.push_fix(&[]);
    let from = world.top.join("from");
    let kept = from.join(".local/share/purlis/projects").join(KEPT);
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::rename(world.project.join("workspaces"), kept.join("workspaces")).unwrap();
    let into = world.top.join("into");
    std::fs::create_dir_all(into.join(".local/share/purlis")).unwrap();
    let want = Want {
        project: KEPT.into(),
        repo: SEEDED.into(),
    };
    (from, into, want)
}

/// A seed never makes a workspace, so the successor's is made before it (F1a's note).
#[cfg(unix)]
#[test]
fn a_successors_home_is_given_the_workspace_and_then_the_predecessors_branches() {
    let world = World::new();
    let (from, into, want) = two_homes(&world);

    let seeded = seed_home(&from, &into, &want).unwrap();

    let at = into
        .join(".local/share/purlis/projects")
        .join(KEPT)
        .join("workspaces/app/repos/web");
    assert_eq!(seeded, Seeded::Branches(held_refs(&at).unwrap()));
    assert_eq!(seed_home(&from, &into, &want).unwrap(), Seeded::LeftAlone);
}

/// Nothing is made on a successor for a repository the predecessor does not hold.
#[cfg(unix)]
#[test]
fn a_repository_the_predecessor_does_not_hold_makes_nothing_on_the_successor() {
    let world = World::new();
    let (from, into, want) = two_homes(&world);
    let gone = Want {
        repo: "workspaces/other/api".into(),
        ..want
    };

    assert!(seed_home(&from, &into, &gone).is_err());

    assert_eq!(
        names_in(&into.join(".local/share/purlis")),
        Vec::<String>::new()
    );
}

/// No folder from either home down to the repository is a link.
#[cfg(unix)]
#[test]
fn a_link_on_the_way_from_a_home_to_a_project_seeds_nothing() {
    for side in ["from", "into"] {
        for part in [".local", ".local/share", ".local/share/purlis"] {
            let world = World::new();
            let (from, into, want) = two_homes(&world);
            let home = if side == "from" { &from } else { &into };
            linked_away(&home.join(part), &world.top.join("elsewhere"));

            assert!(seed_home(&from, &into, &want).is_err(), "{side} {part}");
        }
    }
}

/// A project's id that could walk anywhere is no project.
#[cfg(unix)]
#[test]
fn a_project_that_is_no_id_seeds_nothing() {
    let world = World::new();
    let (from, into, want) = two_homes(&world);
    for project in ["..", "../..", "a/b", ""] {
        let want = Want {
            project: project.into(),
            ..want.clone()
        };
        assert!(seed_home(&from, &into, &want).is_err(), "{project:?}");
    }
}

/// A link swapped in on the way to a seed's folder is not followed.
#[test]
fn a_seeds_folders_are_never_made_through_a_link() {
    let base = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), base.path().join("workspaces")).unwrap();

    let made = seed::made_without_links(base.path(), &base.path().join("workspaces/app/repos"));

    assert_eq!(made, None);
    assert!(!elsewhere.path().join("app").exists());
}

/// A runner's image with a git that may still fetch lazily seeds nothing.
#[test]
fn a_git_older_than_2_45_or_of_no_version_seeds_nothing() {
    for old in ["git version 2.44.2", "git version 2.39.5", "nonsense"] {
        assert!(seed::too_old(old).is_some(), "{old}");
    }
    for new in [
        "git version 2.45.0",
        "git version 2.51.0",
        "git version 3.0.0",
    ] {
        assert_eq!(seed::too_old(new), None, "{new}");
    }
}
