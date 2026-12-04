// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::Cell;
use std::path::{Path, PathBuf};

use purlis_core::provenance::not_merged_alone;
use purlis_core::worktree;

use super::*;

/// git in `dir`, for a test's own setup, checked, never signing.
fn git(dir: &Path, args: &[&str]) -> String {
    let ran = purlis_core::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.email=t@e.invalid", "-c", "user.name=t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args),
    )
    .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
    String::from_utf8_lossy(&ran.stdout).trim().to_owned()
}

/// A plane with workspace `alpha` holding a clone of `thing` on `main`, which has an `origin`:
/// a bare repository beside the plane that has `main`. Answers the dir, the plane's root, the
/// clone and the origin.
fn plane() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(dir.path()).unwrap();
    let root = top.join("plane");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    let origin = top.join("origin.git");
    git(&top, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let clone = root.join("workspaces/alpha/thing");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q", "-b", "main", "."]);
    git(&clone, &["config", "user.email", "t@e.invalid"]);
    git(&clone, &["config", "user.name", "t"]);
    git(&clone, &["config", "commit.gpgsign", "false"]);
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "one"]);
    git(
        &clone,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    git(&clone, &["push", "-q", "-u", "origin", "main"]);
    (dir, root, clone, origin)
}

/// Every commit the clone and its folders know, on any ref.
fn commits(clone: &Path) -> String {
    git(clone, &["rev-list", "--all", "--count"])
}

/// A commit of everything in `folder`.
fn commit(folder: &Path, file: &str) {
    std::fs::write(folder.join(file), format!("{file}\n")).unwrap();
    git(folder, &["add", "-A"]);
    git(folder, &["commit", "-q", "-m", file]);
}

/// **Push N commits never makes a commit** (M2, R-300): the folder's branch reaches its remote
/// with exactly the commits it had, and what the folder held uncommitted, a changed file and a
/// new one, is still uncommitted after it.
#[test]
fn push_never_creates_a_commit() {
    let (_dir, root, clone, origin) = plane();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    commit(&added.path, "fix");
    std::fs::write(added.path.join("README.md"), "changed, not committed\n").unwrap();
    std::fs::write(added.path.join("new.txt"), "new, not committed\n").unwrap();
    let before = commits(&clone);
    let status = git(&added.path, &["status", "--porcelain"]);
    let head = git(&added.path, &["rev-parse", "HEAD"]);

    let pushed = push_in(&root, "alpha", "thing", "piece");

    assert!(pushed.is_ok(), "{pushed:?}");
    assert_eq!(commits(&clone), before, "Push made no commit");
    assert_eq!(git(&added.path, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        git(&added.path, &["status", "--porcelain"]),
        status,
        "what was uncommitted stays so"
    );
    let named = format!("refs/heads/{}", added.branch);
    assert_eq!(
        git(&origin, &["rev-parse", &named]),
        head,
        "the remote has the branch at the folder's own commit"
    );
}

/// A change `billing-v2` in `alpha` whose members are `thing` and `web`, each on
/// `change/billing-v2`.
fn a_change(root: &Path) {
    let mut record = purlis_core::change::Record::new(
        "billing-v2",
        "one bill",
        "steward",
        "2026-10-02T00:00:00Z",
    );
    for repo in ["thing", "web"] {
        record.members.push(purlis_core::change::Member {
            repo: repo.into(),
            branch: "change/billing-v2".into(),
            needs: Vec::new(),
        });
    }
    purlis_core::change::store::write(root, "alpha", &record).unwrap();
}

/// **A change's branch offers Land the change… and is never merged alone** (M2, R-611, D21.1):
/// the row reads the change from the records (`change_of_branch`), and each of the three merge
/// carriers, `mergeWorktree`, the task's merge and Merge when checks pass, refuses a merge of
/// that branch with spec.md's words naming the change, before anything merges. A branch in no
/// change still merges.
#[test]
fn a_change_s_branch_offers_land_the_change_and_refuses_merge_alone() {
    use purlis_core::dispatchplace;
    let (_dir, root, clone, _origin) = plane();
    a_change(&root);
    let member =
        worktree::add(&root, "alpha", "thing", "member", Some("change/billing-v2")).unwrap();
    commit(&member.path, "bill");
    let alone = worktree::add(&root, "alpha", "thing", "alone", Some("alone")).unwrap();
    commit(&alone.path, "solo");
    let main = || git(&clone, &["rev-parse", "refs/heads/main"]);
    let was = main();
    let refused = not_merged_alone("billing-v2");
    assert_eq!(
        refused,
        "Not merged: this branch is part of the change “billing-v2”. Land the change to merge \
         its branches in order."
    );

    // The row's act and the refusal read the same answer.
    assert_eq!(
        purlis_core::provenance::change_of_branch(&root, "alpha", "thing", "change/billing-v2")
            .as_deref(),
        Some("billing-v2")
    );
    let mut words = purlis_core::reposmodel::RowWords {
        act: Some(purlis_core::reposmodel::Act::Offer(
            purlis_core::reposmodel::NeedsAct::MergeWorktree.offer("row"),
        )),
        ..Default::default()
    };
    purlis_core::reposmodel::needs::in_change(&mut words, "row", Some("billing-v2"));
    assert_eq!(
        words.act,
        Some(purlis_core::reposmodel::Act::Offer(
            purlis_core::reposmodel::NeedsAct::LandChange.offer("row")
        )),
        "the row carries Land the change… and no merge act"
    );

    // mergeWorktree.
    assert_eq!(
        crate::worktrees::merge_piece(&root, "alpha", "thing", "member").map(|m| m.now),
        Err(refused.clone())
    );
    assert_eq!(main(), was, "mergeWorktree merged nothing");

    // The task's merge, at the commit the person was shown.
    let tree = dispatchplace::Tree {
        workspace: "alpha".to_owned(),
        repo: "thing".to_owned(),
        piece: "member".to_owned(),
        branch: Some("change/billing-v2".to_owned()),
    };
    let tip = git(&member.path, &["rev-parse", "HEAD"]);
    let iso = purlis_core::worktree::git::Isolated::default();
    match dispatchplace::merge(&root, &tree, &tip, &iso) {
        Err(dispatchplace::NotMerged::Refused(said)) => assert_eq!(said, refused),
        other => panic!("the task's merge was not refused alone: {other:?}"),
    }
    assert_eq!(main(), was, "the task's merge merged nothing");

    // Merge when checks pass: the forge is never asked.
    let asked = Cell::new(0);
    let forge = || {
        asked.set(asked.get() + 1);
        Ok("asked".to_owned())
    };
    assert_eq!(
        merge_when_checks_pass_in(&root, "alpha", "thing", "change/billing-v2", forge),
        Err(refused)
    );
    assert_eq!(asked.get(), 0, "no merge was asked of the forge");

    // A branch in no change still merges, by each carrier's way.
    assert_eq!(
        merge_when_checks_pass_in(&root, "alpha", "thing", "alone", forge),
        Ok("asked".to_owned())
    );
    assert_eq!(asked.get(), 1);
    let merged = crate::worktrees::merge_piece(&root, "alpha", "thing", "alone");
    assert!(merged.is_ok(), "{merged:?}");
    assert_ne!(main(), was, "a branch in no change merged");
}

/// **Wire again writes the project's layer into the folder** (M2, R-300): a folder whose
/// layer was taken out reads wired again after it.
#[test]
fn wire_again_puts_the_project_s_layer_back_in_the_folder() {
    let (_dir, root, _clone, _origin) = plane();
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::fs::write(
        root.join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Bash(rm -rf /)"]}}"#,
    )
    .unwrap();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    let wired = added.path.join(".claude/settings.json");
    assert!(wired.is_file(), "a cut wires the folder");
    std::fs::remove_file(&wired).unwrap();

    let said = wire_in(&root, "alpha", "thing", "piece");

    assert!(said.is_ok(), "{said:?}");
    assert!(wired.is_file(), "the layer is back");
}

/// **Pull N commits brings the clone up to its remote, and never over uncommitted changes**
/// (M2, R-300).
#[test]
fn pull_brings_the_clone_up_to_its_remote_and_never_over_uncommitted_changes() {
    let (dir, root, clone, origin) = plane();
    // Somebody else pushes a commit to main.
    let other = dir.path().join("other");
    git(
        dir.path(),
        &["clone", "-q", &origin.display().to_string(), "other"],
    );
    commit(&other, "theirs");
    git(&other, &["push", "-q", "origin", "main"]);
    let theirs = git(&other, &["rev-parse", "HEAD"]);

    let pulled = pull_in(&root, "alpha", "thing");

    assert!(pulled.is_ok(), "{pulled:?}");
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), theirs);

    commit(&other, "more");
    git(&other, &["push", "-q", "origin", "main"]);
    std::fs::write(clone.join("README.md"), "mine, not committed\n").unwrap();
    assert!(
        pull_in(&root, "alpha", "thing").is_err(),
        "refused over uncommitted changes"
    );
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), theirs);
    assert_eq!(
        std::fs::read_to_string(clone.join("README.md")).unwrap(),
        "mine, not committed\n"
    );
}

/// **Wire again never writes through a link out of the workspace** (M2, R-300): a folder that
/// was swapped for a link to somewhere else is refused, and nothing is written there.
#[cfg(unix)]
#[test]
fn wire_again_never_writes_through_a_link_out_of_the_workspace() {
    let (dir, root, _clone, _origin) = plane();
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::fs::write(
        root.join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Bash(rm -rf /)"]}}"#,
    )
    .unwrap();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    // A repository of its own, so a wire that reached it would have somewhere to hide files.
    git(&outside, &["init", "-q", "-b", "main", "."]);
    std::fs::rename(&added.path, dir.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&outside, &added.path).unwrap();

    let said = wire_in(&root, "alpha", "thing", "piece");

    assert!(said.is_err(), "{said:?}");
    let written: Vec<_> = std::fs::read_dir(&outside)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != ".git")
        .collect();
    assert_eq!(
        written,
        Vec::<std::ffi::OsString>::new(),
        "nothing written outside"
    );
    assert_eq!(
        git(&outside, &["status", "--porcelain", "--ignored"]),
        "",
        "nothing hidden there either"
    );
}

/// **A pull that stops on a conflict puts the clone back** (M2, R-300): the window has no
/// Continue or Abort, so the clone is never left part-way through a rebase.
#[test]
fn a_pull_that_stops_on_a_conflict_puts_the_clone_back() {
    let (dir, root, clone, origin) = plane();
    let other = dir.path().join("other");
    git(
        dir.path(),
        &["clone", "-q", &origin.display().to_string(), "other"],
    );
    std::fs::write(other.join("README.md"), "theirs\n").unwrap();
    git(&other, &["commit", "-q", "-am", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    std::fs::write(clone.join("README.md"), "mine\n").unwrap();
    git(&clone, &["commit", "-q", "-am", "mine"]);
    let mine = git(&clone, &["rev-parse", "HEAD"]);

    let pulled = pull_in(&root, "alpha", "thing");

    assert!(pulled.is_err(), "{pulled:?}");
    assert!(
        purlis_core::gitstate::stopped(&clone).is_none(),
        "the clone is not left part-way: {pulled:?}"
    );
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), mine);
    assert_eq!(git(&clone, &["symbolic-ref", "--short", "HEAD"]), "main");
}

/// A forge that answers one request and records every ask to merge it.
struct FakeForge {
    request: Option<purlis_core::forge::pr::Request>,
    head: String,
    answer: AutoMerge,
    asked: std::cell::RefCell<Vec<(u64, String)>>,
}

impl FakeForge {
    fn with(state: purlis_core::forge::pr::State, head: &str, answer: AutoMerge) -> FakeForge {
        FakeForge {
            request: Some(purlis_core::forge::pr::Request {
                number: 12,
                url: "https://github.com/acme/api/pull/12".to_owned(),
                state,
                head: head.to_owned(),
                base: Some("main".to_owned()),
                mergeable: purlis_core::forge::pr::Mergeable::Clean,
            }),
            head: head.to_owned(),
            answer,
            asked: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl AutoMergeForge for FakeForge {
    fn kind(&self) -> purlis_core::forge::Kind {
        purlis_core::forge::Kind::GitHub
    }
    fn by_head(&self, _branch: &str) -> Result<Option<purlis_core::forge::pr::Request>, String> {
        Ok(self.request.clone())
    }
    fn head(&self, _request: &purlis_core::forge::pr::Pr) -> Result<String, String> {
        Ok(self.head.clone())
    }
    fn request_auto_merge(
        &self,
        request: &purlis_core::forge::pr::Pr,
        head: &str,
    ) -> Result<AutoMerge, String> {
        self.asked
            .borrow_mut()
            .push((request.number, head.to_owned()));
        Ok(self.answer.clone())
    }
}

const SHOWN: &str = "1111111111111111111111111111111111111111";

/// **Merge when checks pass asks the forge at exactly the commit the person was shown** (M2,
/// R-300): the open request's head, when it is the row's commit, is the one named to the forge;
/// a request moved since is refused and nothing is asked.
#[test]
fn merge_when_checks_pass_is_pinned_to_the_commit_shown() {
    use purlis_core::forge::pr::State;
    let forge = FakeForge::with(State::Open, SHOWN, AutoMerge::Queued);
    assert_eq!(
        merge_when_checks_pass_with(&forge, "fix", SHOWN),
        Ok("#12 merges once its checks pass, at the commit it is at now.".to_owned())
    );
    assert_eq!(*forge.asked.borrow(), vec![(12, SHOWN.to_owned())]);

    let moved = FakeForge::with(State::Open, &"2".repeat(40), AutoMerge::Queued);
    assert_eq!(
        merge_when_checks_pass_with(&moved, "fix", SHOWN),
        Err(
            "Not set to merge: #12 is at a commit you were not shown, pushed since. Look at what \
             was pushed, then press Merge when checks pass again."
                .to_owned()
        )
    );
    assert!(
        moved.asked.borrow().is_empty(),
        "nothing asked of a moved request"
    );
}

/// **Only an open request is asked to merge** (M2, R-300): a merged, a closed or a missing one
/// is refused and the forge is never asked.
#[test]
fn merge_when_checks_pass_asks_only_about_an_open_request() {
    use purlis_core::forge::pr::State;
    for state in [State::Closed, State::Merged { commit: None }] {
        let forge = FakeForge::with(state.clone(), SHOWN, AutoMerge::Queued);
        assert_eq!(
            merge_when_checks_pass_with(&forge, "fix", SHOWN),
            Err(
                "No open pull request merges fix, so there is nothing to merge when checks \
                 pass. Open one first."
                    .to_owned()
            ),
            "{state:?}"
        );
        assert!(forge.asked.borrow().is_empty(), "{state:?}");
    }
    let mut none = FakeForge::with(State::Open, SHOWN, AutoMerge::Queued);
    none.request = None;
    assert!(merge_when_checks_pass_with(&none, "fix", SHOWN).is_err());
    assert!(none.asked.borrow().is_empty());
}

/// **Each forge answer has its own words** (M2, R-300): queued, a merge train, not queued with
/// the forge's reason, and no auto-merge on the repo, each with what to do.
#[test]
fn merge_when_checks_pass_says_each_forge_answer() {
    use purlis_core::forge::backend::{Capability, Reason, Unavailable};
    use purlis_core::forge::pr::State;
    let said = |answer| {
        merge_when_checks_pass_with(&FakeForge::with(State::Open, SHOWN, answer), "fix", SHOWN)
    };
    assert_eq!(
        said(AutoMerge::JoinedTrain),
        Ok(
            "#12 joined its merge train, and merges in its turn once the train's checks pass."
                .to_owned()
        )
    );
    assert_eq!(
        said(AutoMerge::NotQueued("no checks to wait for".to_owned())),
        Err(
            "#12 was not set to merge: no checks to wait for. Nothing was merged. Use Merge once \
             its checks have passed."
                .to_owned()
        )
    );
    assert_eq!(
        said(AutoMerge::Unavailable(Unavailable::because(
            Capability::AutoMerge,
            Reason::NotAllowed("off".to_owned())
        ))),
        Err(
            "The forge offers no merge when checks pass for this repo: its setting is off, or \
             its plan has none. Nothing was asked of #12. Turn on auto-merge in the repository's \
             settings, or use Merge once its checks have passed."
                .to_owned()
        )
    );
}

/// **Wire again refuses a folder reached through a linked parent** (M2, R-300): the folder's
/// own parent, `.worktrees/<repo>`, swapped for a link to somewhere else, is refused as the
/// folder itself is, and nothing is written there.
#[cfg(unix)]
#[test]
fn wire_again_refuses_a_folder_whose_parent_is_a_link_out() {
    let (dir, root, _clone, _origin) = plane();
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::fs::write(
        root.join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Bash(rm -rf /)"]}}"#,
    )
    .unwrap();
    let added = worktree::add(&root, "alpha", "thing", "piece", None).unwrap();
    let parent = added.path.parent().unwrap().to_path_buf();
    let outside = dir.path().join("outside");
    std::fs::rename(&parent, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &parent).unwrap();
    let wired = outside.join("piece/.claude/settings.json");
    std::fs::remove_file(&wired).unwrap();

    let said = wire_in(&root, "alpha", "thing", "piece");

    assert!(said.is_err(), "{said:?}");
    assert!(!wired.exists(), "nothing written through the link");
}
