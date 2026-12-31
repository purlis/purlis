// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One reading of a folder** (F1.1, #8143, design §2.1): `finished::read` reads a folder's
//! commits and everything else that keeps it at once, its own git state among them, and git's
//! lock on its registration keeps it from every cleanup that reads the finished test.
//!
//! A real clone, folders cut as the terminal and a dispatch cut them, and the forge a stub.

use crate::support;

use std::path::Path;

use purlis_core::dispatchplace::{self, Tidied, Tree};
use purlis_core::finished::{self, Ask, Commits, Forge, NotFinished, Request};
use purlis_core::piececmd;
use purlis_core::pieces::Who;
use purlis_core::prune;
use purlis_core::reposmodel::{self, Facts, FolderState};
use purlis_core::sweep::{Counting, Folder, Kept, Mode, Scope};
use purlis_core::worktree::{self, git::Isolated};

use support::folders::{spoken, task_folder};
use support::git;

/// A fixed time: nothing here reads the clock.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_764_000_000).unwrap()
}

/// A plain folder `name`, cut from the clone's HEAD as the terminal cuts one.
fn plain(f: &support::Fixture, name: &str) -> std::path::PathBuf {
    let code = piececmd::add(
        &f.plane,
        &f.ws,
        &f.repo,
        name,
        None,
        Some(piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        at(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "{name} was not cut");
    f.workspace().join(".worktrees").join(&f.repo).join(name)
}

fn sha(dir: &Path, rev: &str) -> String {
    String::from_utf8(git(dir, &["rev-parse", rev]).stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// `piece`'s reading under `ask`, the forge answering `forge`.
fn read(
    f: &support::Fixture,
    piece: &str,
    forge: &(dyn Fn(&str, &str) -> Request + Sync),
    ask: Ask,
) -> finished::Read {
    let listed = worktree::list(&f.plane, &f.ws, &f.repo).map_err(|why| why.to_string());
    finished::read(
        &f.plane,
        &f.ws,
        &f.repo,
        piece,
        listed.as_deref().map_err(String::as_str),
        Forge::asking(forge),
        ask,
    )
}

#[test]
fn a_dirty_folder_whose_request_merged_reads_its_commits_and_its_uncommitted_files() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tree = plain(&f, "merged");
    f.commit(&tree, "only-here");
    let head = sha(&tree, "HEAD");
    std::fs::write(tree.join("README.md"), "changed\n").unwrap();
    let forge = move |_: &str, branch: &str| {
        if branch == "merged" {
            Request::Merged {
                number: 41,
                head: head.clone(),
                head_ref: "refs/pull/41/head".to_owned(),
                base: Some("main".to_owned()),
            }
        } else {
            Request::None
        }
    };

    let always = read(&f, "merged", &forge, Ask::Always);

    assert_eq!(always.commits, Ok(Commits::InMergedRequest(41)));
    assert_eq!(
        always.others,
        [NotFinished::Uncommitted(vec!["README.md".to_owned()])]
    );
    // Where nothing else keeps it the forge is asked; here something does, so it is not, and
    // the fold is today's answer (`own`).
    let unasked = read(&f, "merged", &forge, Ask::WhenNothingElseKeeps);
    assert_eq!(unasked.commits, Err(NotFinished::Ahead));
    assert_eq!(
        unasked.folded(),
        Err(NotFinished::Several(vec![
            NotFinished::Uncommitted(vec!["README.md".to_owned()]),
            NotFinished::Ahead,
        ]))
    );
}

/// Gives the folder at `tree` git state of its own, by `kind`.
fn own_state(tree: &Path, kind: &str) {
    match kind {
        "settings" => {
            let admin =
                String::from_utf8(git(tree, &["rev-parse", "--absolute-git-dir"]).stdout).unwrap();
            std::fs::write(
                Path::new(admin.trim()).join("config.worktree"),
                "[mine]\n\tkept = yes\n",
            )
            .unwrap();
        }
        namespace => {
            git(tree, &["update-ref", &format!("{namespace}mine"), "HEAD"]);
        }
    }
}

#[test]
fn a_folder_with_its_own_git_state_is_kept_by_tidy_remove_and_prune() {
    purlis_core::unsteered!();
    for (kind, said) in [
        ("refs/worktree/", "refs/worktree/mine"),
        ("refs/bisect/", "refs/bisect/mine"),
        ("refs/rewritten/", "refs/rewritten/mine"),
        ("settings", "config.worktree"),
    ] {
        let f = support::plane_with_clone("api");
        let cut = task_folder(&f, "ended task", true);
        own_state(&cut.path, kind);
        let none = |_: &str, _: &str| Request::None;

        let reading = read(&f, &cut.piece, &none, Ask::Always);
        assert_eq!(reading.commits, Ok(Commits::OnBase), "{kind}");
        assert!(
            reading
                .others
                .iter()
                .any(|not| matches!(not, NotFinished::OwnState(held) if held.iter().any(|h| h.contains(said)))),
            "{kind}: {:?}",
            reading.others
        );
        assert!(
            matches!(
                finished::own(
                    &f.plane,
                    &f.ws,
                    &f.repo,
                    &cut.piece,
                    worktree::list(&f.plane, &f.ws, &f.repo)
                        .map_err(|why| why.to_string())
                        .as_deref()
                        .map_err(String::as_str),
                    Forge::none(),
                ),
                Err(NotFinished::OwnState(_))
            ),
            "{kind}: own keeps it too"
        );

        // The tidy a close or an open runs.
        let tree = Tree {
            workspace: cut.workspace.clone(),
            repo: cut.repo.clone(),
            piece: cut.piece.clone(),
            branch: Some(cut.branch.clone()),
            there_before: false,
        };
        assert_eq!(
            dispatchplace::tidy(
                &f.plane,
                &tree,
                &Isolated::default(),
                finished::Forges::none()
            ),
            Tidied::Kept,
            "{kind}"
        );
        assert!(cut.path.is_dir(), "{kind}: the tidy left it");

        // The person's Remove, not forced.
        let code = piececmd::remove(
            &f.plane,
            &f.ws,
            &f.repo,
            &cut.piece,
            false,
            true,
            Forge::none(),
            &mut |_| {},
        );
        assert_eq!(code, 1, "{kind}");
        assert!(cut.path.is_dir(), "{kind}: Remove left it");

        // prune, for real.
        let mut lines = Vec::new();
        prune::prune(
            &prune::Asked {
                ws: &f.ws,
                repo: None,
                dry_run: false,
                keep_branches: false,
                no_wait: false,
                forge: Forge::none(),
                open: &purlis_core::prune::by_a_terminal,
                records: &purlis_core::sweep::Memory::new().unwrap(),
            },
            &prune::Asker {
                who: &Who::here(None, None, None),
                live: None,
                brokered: false,
                stands_in: None,
            },
            &f.plane,
            at(),
            &mut |line| lines.push(spoken(&line)),
        );
        let lines = lines.join("\n");
        assert!(cut.path.is_dir(), "{kind}: prune left it\n{lines}");
        assert!(
            lines.contains(&format!(
                "Kept api · {}: it has git state of its own",
                cut.piece
            )),
            "{kind}: prune says why\n{lines}"
        );
    }
}

#[test]
fn a_locked_folder_is_never_finished() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tree = plain(&f, "locked");
    git(
        &f.clone,
        &[
            "worktree",
            "lock",
            "--reason",
            "on a stick",
            tree.to_str().unwrap(),
        ],
    );
    let records = Counting::default();

    let (swept, _) = crate::sweep::swept(
        &f.plane,
        Scope::Every {
            ws: vec![f.ws.clone()],
        },
        Mode::Propose,
        &records,
    );

    let locked = Folder {
        ws: f.ws.clone(),
        repo: f.repo.clone(),
        piece: "locked".to_owned(),
    };
    assert!(
        swept.proposed.iter().all(|(folder, _)| *folder != locked),
        "{swept:?}"
    );
    let kept: Vec<&Kept> = swept
        .kept
        .iter()
        .filter(|(folder, _)| *folder == locked)
        .map(|(_, why)| why)
        .collect();
    // Kept with the reason git holds (C45).
    assert_eq!(kept, [&Kept::Locked(Some("on a stick".to_owned()))]);
    let facts = Facts {
        reading: Some(reposmodel::Reading::from(Err(Kept::Locked(None)))),
        ..Facts::default()
    };
    assert_eq!(reposmodel::state(&facts), FolderState::Unfinished);
    assert!(tree.is_dir());
}
