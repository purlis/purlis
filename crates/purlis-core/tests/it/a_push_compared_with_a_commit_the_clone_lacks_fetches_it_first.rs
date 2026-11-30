// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A push compared with a commit the clone lacks fetches it first** (#8243, ADR 0128 D8.3). The
//! default branch's tip is read from the forge again at the ask and at each press, and main may
//! have moved since the push was read: that commit is fetched with the route's own credential and
//! the push is judged on its real diff. Only a fetch that fails refuses, as a push purlis could not
//! check (never as one that "may change CI files", and without git's own line), and a press that
//! could not check leaves the ask waiting, so pressing again is the retry.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use purlis_core::askoutcome::{Answer, Outcome};
use purlis_core::forge::Kind;
use purlis_core::heldact::{
    Asked, BaseObjects, FetchingTrees, HeldActs, NotDone, PushCheck, Quarantine, Refused,
    Requested, cannot_check_said, check_push_since,
};
use purlis_core::mergehold::HeadSha;

use crate::support::git;
use crate::support::held_acts::{Fake, Rec, Second, base, press, repo, world};

const WORKFLOW: &str = ".github/workflows/ci.yml";

fn write(root: &Path, file: &str, text: &str) {
    let at = root.join(file);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn sha_of(root: &Path, rev: &str) -> HeadSha {
    let out = git(root, &["rev-parse", rev]);
    HeadSha::try_from(String::from_utf8(out.stdout).unwrap().trim()).unwrap()
}

fn commit(root: &Path, message: &str) -> HeadSha {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
    sha_of(root, "HEAD")
}

/// The forge, fetched from by path.
struct LocalForge(PathBuf);

impl BaseObjects for LocalForge {
    fn fetch(&self, into: &Path, base: &HeadSha) -> Result<(), String> {
        git(
            into,
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                &self.0.to_string_lossy(),
                base.as_str(),
            ],
        );
        Ok(())
    }
}

/// A forge that cannot be reached, as git says it.
struct Unreachable;

impl BaseObjects for Unreachable {
    fn fetch(&self, _: &Path, _: &HeadSha) -> Result<(), String> {
        Err(
            "fatal: unable to access 'https://example.test/acme/app.git/': Could not resolve host"
                .to_owned(),
        )
    }
}

/// What `git push` sends: a thin pack of `tip` and what is not in `known`.
fn pack_of(from: &Path, tip: &HeadSha, known: &HeadSha) -> Vec<u8> {
    let mut command = crate::support::unsigned();
    command
        .current_dir(from)
        .args(["pack-objects", "--revs", "--thin", "--stdout", "-q"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = purlis_core::forklock::spawn(&mut command).unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{}\n^{}\n", tip.as_str(), known.as_str()).as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    out.stdout
}

/// The forge's `main` at `read` (a workflow and a README), and the chat's clone of it. The gate
/// read the push against `read`; `main` moves on afterwards.
struct Scene {
    _dir: tempfile::TempDir,
    _parent: tempfile::TempDir,
    forge: PathBuf,
    chat: PathBuf,
    /// main's tip when the push was read.
    read: HeadSha,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let forge = root.join("forge");
    std::fs::create_dir_all(&forge).unwrap();
    git(&forge, &["init", "-q", "-b", "main", "."]);
    git(&forge, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    write(&forge, WORKFLOW, "name: ci\non: push\njobs: {}\n");
    write(&forge, "README.md", "one\n");
    let read = commit(&forge, "main one");
    let chat = root.join("chat");
    git(
        &root,
        &[
            "clone",
            "-q",
            &forge.to_string_lossy(),
            &chat.to_string_lossy(),
        ],
    );
    Scene {
        _dir: dir,
        _parent: tempfile::tempdir().unwrap(),
        forge,
        chat,
        read,
    }
}

impl Scene {
    /// The chat's commit on `parent`, after `edit`.
    fn chat_commits(&self, parent: &str, edit: impl Fn(&Path)) -> HeadSha {
        git(&self.chat, &["checkout", "-q", "-B", "work", parent]);
        edit(&self.chat);
        commit(&self.chat, "chat work")
    }

    /// main moves on, on the forge only: a README change, and, where `ci`, a workflow change.
    fn main_moves_on(&self, ci: bool) -> HeadSha {
        git(&self.forge, &["checkout", "-q", "main"]);
        write(&self.forge, "README.md", "two\n");
        if ci {
            write(
                &self.forge,
                WORKFLOW,
                "name: ci\non: [push, pull_request]\njobs: {}\n",
            );
        }
        commit(&self.forge, "main moves on")
    }

    /// The quarantine the gate read the push of `tip` in, from `base`: `base`'s history and the
    /// chat's pack, and nothing of what main gained since.
    fn quarantine(&self, base: &HeadSha, tip: &HeadSha) -> Arc<Quarantine> {
        let from = LocalForge(self.forge.clone());
        let quarantine = Quarantine::open(self._parent.path(), base, &from).unwrap();
        quarantine
            .take_in(pack_of(&self.chat, tip, base), tip, base)
            .unwrap();
        Arc::new(quarantine)
    }

    fn fetching(&self, quarantine: &Arc<Quarantine>) -> FetchingTrees {
        FetchingTrees::new(quarantine.clone(), Box::new(LocalForge(self.forge.clone())))
    }
}

#[test]
fn a_push_whose_base_the_clone_lacks_is_judged_on_its_real_diff_once_the_base_is_fetched() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = s.chat_commits("main", |chat| write(chat, "src/a.txt", "a\n"));
    let quarantine = s.quarantine(&s.read, &tip);
    let now = s.main_moves_on(false);
    // What the ask and the press compare with: main's tip now, which the quarantine never had.
    assert!(
        matches!(
            check_push_since(Kind::GitHub, None, &quarantine.trees(), &now, None, &tip),
            PushCheck::CannotCheck(_)
        ),
        "the quarantine alone has no {now:?}"
    );
    let checked = check_push_since(
        Kind::GitHub,
        None,
        &s.fetching(&quarantine),
        &now,
        None,
        &tip,
    );
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_push_that_changes_a_workflow_is_still_held_once_the_base_is_fetched() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = s.chat_commits("main", |chat| {
        write(chat, WORKFLOW, "name: ci\non: push\njobs: { x: {} }\n")
    });
    let quarantine = s.quarantine(&s.read, &tip);
    let now = s.main_moves_on(false);
    match check_push_since(
        Kind::GitHub,
        None,
        &s.fetching(&quarantine),
        &now,
        None,
        &tip,
    ) {
        PushCheck::Hold(diff) => {
            assert_eq!(diff.files, vec![WORKFLOW.to_owned()]);
            assert_eq!(diff.against, now);
            assert!(diff.diff.contains("x: {}"), "{}", diff.diff);
        }
        other => panic!("held, got {other:?}"),
    }
}

#[test]
fn a_branch_behind_mains_workflow_change_that_touches_no_ci_file_itself_is_not_held() {
    purlis_core::unsteered!();
    let s = scene();
    // The branch is on the forge already, cut from main before main changed its workflow.
    let old = s.chat_commits("main", |chat| write(chat, "src/a.txt", "a\n"));
    git(&s.chat, &["push", "-q", "origin", "work"]);
    let tip = s.chat_commits("work", |chat| write(chat, "src/b.txt", "b\n"));
    let quarantine = s.quarantine(&old, &tip);
    let now = s.main_moves_on(true);
    let checked = check_push_since(
        Kind::GitHub,
        None,
        &s.fetching(&quarantine),
        &now,
        Some(&old),
        &tip,
    );
    assert!(matches!(checked, PushCheck::NoCiFiles), "{checked:?}");
}

#[test]
fn a_fetch_that_fails_refuses_as_a_push_purlis_could_not_check_without_gits_words() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = s.chat_commits("main", |chat| write(chat, "src/a.txt", "a\n"));
    let quarantine = s.quarantine(&s.read, &tip);
    let now = s.main_moves_on(false);
    let trees = FetchingTrees::new(quarantine, Box::new(Unreachable));
    let PushCheck::CannotCheck(why) =
        check_push_since(Kind::GitHub, None, &trees, &now, None, &tip)
    else {
        panic!("could not check");
    };
    for said in [
        cannot_check_said(&why),
        Refused::CannotCheck(why.clone()).to_string(),
    ] {
        assert!(said.contains("could not check this push"), "{said}");
        assert!(said.contains("push again"), "{said}");
        assert!(said.contains(&now.as_str()[..12]), "{said}");
        assert!(!said.contains("fatal"), "{said}");
        assert!(!said.contains("Could not resolve host"), "{said}");
        assert!(!said.contains("may change CI files"), "{said}");
    }
}

#[test]
fn a_press_that_could_not_check_leaves_the_ask_waiting_and_pressing_again_reads_it_again() {
    purlis_core::unsteered!();
    let s = scene();
    let tip = s.chat_commits("main", |chat| {
        write(chat, WORKFLOW, "name: ci\non: push\njobs: { x: {} }\n")
    });
    let quarantine = s.quarantine(&s.read, &tip);
    let forge = Fake::github();
    forge.with(|f| f.default = Some((base("main"), s.read.clone())));
    let (second, rec, held) = (Second::there(), Rec::acme(), HeldActs::default());
    // What the chat is told of each ending (#7691).
    let told: Arc<Mutex<Vec<Answer>>> = Arc::default();
    let keep = told.clone();
    held.tell_endings_to(Arc::new(move |_, outcome| {
        keep.lock().unwrap().push(outcome.answer);
    }));
    let requested = Requested::CiPush {
        repo: repo("acme/app"),
        branch: base("work"),
        tip: tip.clone(),
    };
    let fetching = s.fetching(&quarantine);
    let Asked::Held { id, .. } = held.ask(
        &world(&forge, &fetching, &second, &rec),
        1,
        true,
        &requested,
        10,
    ) else {
        panic!("held: the push changes a workflow")
    };
    // main moves on before the person presses, and the forge cannot be reached to fetch it.
    let now = s.main_moves_on(false);
    forge.with(|f| f.default = Some((base("main"), now.clone())));
    let unreachable = FetchingTrees::new(quarantine.clone(), Box::new(Unreachable));
    let (_, digest) = held.shown(id).unwrap();
    let pressed = press(
        &held,
        &world(&forge, &unreachable, &second, &rec),
        id,
        &digest,
    );
    let Err(waits @ NotDone::Waits(Refused::CannotCheck(_))) = &pressed else {
        panic!("could not check: {pressed:?}")
    };
    let said = waits.to_string();
    assert!(!said.contains("fatal"), "{said}");
    // Its own words: never that the ask is withdrawn, since it waits (#7691).
    assert!(!said.contains("withdrawn"), "{said}");
    assert!(said.contains("the ask waits: press it again"), "{said}");
    assert!(held.shown(id).is_some(), "the ask waits for a press again");
    assert!(
        told.lock().unwrap().is_empty(),
        "nothing ended, so the chat is told nothing"
    );
    assert!(forge.log().is_empty(), "{:?}", forge.log());
    // Pressed again once the forge answers, the push is read against main now: the branch is
    // behind it, which is the real verdict, and nothing is sent.
    let (_, digest) = held.shown(id).unwrap();
    let pressed = press(&held, &world(&forge, &fetching, &second, &rec), id, &digest);
    let Err(NotDone::Refused(Refused::Behind(named))) = &pressed else {
        panic!("read against main now: {pressed:?}")
    };
    assert_eq!(named, "main");
    assert!(forge.log().is_empty(), "{:?}", forge.log());
    // The ask is withdrawn, and the chat is told its branch is behind main, with the remedy.
    assert!(held.shown(id).is_none());
    let told = told.lock().unwrap();
    assert_eq!(
        told.as_slice(),
        [Answer::Behind {
            base: "main".to_owned()
        }]
    );
    let line = Outcome {
        about: purlis_core::askoutcome::About::HeldAct {
            ask: id,
            act: "CI-file push".to_owned(),
            repo: "acme/app".to_owned(),
            named: "work".to_owned(),
        },
        answer: told[0].clone(),
    }
    .line();
    assert!(
        line.contains("run `purlis worktree update --merge`, then push again"),
        "{line}"
    );
}
