// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A first send cut at depth 1, against real repositories (#9929, ADR 0078 as amended
//! 2026-12-19): the desktop's clone with a history behind its tip, and a runner's repository
//! made for it.

use std::path::{Path, PathBuf};

use super::super::*;
use super::MOST_SHALLOW;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim().to_string()
}

fn git_fails(dir: &Path, args: &[&str]) -> bool {
    !crate::testgit::run(dir, args).ok()
}

/// A commit in `dir` with `file` holding `text`, by a test's own identity, never signed.
fn commit(dir: &Path, file: &str, text: &str) -> String {
    commit_saying(dir, file, text, text)
}

/// [`commit`], its message `said`: a large `text` is more than one argument may hold.
fn commit_saying(dir: &Path, file: &str, text: &str, said: &str) -> String {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            said,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

struct World {
    _dir: tempfile::TempDir,
    top: PathBuf,
    desktop: PathBuf,
    project: PathBuf,
}

impl World {
    /// A desktop clone on `fix`, three commits deep, the oldest holding a file the tip no longer
    /// has.
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let desktop = top.join("desktop/workspaces/app/web");
        std::fs::create_dir_all(&desktop).unwrap();
        git(&desktop, &["init", "-q", "-b", "main", "."]);
        commit(&desktop, "old.txt", "only in history\n");
        git(&desktop, &["rm", "-q", "old.txt"]);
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

    fn runner(&self) -> PathBuf {
        repo_in(&self.project, "workspaces/app/web").unwrap()
    }

    fn scratch(&self, name: &str) -> PathBuf {
        let scratch = self.top.join("scratch").join(name);
        std::fs::create_dir_all(&scratch).unwrap();
        scratch
    }

    /// The desktop's bundle of `fix`, cut as `cut` says, leaving out `have`.
    fn cut(&self, have: &[String], cut: Cut) -> (Sent, PathBuf) {
        let scratch = self.scratch("send");
        let into = scratch.join("fix.bundle");
        let sent =
            bundle_branch_cut(&self.desktop, None, "fix", have, &into, &scratch, cut).unwrap();
        (sent, into)
    }

    fn tip(&self) -> String {
        git(&self.desktop, &["rev-parse", "fix"])
    }

    fn shallow_file(&self) -> PathBuf {
        self.runner().join(".git/shallow")
    }
}

fn sent_bundle(sent: &Sent, into: &Path) -> Option<PathBuf> {
    (sent.bundled == Bundled::Wrote).then(|| into.to_path_buf())
}

#[test]
fn a_send_that_stands_on_nothing_is_the_tip_alone_and_names_it_as_cut() {
    let world = World::new();

    let (sent, _) = world.cut(&[], Cut::Tips);

    assert_eq!(sent.shallow, [world.tip()]);
    assert_eq!(sent.bundled, Bundled::Wrote);
}

#[test]
fn a_cut_tip_reaches_the_runner_as_a_shallow_clone_with_its_files_whole() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();

    let held = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        Some("refs/heads/fix"),
        &sent.shallow,
    )
    .unwrap();

    assert!(held.iter().any(|one| one.oid == world.tip()));
    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "1");
    assert_eq!(
        std::fs::read_to_string(runner.join("fix.txt")).unwrap(),
        "fixed\n"
    );
    assert!(
        git_fails(&runner, &["cat-file", "-e", "HEAD~1"]),
        "no history went"
    );
}

#[test]
fn a_cut_bundle_is_smaller_than_the_whole_history() {
    let world = World::new();
    let (_, tips) = world.cut(&[], Cut::Tips);
    let tips = std::fs::metadata(&tips).unwrap().len();
    let (whole, into) = world.cut(&[], Cut::Whole);

    assert_eq!(whole.shallow, Vec::<String>::new());
    assert!(std::fs::metadata(&into).unwrap().len() > tips);
}

#[test]
fn a_send_that_stands_on_what_the_runner_holds_is_not_cut() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    let held = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    let next = commit(&world.desktop, "fix.txt", "fixed again\n");

    let have: Vec<String> = held.into_iter().map(|one| one.oid).collect();
    let (sent, into) = world.cut(&have, Cut::Tips);

    assert_eq!(sent.shallow, Vec::<String>::new());
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-parse", "fix"]), next);
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "2");
}

impl World {
    /// The runner holds `fix` cut to its tip, whose files hold a large one, and the clone has a
    /// branch `sibling` cut from `main`, beside it: what the runner holds, and the sibling's tip.
    fn a_sibling_of_the_cut_tip(&self) -> (Vec<String>, String) {
        git(&self.desktop, &["checkout", "-q", "main"]);
        let mut seed: u64 = 10411;
        let noise: String = (0..LARGE)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                char::from(33 + ((seed >> 56) % 90) as u8)
            })
            .collect();
        commit_saying(&self.desktop, "large.txt", &noise, "large");
        git(&self.desktop, &["branch", "-q", "-f", "fix", "main"]);
        git(&self.desktop, &["checkout", "-q", "fix"]);
        commit(&self.desktop, "fix.txt", "fixed\n");
        let (sent, into) = self.cut(&[], Cut::Tips);
        let held = receive_cut(
            &self.runner(),
            sent_bundle(&sent, &into).as_deref(),
            &sent.refs,
            None,
            &sent.shallow,
        )
        .unwrap();
        git(&self.desktop, &["checkout", "-q", "-b", "sibling", "main"]);
        let tip = commit(&self.desktop, "sibling.txt", "beside it\n");
        (held.into_iter().map(|one| one.oid).collect(), tip)
    }

    /// The desktop's bundle of `branch`, cut beside `have`.
    fn beside(&self, branch: &str, have: &[String]) -> (Sent, PathBuf) {
        let scratch = self.scratch("beside");
        let into = scratch.join("beside.bundle");
        let cut = Cut::TipsBesideHeld;
        let sent =
            bundle_branch_cut(&self.desktop, None, branch, have, &into, &scratch, cut).unwrap();
        (sent, into)
    }
}

/// The bytes of the file every branch of [`World::a_sibling_of_the_cut_tip`] holds.
const LARGE: usize = 1 << 20;

/// #10411: a sibling of the branch a runner holds cut goes without the files they share, where a
/// bundle that stands on their shared history is refused, and the runner has it whole.
#[test]
fn a_sibling_of_a_cut_tip_goes_without_the_files_the_runner_holds() {
    let world = World::new();
    let (have, tip) = world.a_sibling_of_the_cut_tip();
    let runner = world.runner();
    let scratch = world.scratch("plain");
    let into = scratch.join("plain.bundle");
    let plain = bundle_branch_cut(
        &world.desktop,
        None,
        "sibling",
        &have,
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    let refused = receive_cut(&runner, Some(&into), &plain.refs, None, &plain.shallow);
    assert!(
        matches!(refused, Err(Refused::MissingBase { .. })),
        "it stands on history below the runner's cut: {refused:?}"
    );

    let (sent, into) = world.beside("sibling", &have);

    assert_eq!(sent.shallow, std::slice::from_ref(&tip));
    let bytes = std::fs::metadata(&into).unwrap().len();
    assert!(bytes < 4096, "its difference alone goes: {bytes} bytes");
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-parse", "sibling"]), tip);
    assert_eq!(git(&runner, &["show", "sibling:sibling.txt"]), "beside it");
    git(&runner, &["fsck", "--strict"]);
}

/// #10411: a branch left behind the tip the runner holds cut is no commit the runner has, though
/// here it is in that tip's history: it goes, cut beside it.
#[test]
fn a_branch_behind_a_cut_tip_goes_beside_it() {
    let world = World::new();
    let (have, _) = world.a_sibling_of_the_cut_tip();
    let behind = git(&world.desktop, &["rev-parse", "main"]);

    let (sent, into) = world.beside("main", &have);

    assert_eq!(sent.shallow, std::slice::from_ref(&behind));
    assert!(std::fs::metadata(&into).unwrap().len() < 4096);
    let runner = world.runner();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-parse", "main"]), behind);
    git(&runner, &["fsck", "--strict"]);
}

/// #10411: a runner that does not hold what the send left out refuses it, and nothing moves.
#[test]
fn a_cut_beside_what_the_runner_lacks_is_refused_and_nothing_moves() {
    let world = World::new();
    let (have, tip) = world.a_sibling_of_the_cut_tip();
    let (sent, into) = world.beside("sibling", &have);
    let empty = repo_in(&world.project, "workspaces/app/empty").unwrap();

    let refused = receive_cut(
        &empty,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    );

    assert!(matches!(refused, Err(Refused::Git(_))), "{refused:?}");
    assert_eq!(git(&empty, &["for-each-ref"]), "");
    assert!(!empty.join(".git/shallow").exists(), "no cut is left there");

    // git leaves what the refused bundle carried there, the tip among it: the send made whole
    // after it still lands.
    let scratch = world.scratch("whole");
    let into = scratch.join("whole.bundle");
    let whole = bundle_branch_cut(
        &world.desktop,
        None,
        "sibling",
        &[],
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    receive_cut(&empty, Some(&into), &whole.refs, None, &whole.shallow).unwrap();
    assert_eq!(git(&empty, &["rev-parse", "sibling"]), tip);
    assert_eq!(git(&empty, &["rev-list", "--count", "sibling"]), "1");
}

impl World {
    /// The runner refused `sibling` cut beside what it lacks, and git kept that tip there without
    /// its parent: the runner's repository, and the tip.
    fn a_tip_a_refused_send_left(&self) -> (PathBuf, String) {
        let (have, tip) = self.a_sibling_of_the_cut_tip();
        let (sent, into) = self.beside("sibling", &have);
        let runner = repo_in(&self.project, "workspaces/app/refused").unwrap();
        let bundle = sent_bundle(&sent, &into);
        let refused = receive_cut(&runner, bundle.as_deref(), &sent.refs, None, &sent.shallow);
        assert!(refused.is_err(), "{refused:?}");
        git(&runner, &["cat-file", "-e", &tip]);
        let parent = git(&self.desktop, &["rev-parse", "main"]);
        assert!(git_fails(&runner, &["cat-file", "-e", &parent]));
        (runner, tip)
    }

    /// `branch` sent to `runner` as a first send is, cut to its tip.
    fn sends_cut(&self, branch: &str, runner: &Path) {
        let scratch = self.scratch("again");
        let into = scratch.join("again.bundle");
        let sent = bundle_branch_cut(&self.desktop, None, branch, &[], &into, &scratch, Cut::Tips)
            .unwrap();
        receive_cut(runner, Some(&into), &sent.refs, None, &sent.shallow).unwrap();
    }
}

/// #10463: a commit made on a tip a refused send left behind stays cut where it lands: the tip's
/// own history is not there, so nothing joins the commit to it.
#[test]
fn a_cut_commit_on_a_tip_a_refused_send_left_stays_cut() {
    let world = World::new();
    let (runner, _) = world.a_tip_a_refused_send_left();
    let next = commit(&world.desktop, "sibling.txt", "beside it again\n");

    world.sends_cut("sibling", &runner);

    assert_eq!(git(&runner, &["log", "--format=%H", "sibling"]), next);
    git(&runner, &["fsck", "--strict"]);
    // Sent once more, held by now: it is still not joined to what is not there.
    world.sends_cut("sibling", &runner);
    assert_eq!(git(&runner, &["log", "--format=%H", "sibling"]), next);
}

/// #10463: a forge ref is not set at such a commit either: the code is left to the link.
#[cfg(unix)]
#[test]
fn a_forge_ref_is_never_set_at_a_commit_whose_history_is_not_there() {
    let world = World::new();
    let (runner, tip) = world.a_tip_a_refused_send_left();
    let held = format!("{}{tip}", super::super::quarantine::HELD);
    let upstream = Ref {
        name: format!("{}upstream", super::super::quarantine::FORGE),
        oid: tip,
    };

    let set = receive_forge(&runner, None, &[(upstream, held)], &[]).unwrap();

    assert_eq!(set, []);
    assert_eq!(git(&runner, &["for-each-ref"]), "");
}

/// #10463: no branch is moved onto a commit a refused send left behind without its history.
#[test]
fn a_branch_is_never_moved_onto_a_commit_whose_history_is_not_there() {
    let world = World::new();
    let (runner, tip) = world.a_tip_a_refused_send_left();
    let named = Ref {
        name: "refs/heads/sibling".into(),
        oid: tip.clone(),
    };

    let refused = receive(&runner, None, std::slice::from_ref(&named), None);

    assert!(
        matches!(&refused, Err(Refused::MissingBase { oids, .. }) if *oids == [tip]),
        "{refused:?}"
    );
    assert_eq!(git(&runner, &["for-each-ref"]), "");
}

#[test]
fn a_cut_bundle_taken_without_its_cut_named_is_refused_and_nothing_moves() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &[],
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(git_fails(
        &runner,
        &["rev-parse", "--verify", "--quiet", "fix"]
    ));
    assert!(!world.shallow_file().exists());
}

#[test]
fn a_cut_the_bundle_does_not_carry_is_refused_and_the_shallow_file_is_put_back() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    let elsewhere = git(&world.desktop, &["rev-parse", "main"]);

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &[elsewhere],
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(!world.shallow_file().exists(), "the file is as it was");
    assert!(!runner.join(".git/shallow.lock").exists());
}

#[test]
fn more_cut_commits_than_a_send_may_name_are_refused_before_anything_is_written() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let many: Vec<String> = (0..=MOST_SHALLOW).map(|n| format!("{n:040x}")).collect();

    let refused = receive_cut(
        &world.runner(),
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &many,
    );

    assert!(
        matches!(refused, Err(Refused::NotAllowed(_))),
        "{refused:?}"
    );
    assert!(!world.shallow_file().exists());
}

#[test]
fn a_cut_commit_that_is_not_a_full_name_is_refused() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);

    let refused = receive_cut(
        &world.runner(),
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &["HEAD".to_owned()],
    );

    assert!(
        matches!(refused, Err(Refused::NotAllowed(_))),
        "{refused:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_shallow_file_is_replaced_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere");
    std::fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, world.shallow_file()).unwrap();

    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();

    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "kept\n");
    let file = std::fs::symlink_metadata(world.shallow_file()).unwrap();
    assert!(file.is_file(), "a file of its own now");
}

/// A git folder that is a link is never written through: what it names keeps its own shallow file.
#[cfg(unix)]
#[test]
fn a_git_folder_that_is_a_link_is_refused_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere.git");
    std::fs::rename(runner.join(".git"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, runner.join(".git")).unwrap();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert!(
        !elsewhere.join("shallow").exists(),
        "nothing written through it"
    );
    assert!(!elsewhere.join("shallow.lock").exists());
}

/// A link planted in place of git's lock is never written through, and the take is refused.
#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_shallow_lock_is_refused_and_what_it_names_is_untouched() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere");
    std::fs::write(&elsewhere, "kept\n").unwrap();
    std::os::unix::fs::symlink(&elsewhere, runner.join(".git/shallow.lock")).unwrap();

    let refused = receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    );

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "kept\n");
}

/// A refused take whose cut names `elsewhere`, a commit the bundle does not carry, so the
/// runner's `shallow` file is recorded and then put back.
fn refused_take(world: &World, runner: &Path) {
    let (sent, into) = world.cut(&[], Cut::Tips);
    let elsewhere = git(&world.desktop, &["rev-parse", "main"]);
    let refused = receive_cut(
        runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &[elsewhere],
    );
    assert!(refused.is_err(), "{refused:?}");
}

/// A `shallow` file that is a hard link to another file is not the repository's own: what it
/// holds is never copied back once a take is refused, and the file it shares is untouched.
#[cfg(unix)]
#[test]
fn a_hard_linked_shallow_file_holding_other_bytes_is_never_copied_back() {
    let world = World::new();
    let runner = world.runner();
    made(&runner).unwrap();
    let elsewhere = world.top.join("elsewhere");
    let other = format!("{:040x}\nnot a commit at all\n", 7);
    std::fs::write(&elsewhere, &other).unwrap();
    std::fs::hard_link(&elsewhere, world.shallow_file()).unwrap();

    refused_take(&world, &runner);

    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), other);
    assert!(
        std::fs::symlink_metadata(world.shallow_file()).is_err(),
        "nothing of it put back"
    );
    assert!(!runner.join(".git/shallow.lock").exists());
}

/// What a refused take puts back is only what git would read: each line a commit's full name.
#[test]
fn a_refused_take_puts_back_only_the_full_names_the_shallow_file_held() {
    let world = World::new();
    let runner = world.runner();
    made(&runner).unwrap();
    let held = format!("{:040x}", 7);
    std::fs::write(
        world.shallow_file(),
        format!("not a commit\n{held}\nHEAD\n{held}x\n"),
    )
    .unwrap();

    refused_take(&world, &runner);

    assert_eq!(
        std::fs::read_to_string(world.shallow_file()).unwrap(),
        format!("{held}\n")
    );
}

/// #10490: an update's `fetch --depth=1` may cut a commit while a take is under way. A take then
/// refused takes out the lines it added, and the update's stays: without it that commit's history
/// would end in one that is missing.
#[test]
fn a_refused_take_keeps_the_cut_an_update_beside_it_added() {
    let world = World::new();
    let runner = world.runner();
    made(&runner).unwrap();
    let held = format!("{:040x}", 7);
    std::fs::write(world.shallow_file(), format!("{held}\n")).unwrap();
    let recorded = super::record(&runner, &[world.tip()]).unwrap();
    let theirs = format!("{:040x}", 8);
    let now = std::fs::read_to_string(world.shallow_file()).unwrap();
    assert_eq!(now, format!("{held}\n{}\n", world.tip()));
    std::fs::write(world.shallow_file(), format!("{now}{theirs}\n")).unwrap();

    recorded.ended(&runner, false);

    assert_eq!(
        std::fs::read_to_string(world.shallow_file()).unwrap(),
        format!("{held}\n{theirs}\n")
    );
    assert!(!runner.join(".git/shallow.lock").exists());
}

/// The file a refused take puts back is no wider open than git makes one, whatever stood there.
#[cfg(unix)]
#[test]
fn a_put_back_shallow_file_is_no_wider_open_than_git_makes_one() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let runner = world.runner();
    made(&runner).unwrap();
    std::fs::write(world.shallow_file(), format!("{:040x}\n", 7)).unwrap();
    std::fs::set_permissions(world.shallow_file(), std::fs::Permissions::from_mode(0o777)).unwrap();

    refused_take(&world, &runner);

    let mode = std::fs::metadata(world.shallow_file())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7133, 0, "{mode:o}");
}

/// #10463: an update of the clone, which no take waits on, leaves the cut a take recorded for a
/// commit it is still bringing: without it the branch's history would end in one that is missing.
#[test]
fn an_update_beside_a_take_leaves_the_cut_of_a_commit_still_on_its_way() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    made(&runner).unwrap();
    let recorded = super::record(&runner, &sent.shallow).unwrap();

    uncut_what_is_held(&runner).unwrap();

    let cut = std::fs::read_to_string(world.shallow_file()).unwrap();
    assert_eq!(cut.trim(), world.tip());
    let bundle = into.to_str().unwrap();
    let fix = "refs/heads/fix:refs/heads/fix";
    git(&runner, &["fetch", "-q", "--no-tags", bundle, fix]);
    recorded.ended(&runner, true);
    assert_eq!(git(&runner, &["log", "--format=%H", "fix"]), world.tip());
    git(&runner, &["fsck", "--strict"]);
}

/// #10463: the desktop keeps no runner's branch at a commit it holds without its history, and
/// keeps none of the others named with it.
#[test]
fn a_runners_branch_is_never_kept_at_a_commit_whose_history_is_not_there() {
    let world = World::new();
    let (here, tip) = world.a_tip_a_refused_send_left();
    world.sends_cut("fix", &here);
    let before = git(&here, &["for-each-ref"]);
    let named = [("fix", world.tip()), ("sibling", tip.clone())].map(|(branch, oid)| Ref {
        name: format!("refs/heads/{branch}"),
        oid,
    });

    let refused = take_back(&here, "builds", None, &named);

    assert!(
        matches!(&refused, Err(Refused::NotAllowed(why)) if why.contains(&tip)),
        "{refused:?}"
    );
    assert_eq!(git(&here, &["for-each-ref"]), before);
}

/// #10463: a runner's branch named at a file, a folder or a tag is kept nowhere, though all of it
/// is there.
#[test]
fn a_runners_branch_is_never_kept_at_what_is_no_commit() {
    let world = World::new();
    let desktop = &world.desktop;
    let identity = ["-c", "user.name=Test", "-c", "user.email=test"];
    let tag = ["-c", "tag.gpgSign=false", "tag", "-a", "-m", "one", "v1"];
    git(desktop, &[&identity[..], &tag[..]].concat());

    for what in ["fix:fix.txt", "fix^{tree}", "v1"] {
        let named = Ref {
            name: "refs/heads/fix".into(),
            oid: git(desktop, &["rev-parse", what]),
        };
        let refused = take_back(desktop, "builds", None, &[named]);
        assert!(
            matches!(refused, Err(Refused::NotAllowed(_))),
            "{what}: {refused:?}"
        );
        assert_eq!(git(desktop, &["for-each-ref", "refs/remotes"]), "");
    }
}

/// #9929: **the desktop's clone keeps its whole history** after it fetches back from a runner that
/// holds the branch cut: the cut is the runner's, never the desktop's.
#[test]
fn the_desktop_clone_stays_whole_after_a_fetch_back_from_a_cut_runner() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        Some("refs/heads/fix"),
        &sent.shallow,
    )
    .unwrap();
    note_sent(&world.desktop, "builds", &sent.refs).unwrap();
    let made_there = commit(&runner, "fix.txt", "done on the runner\n");

    let scratch = world.scratch("fetch");
    let kept = fetch_back(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();

    assert!(kept.iter().any(|one| one.oid == made_there), "{kept:?}");
    assert!(!world.desktop.join(".git/shallow").exists());
    assert_eq!(
        git(&world.desktop, &["rev-parse", "--is-shallow-repository"]),
        "false"
    );
    assert_eq!(
        git(&world.desktop, &["rev-list", "--count", &made_there]),
        "4"
    );
}

/// #9929: **a whole send to a runner that holds the tip cut fills its history in**: once what a
/// cut commit stands on is held, the commit is no longer recorded as cut.
#[test]
fn a_whole_send_to_a_runner_that_holds_the_tip_cut_fills_its_history_in() {
    let world = World::new();
    let runner = world.runner();
    // The runner holds `main` cut, one commit deep of its two.
    let scratch = world.scratch("main");
    let into = scratch.join("main.bundle");
    let sent = bundle_branch_cut(
        &world.desktop,
        None,
        "main",
        &[],
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        None,
        &sent.shallow,
    )
    .unwrap();
    assert_eq!(git(&runner, &["rev-list", "--count", "main"]), "1");
    // Then `fix` whole, on `main`, with all that `main` stands on.
    let scratch = world.scratch("whole");
    let whole = scratch.join("whole.bundle");
    let sent = bundle_branch_cut(
        &world.desktop,
        None,
        "fix",
        &[],
        &whole,
        &scratch,
        Cut::Whole,
    )
    .unwrap();
    assert!(sent.shallow.is_empty());

    receive(
        &runner,
        sent_bundle(&sent, &whole).as_deref(),
        &sent.refs,
        None,
    )
    .unwrap();

    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "false"
    );
    assert_eq!(git(&runner, &["rev-list", "--count", "fix"]), "3");
}

#[test]
fn a_runner_commit_on_a_cut_tip_comes_home_though_the_branch_here_moved_back() {
    let world = World::new();
    let (sent, into) = world.cut(&[], Cut::Tips);
    let runner = world.runner();
    receive_cut(
        &runner,
        sent_bundle(&sent, &into).as_deref(),
        &sent.refs,
        Some("refs/heads/fix"),
        &sent.shallow,
    )
    .unwrap();
    note_sent(&world.desktop, "builds", &sent.refs).unwrap();
    let made_there = commit(&runner, "fix.txt", "done on the runner\n");
    // The branch here no longer reaches what was sent: only the note does.
    git(&world.desktop, &["reset", "-q", "--hard", "main"]);

    let scratch = world.scratch("fetch");
    let kept = fetch_back(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();

    assert!(
        kept.iter()
            .any(|one| one.name == "refs/remotes/builds/fix" && one.oid == made_there),
        "{kept:?}"
    );
}

/// #9931: **a runner whose code came from the forge gives its commits back as one sent over the
/// link does**: the clone took the tip from the quarantine at a forge ref, cut at depth 1, the
/// branch was moved onto it with no bundle, and a commit made there on it comes home.
#[cfg(unix)]
#[test]
fn a_commit_on_code_that_came_from_the_forge_comes_home() {
    let world = World::new();
    let tip = world.tip();
    let runner = world.runner();
    // The quarantine's bundle of the tip, cut at depth 1, as its held ref.
    let held = format!("{}{tip}", super::super::quarantine::HELD);
    git(&world.desktop, &["update-ref", &held, &tip]);
    let scratch = world.scratch("forge");
    let into = scratch.join("forge.bundle");
    let (bundled, cut) = super::bundle_as(
        &world.desktop,
        &[held.as_str()],
        &[],
        &into,
        &scratch,
        Cut::Tips,
    )
    .unwrap();
    git(&world.desktop, &["update-ref", "-d", &held]);
    assert_eq!(bundled, Bundled::Wrote);
    let upstream = Ref {
        name: format!("{}upstream", super::super::quarantine::FORGE),
        oid: tip.clone(),
    };
    receive_forge(&runner, Some(&into), &[(upstream, held)], &cut).unwrap();
    // The send over the link carries nothing: the branch is moved onto what came.
    let branch = Ref {
        name: "refs/heads/fix".into(),
        oid: tip.clone(),
    };
    receive(
        &runner,
        None,
        std::slice::from_ref(&branch),
        Some("refs/heads/fix"),
    )
    .unwrap();
    note_sent(&world.desktop, "builds", &[branch]).unwrap();
    let made_there = commit(&runner, "fix.txt", "done on the runner\n");

    let scratch = world.scratch("fetch");
    let kept = fetch_back_with_turns(&world.desktop, "builds", &scratch, |have, into| {
        give(&runner, &have, into)
            .map(|(heads, bundled)| (heads, bundled == Bundled::Wrote))
            .map_err(|why| why.to_string())
    })
    .unwrap();

    assert_eq!(
        git(&runner, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert!(
        kept.iter()
            .any(|one| one.name == "refs/remotes/builds/fix" && one.oid == made_there),
        "{kept:?}"
    );
}
