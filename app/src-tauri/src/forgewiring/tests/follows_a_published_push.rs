// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The chat's branch follows the CI-file push the person approved** (#8273, #8305, #8306,
//! #8309). The press publishes one commit on the base with the tip's tree, never the tip: the
//! chat's branch is brought to it, and the chat recorded as owning the branch there, only where
//! its tree is the tip's.

use std::path::Path;

use purlis_core::forge::createdbranches::{self, Via};
use purlis_core::forge::proxy::AllowedRepo;

use super::*;

const PROJECT: &str = "project-1";

/// The forge, the chat's clone with a branch folder on `task`, and the push the person approved.
struct Approved {
    _dir: tempfile::TempDir,
    forge: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
    /// The branch's tip on the forge: what the push was made on.
    base: HeadSha,
    /// The tip the chat pushed, which changes the workflow.
    tip: HeadSha,
    quarantine: Quarantine,
    _parent: tempfile::TempDir,
}

fn approved() -> Approved {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let forge = root.join("forge");
    std::fs::create_dir_all(&forge).unwrap();
    git_in(&forge, &["init", "-q", "-b", "main", "."]).unwrap();
    commit_with(&forge, &[(CI, b"v1\n"), ("README", b"one\n")], "m0");
    git_in(&forge, &["checkout", "-q", "-b", "task"]).unwrap();
    let base = commit_with(&forge, &[("a.txt", b"a\n")], "t0");
    git_in(&forge, &["checkout", "-q", "main"]).unwrap();
    let clone = root.join("clone");
    git_in(
        &root,
        &[
            "-c",
            "protocol.file.allow=always",
            "clone",
            "-q",
            &forge.to_string_lossy(),
            "clone",
        ],
    )
    .unwrap();
    let folder = root.join("folder");
    git_in(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "task",
            &folder.to_string_lossy(),
            "origin/task",
        ],
    )
    .unwrap();
    let tip = commit_with(
        &folder,
        &[(CI, b"v2\n"), ("b.txt", b"b\n")],
        "the CI change",
    );
    let parent = tempfile::tempdir().unwrap();
    let quarantine = Quarantine::open(parent.path(), &base, &LocalForge(forge.clone())).unwrap();
    quarantine
        .take_in(thin_pack(&folder, &tip, &[&base]), &tip, &base)
        .unwrap();
    Approved {
        _dir: dir,
        forge,
        clone,
        folder,
        base,
        tip,
        quarantine,
        _parent: parent,
    }
}

impl Approved {
    /// **What the forge's API makes of the push**: one commit on the base with `tree`'s files,
    /// put on the forge's `task`, as the press does. Its id is not the tip's.
    fn published_with(&self, tree_of: &str) -> HeadSha {
        git_in(
            &self.clone,
            &[
                "-c",
                "protocol.file.allow=always",
                "push",
                "-q",
                "origin",
                &format!("{}:refs/heads/objects", self.tip.as_str()),
            ],
        )
        .unwrap();
        let tree = git_in(&self.forge, &["rev-parse", &format!("{tree_of}^{{tree}}")]).unwrap();
        let tree = String::from_utf8(tree).unwrap();
        let made = git_in(
            &self.forge,
            &[
                "commit-tree",
                tree.trim(),
                "-p",
                self.base.as_str(),
                "-m",
                // A message of the forge's own, so the commit it makes is never the tip itself,
                // even where both are made in the same second with the same identity (as on CI).
                "the CI change, as the forge made it",
            ],
        )
        .unwrap();
        let made = HeadSha::try_from(String::from_utf8(made).unwrap().trim()).unwrap();
        git_in(
            &self.forge,
            &["update-ref", "refs/heads/task", made.as_str()],
        )
        .unwrap();
        assert_ne!(made, self.tip);
        made
    }

    /// The forge's commit with the tip's own files.
    fn published(&self) -> HeadSha {
        self.published_with(self.tip.as_str())
    }

    fn at(&self, dir: &Path, rev: &str) -> String {
        String::from_utf8(git_in(dir, &["rev-parse", rev]).unwrap())
            .unwrap()
            .trim()
            .to_owned()
    }

    /// The chat's route as the app makes it: its confirmed push of a branch is recorded in the
    /// app's own record under `config_root`, as `forgeroute`'s `record_created` writes it.
    fn pusher(&self, config_root: &Path, chat: &str) -> Pusher {
        let root = config_root.to_path_buf();
        let as_chat = chat.to_owned();
        let proxy = ForgeProxy::new(Box::new(NoCredentials), Box::new(NoObjects)).with_created(
            Box::new(move |created| {
                createdbranches::record_via(&root, PROJECT, &as_chat, created, Some(Via::Route))
                    .unwrap();
            }),
        );
        let run = ChatId::new("chat");
        let repo = AllowedRepo::new(
            purlis_core::forge::proxy::Kind::GitHub,
            "github.com",
            443,
            "acme/app",
            "main",
        )
        .unwrap();
        let _sentinel = proxy.enrol(&run, vec![repo]);
        Pusher {
            proxy: Arc::new(proxy),
            run,
            clone: self.clone.clone(),
            created: CreatedBranch {
                host: "github.com".to_owned(),
                repo: "acme/app".to_owned(),
                repo_id: Some(42),
                branch: "task".to_owned(),
                tip: self.tip.as_str().to_owned(),
                fast_forward_only: false,
            },
        }
    }

    /// The person's press published `published`: the app follows it.
    fn follow(&self, pusher: &Pusher, published: &HeadSha) -> String {
        follow_held_push(
            &self.quarantine,
            pusher,
            &LocalForge(self.forge.clone()),
            &Base::try_from("task").unwrap(),
            &self.tip,
            published,
        )
    }

    /// The tip `chat` may move `task` from by the app's record, the chat that dispatched it
    /// following its ended task's branch up.
    fn owned_by(&self, config_root: &Path, chat: &str) -> Option<createdbranches::OwnedTip> {
        createdbranches::owned_tip_for(
            config_root,
            PROJECT,
            chat,
            "github.com",
            42,
            "task",
            &|_| true,
        )
    }
}

/// The lane made `task` through its route, at the base: its record before the held push.
fn made_by_the_lane(config_root: &Path, base: &HeadSha) {
    createdbranches::record_via(
        config_root,
        PROJECT,
        "lane",
        &[CreatedBranch {
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: Some(42),
            branch: "task".to_owned(),
            tip: base.as_str().to_owned(),
            fast_forward_only: false,
        }],
        Some(Via::Route),
    )
    .unwrap();
}

#[test]
fn after_an_approved_push_publishes_a_rewrite_the_chats_next_commit_pushes_as_a_fast_forward() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    let published = scene.published();
    // Work the chat has not committed stays as it is.
    std::fs::write(scene.folder.join("wip.txt"), "not yet\n").unwrap();

    let said = scene.follow(&scene.pusher(home.path(), "lane"), &published);

    assert!(said.contains("is at"), "{said}");
    assert_eq!(scene.at(&scene.folder, "HEAD"), published.as_str());
    let status =
        String::from_utf8(git_in(&scene.folder, &["status", "--porcelain"]).unwrap()).unwrap();
    assert_eq!(
        status.trim(),
        "?? wip.txt",
        "only the chat's own work is open"
    );
    // The chat's route lets its next push go from the published commit.
    let owned = scene.owned_by(home.path(), "lane").expect("the lane's");
    assert_eq!(owned.tip, published.as_str());
    // The chat's next ordinary commit, and a push of it that is no force push.
    let next = commit_with(&scene.folder, &[("c.txt", b"c\n")], "a review fix");
    git_in(
        &scene.folder,
        &[
            "-c",
            "protocol.file.allow=always",
            "push",
            "-q",
            "origin",
            "task",
        ],
    )
    .expect("a fast-forward of the forge's branch");
    assert_eq!(scene.at(&scene.forge, "task"), next.as_str());
    assert_eq!(scene.at(&scene.forge, "task~1"), published.as_str());
}

#[test]
fn a_published_commit_whose_files_are_not_the_approved_tips_is_never_followed_or_recorded() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    // The forge's commit holds the base's files, not the ones the person approved.
    let published = scene.published_with(scene.base.as_str());

    let said = scene.follow(&scene.pusher(home.path(), "lane"), &published);

    assert_eq!(scene.at(&scene.folder, "HEAD"), scene.tip.as_str());
    assert_eq!(
        scene.at(&scene.clone, "refs/heads/task"),
        scene.tip.as_str()
    );
    let owned = scene.owned_by(home.path(), "lane").expect("the lane's");
    assert_eq!(owned.tip, scene.base.as_str(), "nothing recorded at it");
    assert!(said.contains("did not bring"), "{said}");
}

#[test]
fn a_published_commit_that_is_not_the_push_held_for_this_chat_is_not_followed() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    let published = scene.published();
    let mut pusher = scene.pusher(home.path(), "lane");
    pusher.created.tip = scene.base.as_str().to_owned();

    let said = scene.follow(&pusher, &published);

    assert!(said.contains("did not bring"), "{said}");
    assert_eq!(scene.at(&scene.folder, "HEAD"), scene.tip.as_str());
}

#[test]
fn a_branch_the_chat_moved_since_it_asked_is_left_where_it_is() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    let published = scene.published();
    let later = commit_with(&scene.folder, &[("d.txt", b"d\n")], "after the ask");

    let said = scene.follow(&scene.pusher(home.path(), "lane"), &published);

    assert!(said.contains("did not move"), "{said}");
    assert_eq!(scene.at(&scene.folder, "HEAD"), later.as_str());
}

#[test]
fn the_steward_that_dispatched_the_lane_may_update_its_pull_request_after_the_persons_push() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    let published = scene.published();

    scene.follow(&scene.pusher(home.path(), "lane"), &published);

    // Update-branch writes to the pull request's head only where the chat holds a tip there
    // that is the head now, by a route push (ADR 0128, amended 2026-11-24): the head is the
    // published commit, and the steward follows its ended task's branch up.
    let steward = scene
        .owned_by(home.path(), "steward")
        .expect("the lane's, by lineage");
    assert_eq!(steward.tip, published.as_str());
    assert!(
        !steward.fast_forward_only,
        "a route push, which update-branch may move"
    );
}

/// #10487: a chat on a pool's runner has its branch there, not in this machine's clone. The
/// published commit is still recorded as the chat's own tip, so its next push goes from it, and
/// the chat is told what brings its branch there.
#[test]
fn a_runner_chats_published_push_is_recorded_as_its_own_though_its_branch_is_not_here() {
    let scene = approved();
    let home = tempfile::tempdir().unwrap();
    made_by_the_lane(home.path(), &scene.base);
    let published = scene.published();
    git_in(
        &scene.clone,
        &[
            "worktree",
            "remove",
            "--force",
            &scene.folder.to_string_lossy(),
        ],
    )
    .unwrap();
    git_in(&scene.clone, &["branch", "-q", "-D", "task"]).unwrap();

    let said = scene.follow(&scene.pusher(home.path(), "lane"), &published);

    let owned = scene.owned_by(home.path(), "lane").expect("the lane's");
    assert_eq!(owned.tip, published.as_str());
    assert!(said.contains("next `purlis worktree push`"), "{said}");
    assert!(
        git_in(
            &scene.clone,
            &["rev-parse", "--verify", "-q", "refs/heads/task"]
        )
        .is_err(),
        "no branch is made here"
    );
}
