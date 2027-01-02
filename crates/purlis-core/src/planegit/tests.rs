// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter save`, against local repositories and a local bare remote.
//!
//! **Nothing here reaches a network.** The one remote these tests push to is a bare repository
//! in the test's own temporary directory, reached through an `url.<file>.insteadOf` rewrite in
//! the pushing repo's LOCAL config — which is read for a `push` (unlike a `clone`, whose config
//! search skips the local file). So the URL charter builds, the containment of it, the
//! credential rule and the protected-branch path are all exercised against the real `git push`,
//! and a forge is never asked for anything.

use std::path::{Path, PathBuf};

use super::*;
use crate::repocmd::Say;

mod soak;
pub(in crate::planegit) mod twoclones;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    /// A plane that is a git repository with one commit, an identity of its own, and no remote.
    fn plane() -> Fixture {
        let dir = tempfile::tempdir().expect("a temp dir");
        // Under the temp directory rather than AT it, so `root.parent()` is this test's own
        // scratch and a worktree or a bare remote beside the plane cannot land in /tmp.
        let root = dir
            .path()
            .canonicalize()
            .expect("a real path")
            .join("plane");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("charter.toml"), "[plane]\nname = \"fixture\"\n").unwrap();
        // What `charter init` writes: the plane's own machine-local state is not committed.
        std::fs::write(root.join(".gitignore"), ".charter/\n").unwrap();
        run(&root, &["init", "-q", "-b", "main", "."]);
        // In the repo's own config, never the machine's: CI runners have no git identity. The
        // repo is made through `testgit`, so a developer's global `commit.gpgsign = true` is
        // not asked for here (charter-app#191); the test that proves `save` never runs a
        // signer turns signing on in the repo itself.
        run(&root, &["config", "user.name", "Fixture"]);
        run(&root, &["config", "user.email", "fixture@example.invalid"]);
        std::fs::create_dir_all(root.join("personas/steward/memory")).unwrap();
        std::fs::write(root.join("README.md"), "one\n").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "one"]);
        Fixture { _dir: dir, root }
    }

    /// A bare repository standing in for the forge.
    ///
    /// **`origin` is the SSH form, and the rewrite is keyed on the HTTPS one.** That ordering
    /// is what makes a local stand-in possible at all: `git remote get-url` APPLIES
    /// `url.<base>.insteadOf`, so a rule keyed on the URL charter reads would hand it a
    /// `file://` origin, charter would answer "that is on no forge I know", and nothing would
    /// be pushed — the test would pass by never testing. Keyed on the HTTPS prefix instead,
    /// `get-url` returns the SSH URL untouched, charter rewrites it to HTTPS itself (golden
    /// rule 0's own rule), and git maps THAT onto the bare repository. Measured both ways.
    fn with_a_remote(&self) -> PathBuf {
        self.with_a_remote_on("github.com")
    }

    /// [`Fixture::with_a_remote`], with `origin` on `host`.
    fn with_a_remote_on(&self, host: &str) -> PathBuf {
        let bare = self.root.parent().unwrap().join("forge/acme/plane.git");
        std::fs::create_dir_all(&bare).unwrap();
        run(&bare, &["init", "-q", "--bare", "-b", "main", "."]);
        run(
            &self.root,
            &[
                "remote",
                "add",
                "origin",
                &format!("git@{host}:acme/plane.git"),
            ],
        );
        let base = format!("file://{}/", bare.parent().unwrap().display());
        run(
            &self.root,
            &[
                "config",
                &format!("url.{base}.insteadOf"),
                &format!("https://{host}/acme/"),
            ],
        );
        bare
    }

    /// [`Fixture::with_a_remote`], with this plane's commit on it and then somebody else's
    /// commit on top — so the next save's push is refused and it has to rebase.
    fn with_a_remote_that_moved(&self) -> PathBuf {
        let bare = self.with_a_remote();
        run(
            &self.root,
            &[
                "push",
                "-q",
                &bare.display().to_string(),
                "HEAD:refs/heads/main",
            ],
        );
        let theirs = self.root.parent().unwrap().join("theirs");
        run(
            self.root.parent().unwrap(),
            &[
                "clone",
                "-q",
                &bare.display().to_string(),
                &theirs.display().to_string(),
            ],
        );
        // The clone's own identity, as the plane's: CI runners have none of their own.
        run(&theirs, &["config", "user.name", "Other"]);
        run(&theirs, &["config", "user.email", "other@example.invalid"]);
        std::fs::write(theirs.join("theirs.md"), "theirs").unwrap();
        run(&theirs, &["add", "-A"]);
        run(&theirs, &["commit", "-q", "-m", "theirs"]);
        run(&theirs, &["push", "-q", "origin", "main"]);
        bare
    }

    fn save(&self, request: Request) -> (u8, String) {
        let mut said = String::new();
        let mut say = |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        };
        let code = super::save(&request, &mut say);
        (code, said)
    }

    fn just_save(&self) -> (u8, String) {
        self.save(Request {
            root: &self.root,
            message: Some("a save"),
            sign: false,
            no_push: false,
            cwd: &self.root,
            provenance: None,
            for_a_chat: false,
        })
    }

    fn head_subject(&self) -> String {
        run(&self.root, &["log", "-1", "--format=%s"]).trim().into()
    }

    fn commits(&self) -> usize {
        run(&self.root, &["rev-list", "--count", "HEAD"])
            .trim()
            .parse()
            .unwrap_or(0)
    }
}

/// git, for a test's own setup — not through the module under test.
fn run(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out
}

fn ask(dir: &Path, args: &[&str]) -> String {
    crate::testgit::run(dir, args).out
}

// --------------------------------------------------------------------------------------- //
// what `save` stages                                                                        //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_bare_separator_bounds_nothing_and_a_named_path_bounds_everything() {
    // Measured against git: `add` and `add --` stage nothing, `add -A`, `add -A --` and
    // `add -u` stage the whole tree, and `add -- . u.txt` stages it too.
    for wide in [
        &["add", "-A"][..],
        &["add", "--all"],
        &["add", "-u"],
        &["add", "--update"],
        &["add", "--no-ignore-removal"],
        &["add", "-A", "--"],
        &["add", "."],
        &["add", "--", "."],
        &["add", "--", ":/"],
        &["add", "--", "workspaces/x", "."],
    ] {
        assert!(stages_the_whole_tree(wide), "{wide:?}");
    }
    for scoped in [
        &["add"][..],
        &["add", "--"],
        &["add", "--", "personas/steward/memory/x.md"],
        &["add", "-A", "--", "workspaces/x", ".gitignore"],
        // A file really can be called `-A`, and past `--` git stages that file.
        &["add", "--", "-A"],
    ] {
        assert!(!stages_the_whole_tree(scoped), "{scoped:?}");
    }
}

#[test]
fn what_is_about_to_be_committed_is_broken_down_by_directory_before_it_is() {
    let fixture = Fixture::plane();
    for (path, text) in [
        ("personas/steward/memory/a.md", "a"),
        ("personas/steward/memory/b.md", "b"),
        ("personas/_shared/memory/c.md", "c"),
        // The `uv.lock` of the 2026-09-12 incident: a project file at the plane root that a
        // count of "3 file(s)" would never have surfaced.
        ("uv.lock", "lock"),
    ] {
        let file = fixture.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("a save"),
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("4 files across 3 directories"), "{said}");
    assert!(said.contains("2  personas/steward/memory"), "{said}");
    assert!(said.contains("1  personas/_shared/memory"), "{said}");
    assert!(said.contains("1  (the plane root)"), "{said}");
    // And it is said BEFORE the commit line, which is the whole point: a breakdown printed
    // after the fact is a receipt, not a check.
    let breakdown = said.find("(the plane root)").expect("the breakdown");
    let committed = said.find("Committed ").expect("the commit line");
    assert!(breakdown < committed, "{said}");
}

#[test]
fn a_save_never_commits_a_levels_local_skills_even_where_nothing_ignores_them() {
    // ADR 0099 §1, #2767: `skills.local/` is this machine's own. This plane's `.gitignore` has
    // no line for it, as an older plane's does not, and the save still leaves it out.
    let fixture = Fixture::plane();
    let stages = save_stages();
    assert!(
        stages_the_whole_tree(&stages.iter().map(String::as_str).collect::<Vec<_>>()),
        "the save is still a whole-tree stage"
    );
    for path in [
        "skills/shared/SKILL.md",
        "skills.local/mine/SKILL.md",
        "workspaces/alpha/skills.local/notes/SKILL.md",
        // A persona's local skills too (SK-32, #3124).
        "personas/reviewer/skills.local/scratch/SKILL.md",
        "personas/reviewer/skills/shared/SKILL.md",
    ] {
        let file = fixture.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "---\nname: x\ndescription: y\n---\n").unwrap();
    }
    assert!(
        !changed_paths(&fixture.root)
            .unwrap()
            .iter()
            .any(|path| path.contains("skills.local")),
        "the standing does not count them as unsaved either"
    );

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("a save"),
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    let tree = run(&fixture.root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(tree.contains("skills/shared/SKILL.md"), "{tree}");
    assert!(
        tree.contains("personas/reviewer/skills/shared/SKILL.md"),
        "{tree}"
    );
    assert!(!tree.contains("skills.local"), "{tree}");
}

#[test]
fn a_save_of_named_paths_never_names_a_personas_local_skill() {
    // SK-32 (#3124): a skill change that names a persona's local folder leaves it out.
    assert!(kept_out("personas/reviewer/skills.local/scratch"));
    assert!(kept_out("personas/reviewer/skills.local"));
    assert!(!kept_out("personas/reviewer/skills/scratch"));
    assert!(kept_out("workspaces/ops/skills.local/x"));
    assert!(kept_out("skills.local.lock"));
    assert!(
        never_staged()
            .iter()
            .any(|spec| spec == ":(exclude,glob)personas/*/skills.local/**")
    );
}

/// SK-9 (#2772): `git add -A` with an exclude pathspec leaves an untracked file named beside it
/// unstaged, so a save of named paths passes the excludes only where a named folder could hold
/// what they keep out. A new file named alone, a new file named beside a changed one, and a new
/// file named beside a new folder, are each committed whole; a path inside what is never staged
/// is never named.
#[test]
fn a_save_of_named_paths_commits_each_new_file_it_names() {
    let fixture = Fixture::plane();
    let root = &fixture.root;
    std::fs::write(
        root.join("charter.toml"),
        "[plane]\nname = \"fixture\"\nmode = \"commit\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("skills/deploy")).unwrap();
    std::fs::write(root.join("skills/deploy/SKILL.md"), "one\n").unwrap();
    run(root, &["add", "-A"]);
    run(root, &["commit", "-q", "-m", "base"]);

    std::fs::write(root.join("skills/deploy/SKILL.md"), "two\n").unwrap();
    std::fs::write(root.join("skills/deploy/check.sh"), "check\n").unwrap();
    std::fs::write(root.join("skills/deploy/notes.md"), "mine\n").unwrap();
    std::fs::create_dir_all(root.join("skills/triage/scripts")).unwrap();
    std::fs::write(root.join("skills/triage/SKILL.md"), "new\n").unwrap();
    std::fs::write(root.join("skills/triage/scripts/sort.sh"), "sort\n").unwrap();
    std::fs::create_dir_all(root.join("skills.local/mine")).unwrap();
    std::fs::write(root.join("skills.local/mine/SKILL.md"), "mine\n").unwrap();
    let paths: Vec<String> = [
        "skills/deploy/SKILL.md",
        "skills/deploy/check.sh",
        "skills/triage",
        "skills.local/mine/SKILL.md",
    ]
    .iter()
    .map(|one| (*one).to_owned())
    .collect();
    let mut said = String::new();
    let code = save_paths(
        &Request {
            root,
            message: Some("named"),
            sign: false,
            no_push: true,
            cwd: root,
            provenance: None,
            for_a_chat: false,
        },
        Trigger::Skill(crate::skills::verbs::By::Window),
        &paths,
        &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        },
    );
    assert_eq!(code, 0, "{said}");
    let mut committed: Vec<String> = run(
        root,
        &["show", "--no-renames", "--name-only", "--format=", "HEAD"],
    )
    .lines()
    .filter(|line| !line.is_empty())
    .map(str::to_owned)
    .collect();
    committed.sort();
    assert_eq!(
        committed,
        [
            "skills/deploy/SKILL.md",
            "skills/deploy/check.sh",
            "skills/triage/SKILL.md",
            "skills/triage/scripts/sort.sh",
        ],
        "{said}"
    );
    assert!(ask(root, &["status", "--porcelain"]).contains("skills/deploy/notes.md"));
}

// --------------------------------------------------------------------------------------- //
// the two trees `save` refuses to commit                                                    //
// --------------------------------------------------------------------------------------- //

#[test]
fn an_unbounded_stage_from_a_linked_worktree_of_the_plane_is_refused() {
    let fixture = Fixture::plane();
    let worktree = fixture.root.parent().unwrap().join("wt");
    run(
        &fixture.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            &worktree.display().to_string(),
        ],
    );
    std::fs::write(fixture.root.join("mid-edit.md"), "the operator's").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("the agent's"),
        sign: false,
        no_push: true,
        cwd: &worktree,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("a linked worktree of it"), "{said}");
    assert!(said.contains("PURLIS_ROOT="), "it names the override");
    // Nothing was staged: a refusal that has already run `git add -A` has done the damage and
    // merely declined to name it.
    assert_eq!(fixture.head_subject(), "one");
    assert!(
        ask(&fixture.root, &["diff", "--cached", "--name-only"])
            .trim()
            .is_empty(),
        "the refusal came before the add"
    );
}

#[test]
fn a_scoped_stage_from_a_linked_worktree_is_still_allowed() {
    // Reactive memory, the dispatch tally and the version pin all name plane-state files from
    // a worktree. Refusing those would stop every agent working in a worktree from recording
    // memory — a larger harm than the one the refusal above prevents.
    let fixture = Fixture::plane();
    let worktree = fixture.root.parent().unwrap().join("wt");
    run(
        &fixture.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            &worktree.display().to_string(),
        ],
    );
    std::fs::write(fixture.root.join("personas/steward/memory/m.md"), "m").unwrap();

    let mut said = String::new();
    let mut say = |line: Say| said.push_str(&format!("{line}\n"));
    let code = super::commit_push(
        &Request {
            root: &fixture.root,
            message: Some("a memory"),
            sign: false,
            no_push: true,
            cwd: &worktree,
            provenance: None,
            for_a_chat: false,
        },
        &crate::planesave::Settings::read(&fixture.root).plane,
        super::Staging::Add(&["add", "--", "personas/steward/memory/m.md"]),
        Trigger::Cli,
        super::Pulls::No,
        &mut Attempt::default(),
        &mut say,
    );

    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "a memory");
}

#[test]
fn an_unbounded_stage_from_a_plane_nested_in_the_workspaces_is_refused() {
    let outer = Fixture::plane();
    let inner = outer.root.join("workspaces/ide/charter");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("charter.toml"), "[plane]\nname = \"inner\"\n").unwrap();
    run(&inner, &["init", "-q", "-b", "main", "."]);
    std::fs::write(outer.root.join("mid-edit.md"), "the operator's").unwrap();

    let (code, said) = outer.save(Request {
        root: &outer.root,
        message: Some("the agent's"),
        sign: false,
        no_push: true,
        cwd: &inner,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("a control plane of its own"), "{said}");
    assert_eq!(outer.head_subject(), "one");
}

#[test]
fn standing_in_the_plane_being_committed_is_never_one_of_those_two() {
    // The `$CHARTER_ROOT=<the clone>` hatch the refusals themselves print as the remedy: with
    // the plane being committed set to the one the caller stands in, both detectors must
    // answer `None`, or the advice would be a lie.
    let outer = Fixture::plane();
    let inner = outer.root.join("workspaces/ide/charter");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("charter.toml"), "[plane]\nname = \"inner\"\n").unwrap();

    assert_eq!(nested_plane_in(&inner, &inner), None);
    assert_eq!(tree_of(&outer.root, &outer.root), None);
    assert_eq!(nested_plane_in(&outer.root, &outer.root), None);
}

// --------------------------------------------------------------------------------------- //
// the third answer                                                                          //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_held_index_lock_is_a_refusal_and_the_word_clean_never_appears() {
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("work.md"), "thirteen modified files").unwrap();
    std::fs::write(fixture.root.join(".git/index.lock"), "").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("Refusing to save"), "{said}");
    assert!(said.contains("index.lock"), "it names the lock: {said}");
    assert!(said.contains("who holds it:"), "ps before rm: {said}");
    // The whole defect was a sentence containing this word.
    assert!(!said.to_lowercase().contains("clean"), "{said}");
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

#[test]
fn a_clean_tree_says_there_is_nothing_to_save_and_commits_nothing() {
    let fixture = Fixture::plane();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Nothing to save"), "{said}");
    assert_eq!(fixture.commits(), 1);
}

/// FR-24, #826: a commit changes the committed tree, so a project this purlis may not write is
/// not saved by anyone, the auto-save a chat's end pokes included.
#[test]
fn a_project_this_purlis_may_not_write_is_not_saved() {
    let fixture = Fixture::plane();
    std::fs::write(
        fixture.root.join("charter.toml"),
        "schema = 2\nrequires = [{ feature = \"from-the-future\", since = \"9.0.0\" }]\n",
    )
    .unwrap();
    std::fs::write(fixture.root.join("notes.md"), "a chat's edit\n").unwrap();
    let status = ask(&fixture.root, &["status", "--porcelain"]);

    for trigger in [Trigger::SessionEnd, Trigger::Quiet, Trigger::Manual] {
        let mut said = String::new();
        let code = save_as(
            &Request {
                root: &fixture.root,
                message: None,
                sign: false,
                no_push: true,
                cwd: &fixture.root,
                provenance: None,
                for_a_chat: false,
            },
            trigger,
            &mut |line: Say| said.push_str(&format!("{line}\n")),
        );
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("nothing was written"), "{said}");
        assert!(said.contains("from-the-future"), "{said}");
        let line = journal(&fixture.root).pop().expect("a journal line");
        assert_eq!(line["outcome"], "blocked", "{line}");
    }
    assert_eq!(fixture.commits(), 1, "nothing was committed");
    assert_eq!(ask(&fixture.root, &["status", "--porcelain"]), status);
}

#[test]
fn a_plane_that_is_not_a_git_repository_is_told_so_rather_than_reported_saved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "").unwrap();
    let mut said = String::new();
    let mut say = |line: Say| said.push_str(&format!("{line}\n"));

    let code = save(
        &Request {
            root: &root,
            message: None,
            sign: false,
            no_push: true,
            cwd: &root,
            provenance: None,
            for_a_chat: false,
        },
        &mut say,
    );

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is not a git repository"), "{said}");
    assert!(said.contains("purlis init does not create one"), "{said}");
}

// --------------------------------------------------------------------------------------- //
// the secret guard                                                                          //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_secret_shaped_value_in_a_memory_file_holds_it_back_and_is_never_echoed() {
    let fixture = Fixture::plane();
    let secret = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    std::fs::write(
        fixture.root.join("personas/steward/memory/leak.md"),
        format!("# the deploy\n\ntoken: {secret}\n"),
    )
    .unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("Held back, so not saved: 1 file"), "{said}");
    assert!(
        said.contains("leak.md:3  (credential assignment)"),
        "{said}"
    );
    // The KIND, never the value.
    assert!(!said.contains(secret), "the refusal repeated the secret");
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

impl Fixture {
    /// Write `text` at `path` in the plane and save without a push.
    fn save_with(&self, path: &str, text: &[u8]) -> (u8, String) {
        let file = self.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        self.save(Request {
            root: &self.root,
            message: Some("a save"),
            sign: false,
            no_push: true,
            cwd: &self.root,
            provenance: None,
            for_a_chat: false,
        })
    }
}

/// The files the standing says the next save holds back.
fn held_paths(fixture: &Fixture) -> Vec<String> {
    standing(&fixture.root)
        .held
        .into_iter()
        .map(|one| one.path)
        .collect()
}

#[test]
fn a_secret_in_any_staged_file_holds_it_back_and_names_its_path_and_line() {
    // A save commits and pushes every file it stages, so every one of them is asked: a todo,
    // a persona definition, a session record, the plane's own settings.
    let pem = [
        "-----BEGIN OPENSSH ",
        "PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmU\n",
    ]
    .concat();
    let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
    for (path, text, line, kind) in [
        (
            "workspaces/alpha/todos/0001-deploy.md",
            format!("# deploy\n\nkey for the box:\n{pem}"),
            4,
            "private key (PEM)",
        ),
        (
            "personas/devops/persona.md",
            format!("---\nname: devops\n---\n\nUse {token} for the forge.\n"),
            5,
            "a token by its forge's prefix",
        ),
        (
            "workspaces/alpha/sessions/20260929-deploy.md",
            "# the deploy\n\npassword: hunter2is\n".to_owned(),
            3,
            "credential assignment",
        ),
        (
            "charter.toml",
            "[plane]\nname = \"fixture\"\napi_key = \"abcdef0123456789\"\n".to_owned(),
            3,
            "credential assignment",
        ),
    ] {
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with(path, text.as_bytes());

        assert_eq!(code, 1, "{path}: {said}");
        assert!(
            said.contains("Held back, so not saved: 1 file"),
            "{path}: {said}"
        );
        assert!(
            said.contains(&format!("{path}:{line}  ({kind})")),
            "{path}: {said}"
        );
        for value in [
            token.as_str(),
            "hunter2is",
            "abcdef0123456789",
            "b3BlbnNzaC1rZXk",
        ] {
            assert!(
                !said.contains(value),
                "{path}: the refusal repeated the secret"
            );
        }
        assert_eq!(
            fixture.head_subject(),
            "one",
            "{path}: nothing was committed"
        );
        assert_eq!(
            held_paths(&fixture),
            [path],
            "{path}: the standing says what the next save would hold back"
        );
    }
}

/// **A `curl --variable` placeholder is a name, not a credential** (#6962): the password grant
/// the secrets guide teaches saves, and the same field holding a value still stops the save.
#[test]
fn a_curl_variable_placeholder_is_not_a_credential_to_purlis_save() {
    let path = "personas/steward/memory/login.md";
    let fixture = Fixture::plane();
    let (code, said) = fixture.save_with(
        path,
        b"# the login\n\ncurl --variable %AUTH_PASSWORD --expand-data \
          'grant_type=password&username=me&password={{AUTH_PASSWORD}}' https://id.example.com/token\n",
    );
    assert_eq!(code, 0, "{said}");

    let fixture = Fixture::plane();
    let (code, said) = fixture.save_with(
        path,
        b"# the login\n\ncurl --variable %AUTH_PASSWORD --expand-data \
          'grant_type=password&username=me&password=hunter2is' https://id.example.com/token\n",
    );
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!("{path}:3  (credential assignment)")),
        "{said}"
    );
}

#[test]
fn a_bare_token_in_a_memory_files_prose_stops_the_save() {
    // No assignment names it, so only the prefix rule sees it.
    let fixture = Fixture::plane();
    let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
    let (code, said) = fixture.save_with(
        "personas/steward/memory/deploy.md",
        format!("# the deploy\n\nit uses {token} today\n").as_bytes(),
    );

    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("personas/steward/memory/deploy.md:3  (a token by its forge's prefix)"),
        "{said}"
    );
    assert!(!said.contains(&token), "the refusal repeated the secret");
}

#[test]
fn a_secret_spelled_with_escapes_stops_the_save() {
    // Every spelling through escapes (#1295, NO-7, #1304): what the file holds — what charter
    // and everyone who reads it get — is the character, whether or not the file parses.
    for shape in crate::secretshape::escaped::shapes() {
        // Another committed TOML file than the project's own: a `charter.toml` that does not
        // parse makes the project read-only, and its save is refused before the scan (#826).
        let path = match shape.path {
            "charter.toml" => "harnesses/team.toml",
            path => path,
        };
        let text = &shape.text;
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with(path, text.as_bytes());

        assert_eq!(code, 1, "{text}: {said}");
        assert!(
            said.contains("Held back, so not saved: 1 file"),
            "{text}: {said}"
        );
        assert!(
            said.contains(&format!("{path}  ({})", shape.kind)),
            "{text}: {said}"
        );
        for value in [
            "KIAIOSFODNN7EXAMPLE",
            "OSFODNN7EXAMPLE",
            "0123456789abcdef",
            "hunter2",
        ] {
            assert!(
                !said.contains(value),
                "{text}: the refusal repeated the secret"
            );
        }
        assert_eq!(
            fixture.head_subject(),
            "one",
            "{text}: nothing was committed"
        );
        assert_eq!(
            held_paths(&fixture),
            [path],
            "{text}: the standing says what the next save would hold back"
        );
    }
}

#[test]
fn a_json_or_toml_file_that_does_not_parse_is_still_scanned_as_text() {
    let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
    for (path, text) in [
        (
            "workspaces/alpha/workspace.json",
            format!("{{\"name\": \"alpha\",\n\"note\": \"{token}\"\n"),
        ),
        // Not the project's own `charter.toml`, whose not parsing makes the project read-only
        // and its save refused before the scan (#826).
        (
            "harnesses/team.toml",
            format!("[plane\nnote = \"{token}\"\n"),
        ),
    ] {
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with(path, text.as_bytes());

        assert_eq!(code, 1, "{path}: {said}");
        assert!(
            said.contains(&format!("{path}:2  (a token by its forge's prefix)")),
            "{path}: {said}"
        );
        assert!(
            !said.contains(&token),
            "{path}: the refusal repeated the secret"
        );
    }
}

#[test]
fn a_file_with_escapes_and_no_secret_is_saved() {
    for (path, text) in crate::secretshape::escaped::clean() {
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with(path, text.as_bytes());
        assert_eq!(code, 0, "{text}: {said}");
        assert_eq!(fixture.head_subject(), "a save", "{text}");
        assert_eq!(held_paths(&fixture), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn an_ordinary_file_is_saved_and_one_deleted_is_never_asked_about() {
    let fixture = Fixture::plane();
    let (code, said) = fixture.save_with(
        "workspaces/alpha/todos/0002-docs.md",
        b"# docs\n\nexplain where the deploy token lives (the vault)\n",
    );
    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "a save");

    std::fs::remove_file(fixture.root.join("workspaces/alpha/todos/0002-docs.md")).unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
}

#[test]
fn a_binary_or_oversized_file_outside_memory_is_not_scanned_and_is_said_to_be_so() {
    // The stated rule: a file git itself calls binary (a NUL in its first 8000 bytes), or one the
    // project has that is over the size cap, is committed unscanned, and the save names it.
    let fixture = Fixture::plane();
    let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
    let mut binary = b"\x89PNG\0\0".to_vec();
    binary.extend_from_slice(token.as_bytes());
    let (code, said) = fixture.save_with("docs/diagram.png", &binary);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("Not scanned for secrets") && said.contains("docs/diagram.png (binary)"),
        "{said}"
    );

    assert_eq!(fixture.save_with("docs/export.txt", b"small\n").0, 0);
    let mut big = "x\n".repeat(SCAN_LIMIT / 2 + 1).into_bytes();
    big.extend_from_slice(token.as_bytes());
    let (code, said) = fixture.save_with("docs/export.txt", &big);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("docs/export.txt (over 10 MB)"), "{said}");
}

#[test]
fn a_link_or_a_nested_repository_outside_memory_is_committed_as_what_it_is() {
    // A link's blob is its target's path and a gitlink is a commit id: neither is text to
    // scan, and neither is a reason to refuse the save.
    let fixture = Fixture::plane();
    // One that leads out of the plane, which a memory link is refused for.
    std::os::unix::fs::symlink("../elsewhere/notes.md", fixture.root.join("notes.md")).unwrap();
    let nested = fixture.root.join("vendor/tool");
    std::fs::create_dir_all(&nested).unwrap();
    run(&nested, &["init", "-q", "-b", "main", "."]);
    run(&nested, &["config", "user.name", "Fixture"]);
    run(
        &nested,
        &["config", "user.email", "fixture@example.invalid"],
    );
    std::fs::write(nested.join("a.txt"), "a\n").unwrap();
    run(&nested, &["add", "-A"]);
    run(&nested, &["commit", "-q", "-m", "a"]);

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(
        ask(&fixture.root, &["ls-files", "-s", "vendor/tool"]).starts_with("160000"),
        "the premise: the nested repository is staged as a gitlink"
    );
}

#[test]
fn among_many_staged_files_the_one_holding_a_secret_is_the_one_named() {
    // The staged blobs are read side by side; what each is found to hold must stay with its
    // own path.
    let fixture = Fixture::plane();
    for i in 0..41 {
        let text = if i == 23 {
            "# n\n\npassword: hunter2is\n".to_owned()
        } else {
            format!("# note {i}\n")
        };
        std::fs::create_dir_all(fixture.root.join("docs")).unwrap();
        std::fs::write(fixture.root.join(format!("docs/n{i:02}.md")), text).unwrap();
    }

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("docs/n23.md:3  (credential assignment)"),
        "{said}"
    );
    assert_eq!(said.matches("(credential assignment)").count(), 1, "{said}");
    let saved = ask(
        &fixture.root,
        &["ls-tree", "-r", "--name-only", "HEAD", "docs"],
    );
    assert_eq!(saved.lines().count(), 40, "{saved}");
    assert!(!saved.contains("n23"), "{saved}");
}

#[test]
fn a_memory_file_is_scanned_whatever_its_size_or_bytes() {
    // Memory and ref files were scanned whole before every file was, and still are: the
    // skip rule widens nothing away from them.
    let fixture = Fixture::plane();
    let (code, said) = fixture.save_with(
        "personas/steward/memory/n.md",
        b"# n\0\n\npassword: hunter2is\n",
    );
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("(credential assignment)"), "{said}");
}

#[test]
fn a_memory_file_that_leads_out_of_the_plane_is_refused_rather_than_read_through() {
    let fixture = Fixture::plane();
    let outside = fixture.root.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(
        outside.join("id_rsa"),
        "-----BEGIN OPENSSH PRIVATE KEY-----\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        outside.join("id_rsa"),
        fixture.root.join("personas/steward/memory/leak.md"),
    )
    .unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("it leads out of the project"), "{said}");
    assert!(!said.contains("BEGIN OPENSSH"), "it read through the link");
}

#[test]
fn a_memory_file_that_is_a_link_is_refused_even_when_it_lands_back_inside_the_plane() {
    // What is COMMITTED for a link is the link — a blob holding the target's path — so a
    // scan of that blob would answer "no secret" about a file charter never read. The
    // containment check alone let this one through: the target is inside the plane.
    let fixture = Fixture::plane();
    // Where no save stages it (`.charter/` is ignored), so the guard judges the LINK and not
    // its target: a target the guard also flagged would make this test pass for the wrong
    // reason.
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    let target = fixture.root.join(".charter/real.md");
    std::fs::write(&target, "# k\n\npassword: hunter2is\n").unwrap();
    std::os::unix::fs::symlink(
        &target,
        fixture.root.join("personas/steward/memory/leak.md"),
    )
    .unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("leak.md"), "{said}");
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

// --------------------------------------------------------------------------------------- //
// the secret guard reads what is STAGED (M3)                                                //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_secret_staged_and_then_cleaned_out_of_the_working_tree_is_still_refused() {
    // **The bypass this guard had from the first line of it.** The guard took its list of
    // paths from the index and its BYTES from the working tree, and `skip-worktree` is what
    // stops `add -A` putting the two back in step. Measured with git 2.50.1: the row is
    // listed, the working tree says `clean`, the index and the commit say `password: …`.
    let fixture = Fixture::plane();
    let file = fixture.root.join("personas/steward/memory/n.md");
    std::fs::write(&file, "# the deploy\n\npassword: hunter2is\n").unwrap();
    run(&fixture.root, &["add", "personas/steward/memory/n.md"]);
    run(
        &fixture.root,
        &[
            "update-index",
            "--skip-worktree",
            "personas/steward/memory/n.md",
        ],
    );
    std::fs::write(&file, "clean\n").unwrap();
    assert_eq!(
        ask(&fixture.root, &["show", ":personas/steward/memory/n.md"]),
        "# the deploy\n\npassword: hunter2is\n",
        "the test's own premise: the index and the working tree disagree"
    );

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("(credential assignment)"), "{said}");
    assert!(
        !said.contains("hunter2is"),
        "the refusal repeated the secret"
    );
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

#[test]
fn a_staged_path_git_would_quote_is_examined_rather_than_skipped() {
    // `core.quotePath` is on by default, so `--name-only` printed this row as
    // `"personas/caf\303\251/memory/n.md"` — quotes and octal escapes included. The
    // substring test still selected it and the file lookup then found nothing, so the row
    // went through unexamined. `-z` is what turns the quoting off.
    let fixture = Fixture::plane();
    let dir = fixture.root.join("personas/café/memory");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("n.md"), "# the deploy\n\npassword: hunter2is\n").unwrap();
    assert!(
        ask(&fixture.root, &["diff", "--cached", "--name-only"]).is_empty(),
        "the premise: `save` is what stages it"
    );

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("(credential assignment)"), "{said}");
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

#[test]
fn a_staged_memory_file_that_is_not_utf8_is_examined_rather_than_skipped() {
    // `read_to_string` answered `Err` for it and the `if let Ok` fell through to no flag at
    // all — a guard failing in the one direction a guard may not. The blob is read as bytes
    // and the undecodable ones become replacement characters, which is enough to see an
    // ASCII credential sitting beside them.
    let fixture = Fixture::plane();
    let mut bytes = b"# the deploy\n\npassword: hunter2is\n".to_vec();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    std::fs::write(fixture.root.join("personas/steward/memory/n.md"), bytes).unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 1, "{said}");
    assert!(said.contains("(credential assignment)"), "{said}");
    assert_eq!(fixture.head_subject(), "one", "nothing was committed");
}

// --------------------------------------------------------------------------------------- //
// signing                                                                                   //
// --------------------------------------------------------------------------------------- //

#[test]
fn the_signer_is_never_asked_even_when_the_operator_signs_every_commit() {
    // An operator with `commit.gpgsign = true` is the ordinary case this policy exists for. The
    // retry with `--no-gpg-sign` would rescue the commit anyway, so asserting only that a
    // commit lands proves nothing: what is asserted is that the SIGNER WAS NEVER RUN, which is
    // what "no signer prompt can hang an agent" actually means. Delete the `-c
    // commit.gpgsign=false` and this goes red.
    let fixture = Fixture::plane();
    let ran = fixture.root.parent().unwrap().join("gpg-ran");
    // Through `stand_in::program`: it is run the moment it is written, and a program this
    // process wrote through its own descriptor can lose to `ETXTBSY` (charter-app#81).
    let signer = stand_in::program(
        fixture.root.parent().unwrap(),
        "gpg",
        &format!("#!/bin/sh\ntouch '{}'\nexit 1\n", ran.display()),
    );
    run(&fixture.root, &["config", "commit.gpgsign", "true"]);
    run(
        &fixture.root,
        &["config", "gpg.program", &signer.display().to_string()],
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("unsigned"),
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "unsigned");
    assert!(!ran.exists(), "the signer was run");
}

/// A plane with a commit of its own and a remote that moved, where checking out what the
/// remote added runs the `slow` filter ([`with_a_smudge`]) — so a rebase onto it under a smudge
/// that sleeps cannot finish inside a short deadline, standing in for a signer prompt, a lock,
/// anything that waits. Answers the bare remote.
fn a_remote_no_rebase_can_finish_onto(fixture: &Fixture) -> PathBuf {
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    // The clone's own identity, as the plane's: CI runners have none of their own.
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    std::fs::write(theirs.join(".gitattributes"), "slow.md filter=slow\n").unwrap();
    std::fs::write(theirs.join("slow.md"), "slow").unwrap();
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-m", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    bare
}

/// `then`, with every git call it makes on this thread running `smudge` for each file the
/// `slow` filter covers. Given on the command line, as the operator's own git settings would be:
/// the runner holds a filter the repository's config names (#810).
fn with_a_smudge<T>(smudge: &str, then: impl FnOnce() -> T) -> T {
    let filter = git::Isolated::default()
        .also("filter.slow.smudge", smudge)
        .also("filter.slow.clean", "cat");
    git::isolated(&filter, then)
}

/// A smudge that does not finish in any test's time, and where it says what it is: the id of
/// the `sleep` it waits on, and beside it (`.group`) the process group it runs in, which is
/// the one git leads. The group is written first, so it is there once the id is.
fn a_smudge_that_never_finishes(fixture: &Fixture) -> (String, PathBuf) {
    let said = fixture
        .root
        .parent()
        .unwrap()
        .join("what-the-filter-started");
    let smudge = format!(
        "sleep 20 & ps -o pgid= -p $$ > '{0}.group'; echo $! > '{0}.part'; \
         mv '{0}.part' '{0}'; wait; cat",
        said.display()
    );
    (smudge, said)
}

/// Holds that a git stopped under [`a_smudge_that_never_finishes`] went with what it started:
/// the filter's `sleep` is gone, and so is every process of the group git led. Each is waited
/// for, since what was killed is there until it is reaped.
///
/// A git too slow to have reached the filter within its deadline started none, and there is
/// then nothing to hold.
#[cfg(unix)]
fn nothing_git_started_is_left(said: &Path) {
    use rustix::process::{Pid, getpgrp, test_kill_process_group};
    let soon = std::time::Duration::from_secs(10);
    let Some(sleep) = stand_in::pid_named_in(said, std::time::Duration::from_secs(5)) else {
        return;
    };
    assert!(
        stand_in::is_gone(sleep, soon),
        "the filter's own child outlived the git that was stopped"
    );
    let group = std::fs::read_to_string(said.with_extension("group"))
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .filter(|raw| *raw > 1)
        .and_then(Pid::from_raw);
    // Where `ps` would not say, the filter's child above is what is held.
    let Some(group) = group else { return };
    assert_ne!(group, getpgrp(), "git ran in this test's own group");
    let until = std::time::Instant::now() + soon;
    while test_kill_process_group(group).is_ok() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        test_kill_process_group(group).is_err(),
        "a process of the stopped git's group is still running"
    );
}

#[cfg(not(unix))]
fn nothing_git_started_is_left(_said: &Path) {}

/// A git that is Apple's 2.39: `merge-tree` given `--merge-base` is refused with exit 129 and
/// merge-tree's usage text, as that git does; every other call goes to the real git, named by
/// its full path before any `PATH` could change it. So the test is red on a git of any version.
#[cfg(unix)]
fn a_git_whose_merge_tree_has_no_merge_base_option(dir: &Path) -> PathBuf {
    stand_in::program(
        dir,
        "git-2.39",
        &format!(
            r#"#!/bin/sh
case "$*" in
  *merge-tree*--merge-base*)
    echo "usage: git merge-tree [--write-tree] [<options>] <branch1> <branch2>" >&2
    exit 129 ;;
esac
exec '{}' "$@"
"#,
            git::real_binary().display()
        ),
    )
}

#[cfg(unix)]
#[test]
fn a_remote_that_moved_with_no_conflict_is_replayed_under_a_git_without_merge_base_option() {
    // #7627: `git merge-tree --merge-base=` is git 2.40's; Apple's git 2.39 refuses it with
    // merge-tree's usage text, and that was reported as a failed rebase. One local commit, a
    // remote ahead of the shared base, no conflict: the replay must land on any supported git.
    // The git is a stand-in that refuses the option, so a CI git of 2.40 or later cannot hide it.
    let fixture = Fixture::plane();
    let bare = a_remote_no_rebase_can_finish_onto(&fixture);
    run(
        &fixture.root,
        &["fetch", "-q", &bare.display().to_string(), "main"],
    );

    let old_git = a_git_whose_merge_tree_has_no_merge_base_option(fixture.root.parent().unwrap());
    let rebased = git::with_stand_in(&old_git, || {
        rebase_onto_fetched(
            &fixture.root,
            "FETCH_HEAD",
            false,
            std::time::Duration::from_secs(60),
        )
    });

    assert_eq!(rebased, Rebased::Replayed);
    assert_eq!(
        ask(&fixture.root, &["log", "--format=%s", "-2"]).trim(),
        "mine\ntheirs"
    );
}

#[test]
fn a_git_that_refuses_an_argument_purlis_passed_is_said_to_be_purlis_own_error() {
    // #7627: a usage error (exit 129) is a defect in the call, not a rebase that failed.
    // The stderr is git 2.39's own shape: the error line, then the command's whole option help.
    let mut err = String::from(
        "error: unknown option `merge-base=x'\n\
         usage: git merge-tree [--write-tree] [<options>] <branch1> <branch2>\n\
            or: git merge-tree [--trivial-merge] <base-tree> <branch1> <branch2>\n\n",
    );
    for option in [
        "--write-tree          do a real merge instead of a trivial merge",
        "--trivial-merge       do a trivial merge only",
        "--messages            also show informational/conflict messages",
        "-z                    separate paths with the NUL character",
        "--name-only           list filenames without modes/oids/stages",
        "--allow-unrelated-histories",
        "--stdin               perform multiple merges, one per line of input",
    ] {
        err.push_str(&format!("    {option}\n"));
    }
    let refused = bringin::refusal_if_usage(&git::Run {
        code: Some(129),
        out: String::new(),
        err,
    })
    .expect("a usage error is recognised");
    assert_eq!(
        refused,
        format!(
            "{} error: unknown option `merge-base=x'",
            bringin::REFUSED_BY_GIT
        )
    );
    assert!(
        bringin::refusal_if_usage(&git::Run {
            code: Some(1),
            out: String::new(),
            err: "fatal: no".into(),
        })
        .is_none()
    );
}

#[test]
fn a_rebase_still_running_at_its_deadline_is_stopped_and_said_to_be_out_of_time() {
    // charter-app#242: the rebase used to have no deadline at all. The deadline is the
    // helper's argument so the test does not wait out the real one.
    let fixture = Fixture::plane();
    let bare = a_remote_no_rebase_can_finish_onto(&fixture);
    run(
        &fixture.root,
        &["fetch", "-q", &bare.display().to_string(), "main"],
    );

    let (smudge, said) = a_smudge_that_never_finishes(&fixture);
    // Should the stop leave the filter running after all, the test does not.
    let _ends = stand_in::Ends::named_in(&said);

    let started = std::time::Instant::now();
    let rebased = with_a_smudge(&smudge, || {
        rebase_onto_fetched(
            &fixture.root,
            "FETCH_HEAD",
            false,
            std::time::Duration::from_secs(1),
        )
    });

    assert_eq!(rebased, Rebased::OutOfTime);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "it waited for the filter: {:?}",
        started.elapsed()
    );
    // Stopped is stopped: nothing of that git goes on writing the tree, and the next git in
    // this repository is not refused for a lock the stopped one left.
    nothing_git_started_is_left(&said);
    assert!(
        !fixture.root.join(".git/index.lock").exists(),
        "the stopped rebase left its lock on the index"
    );
}

#[test]
fn a_push_whose_rebase_runs_out_of_time_is_undone_reported_and_recorded_as_not_landed() {
    // charter-app#267: the deadline, end to end through the pusher — the push refused, the
    // fetch, the rebase stopped at its deadline, the abort, what the operator is told, and the
    // record `doctor` reads. Only the deadline is shortened.
    let fixture = Fixture::plane();
    let bare = a_remote_no_rebase_can_finish_onto(&fixture);
    let mine = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let (smudge, filter_said) = a_smudge_that_never_finishes(&fixture);
    let _ends = stand_in::Ends::named_in(&filter_said);

    let started = std::time::Instant::now();
    let (pushed, said) = with_a_smudge(&smudge, || {
        push_within(&fixture, false, std::time::Duration::from_secs(1))
    });
    nothing_git_started_is_left(&filter_said);

    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "it waited for the filter: {:?}",
        started.elapsed()
    );
    assert_eq!(pushed.outcome, Outcome::Failed, "{said}");
    assert!(said.contains("remote moved"), "{said}");
    assert!(
        said.contains("the rebase onto the remote did not finish within 1 seconds"),
        "{said}"
    );
    assert!(!said.contains("conflict"), "{said}");
    let git_dir = fixture.root.join(".git");
    assert!(
        !git_dir.join("rebase-merge").exists() && !git_dir.join("rebase-apply").exists(),
        "the rebase was left in progress"
    );
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), mine);
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "theirs"
    );
    let record = push_record(&fixture.root).expect("a record");
    assert_eq!(record["outcome"], "failed");
    assert_eq!(record["head"], mine.trim());
}

/// Set on the re-executed test binary: the path the signer touches when it is asked.
const SIGNING_CHILD: &str = "CHARTER_TEST_SIGNING_HOME_MARK";

#[test]
fn a_save_that_has_to_rebase_never_asks_the_signer_the_operators_home_names() {
    // charter-app#242. The commit `save` makes is unsigned by `-c`, but a remote that moved
    // sends it through `git rebase FETCH_HEAD`, which replays that commit — and a replay is a
    // commit, so it read the operator's global `commit.gpgsign = true` and asked the signer:
    // a 1Password prompt that blocks, or a signer that fails and turns an ordinary moved
    // remote into a reported conflict. The product's git clears its environment and keeps
    // `HOME`, which a test cannot set in its own process, so the signing HOME is given to a
    // CHILD: this test re-runs itself ([`crate::testrun`]).
    if let Some(ran) = std::env::var_os(SIGNING_CHILD) {
        let ran = PathBuf::from(ran);
        let fixture = Fixture::plane();
        // A plane charter never applied its policy to, which is any plane an operator cloned
        // or made by hand: the template's `commit.gpgsign = false` is taken out, so the
        // signing HOME is what governs it.
        run(&fixture.root, &["config", "--unset", "commit.gpgsign"]);
        assert_eq!(
            ask(&fixture.root, &["config", "--get", "commit.gpgsign"]).trim(),
            "true",
            "the control: the plane's git reads the signing home"
        );
        fixture.with_a_remote_that_moved();
        std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert!(said.contains("remote moved"), "it rebased: {said}");
        assert!(said.contains("Pushed main via gh"), "{said}");
        assert!(!ran.exists(), "the signer was asked");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let (home, ran) = crate::testgit::signing_home(&top);

    crate::testrun::rerun(
        &[
            "planegit::tests::a_save_that_has_to_rebase_never_asks_the_signer_the_operators_home_names",
        ],
        &[(SIGNING_CHILD, ran.as_os_str()), ("HOME", home.as_os_str())],
    );

    assert!(!ran.exists(), "the signer was asked");
}

/// Set on the re-executed test binary: the path the signer appends to for every commit it signs.
const SIGNED_CHILD: &str = "CHARTER_TEST_SIGNED_HOME_MARK";

#[test]
fn a_save_asked_to_sign_that_has_to_rebase_signs_the_commit_it_replays() {
    // The other half of charter-app#242. `--sign` is the operator asking for a signed commit,
    // and a rebase that replayed it under `-c commit.gpgsign=false` handed the remote an
    // unsigned copy without a word. The replay follows the commit's own choice.
    if let Some(ran) = std::env::var_os(SIGNED_CHILD) {
        let ran = PathBuf::from(ran);
        let fixture = Fixture::plane();
        run(&fixture.root, &["config", "--unset", "commit.gpgsign"]);
        fixture.with_a_remote_that_moved();
        std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

        let (code, said) = fixture.save(Request {
            root: &fixture.root,
            message: Some("a signed save"),
            sign: true,
            no_push: false,
            cwd: &fixture.root,
            provenance: None,
            for_a_chat: false,
        });

        assert_eq!(code, 0, "{said}");
        assert!(said.contains("remote moved"), "it rebased: {said}");
        assert!(said.contains("Pushed main via gh"), "{said}");
        assert_eq!(fixture.head_subject(), "a signed save");
        assert!(
            ask(&fixture.root, &["cat-file", "commit", "HEAD"]).contains("\ngpgsig "),
            "the commit the rebase replayed is unsigned"
        );
        let signed = std::fs::read_to_string(&ran).unwrap_or_default();
        assert_eq!(
            signed.lines().count(),
            2,
            "signed once for the commit and once for its replay"
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let (home, ran) = crate::testgit::home_that_signs(&top);

    crate::testrun::rerun(
        &["planegit::tests::a_save_asked_to_sign_that_has_to_rebase_signs_the_commit_it_replays"],
        &[(SIGNED_CHILD, ran.as_os_str()), ("HOME", home.as_os_str())],
    );
}

/// Push HEAD with `sign`, and answer what it did and what it said.
fn push(fixture: &Fixture, sign: bool) -> (PushResult, String) {
    push_within(fixture, sign, WRITE)
}

/// [`push`], with the rebase given `deadline`.
fn push_within(
    fixture: &Fixture,
    sign: bool,
    deadline: std::time::Duration,
) -> (PushResult, String) {
    let mut said = String::new();
    let mut say = |line: Say| {
        said.push_str(&line.to_string());
        said.push('\n');
    };
    let pushed = push_head_within(
        &fixture.root,
        None,
        sign,
        TheirCommits::BroughtIn,
        deadline,
        &mut say,
    );
    (pushed, said)
}

#[test]
fn a_signer_that_fails_while_a_signed_save_rebases_is_named_and_nothing_unsigned_is_pushed() {
    // charter-app#267. `--sign`, a remote that moved, and a signer that refuses the replay: git
    // stops the rebase with no conflict in it, and that was reported as one. The signer is
    // named, in its own words, and the push stops — the commit the operator asked to sign stays
    // local rather than reaching the remote unsigned.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    let signer = stand_in::program(
        fixture.root.parent().unwrap(),
        "gpg",
        "#!/bin/sh\necho 'card not present' >&2\nexit 1\n",
    );
    run(&fixture.root, &["config", "commit.gpgsign", "true"]);
    // The format too: a developer whose global `gpg.format` is `ssh` would otherwise have their
    // real signer — a 1Password prompt — asked instead of this one. Given on the command line,
    // as the operator's own settings are: a signer the repository's config names is held (#1805).
    let signing = git::Isolated::default()
        .also("gpg.format", "openpgp")
        .also("gpg.program", &signer.display().to_string());
    let mine = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let (pushed, said) = git::isolated(&signing, || push(&fixture, true));

    assert_eq!(pushed.outcome, Outcome::Failed, "{said}");
    assert!(
        said.contains("the rebase could not sign the replayed commit"),
        "{said}"
    );
    assert!(
        said.contains("card not present"),
        "the signer's words: {said}"
    );
    assert!(!said.contains("conflict"), "{said}");
    assert!(pushed.detail.contains("card not present"), "{pushed:?}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "theirs",
        "an unsigned copy reached the remote"
    );
    assert_eq!(
        ask(&fixture.root, &["rev-parse", "HEAD"]),
        mine,
        "the rebase was not undone"
    );
    assert_eq!(push_record(&fixture.root).unwrap()["outcome"], "failed");
}

#[test]
fn a_saves_retry_rebases_onto_what_its_own_fetch_brought_and_leaves_fetch_head_alone() {
    // The retry fetches into the remote-tracking branch and rebases onto the commit it read
    // there, by its id: a `FETCH_HEAD` left by an earlier fetch is neither read nor written.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    let earlier = ask(&fixture.root, &["rev-parse", "HEAD"]);
    let earlier = earlier.trim();
    let fetch_head = fixture.root.join(".git/FETCH_HEAD");
    let left = format!("{earlier}\t\tbranch 'main' of an earlier fetch\n");
    std::fs::write(&fetch_head, &left).unwrap();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    let theirs = ask(&bare, &["rev-parse", "main"]);

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Pushed, "{said}");
    assert!(said.contains("remote moved"), "{said}");
    assert_eq!(ask(&bare, &["rev-parse", "main~1"]), theirs, "{said}");
    assert_eq!(std::fs::read_to_string(&fetch_head).unwrap(), left);
}

#[test]
fn a_rebase_that_really_conflicts_is_still_called_a_conflict() {
    // The control for the test above: the signer's case is carved out of `conflict`, and a
    // conflict is still one.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("theirs.md"), "mine, not theirs").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Conflict, "{said}");
    assert!(said.contains("Press Resolve"), "{said}");
    assert_eq!(
        pushed.detail, "the remote changed the same lines in: theirs.md",
        "the record says where"
    );
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "theirs"
    );
}

// --------------------------------------------------------------------------------------- //
// the origin, and the credential that is not in it                                          //
// --------------------------------------------------------------------------------------- //

#[test]
fn an_origin_carrying_a_token_is_refused_and_the_token_is_not_repeated() {
    let fixture = Fixture::plane();
    let token = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    run(
        &fixture.root,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://x-access-token:{token}@github.com/acme/plane.git"),
        ],
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    assert_eq!(origin_https(&fixture.root), None);

    let (code, said) = fixture.just_save();

    // Committed locally, and NOT pushed — which is the honest outcome, not a failure.
    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "a save");
    assert!(said.contains("isn't on a forge purlis knows"), "{said}");
    assert!(!said.contains(token), "the refusal repeated the token");
}

#[test]
fn an_origin_is_rewritten_to_its_forges_https_form_or_to_nothing_at_all() {
    let fixture = Fixture::plane();
    let set = |url: &str| {
        let _ = git::run_untimed(&fixture.root, &["remote", "remove", "origin"]);
        run(&fixture.root, &["remote", "add", "origin", url]);
        origin_https(&fixture.root)
    };

    assert_eq!(
        set("https://github.com/acme/plane.git").as_deref(),
        Some("https://github.com/acme/plane.git")
    );
    assert_eq!(
        set("git@github.com:acme/plane.git").as_deref(),
        Some("https://github.com/acme/plane.git")
    );
    assert_eq!(
        set("ssh://git@gitlab.com/acme/plane.git").as_deref(),
        Some("https://gitlab.com/acme/plane.git")
    );
    // A host this plane does not manage gets no answer rather than another forge's.
    assert_eq!(set("https://evil.example/acme/plane.git"), None);
    assert_eq!(set("/srv/plane.git"), None);
}

#[test]
fn the_pull_request_link_follows_the_forge_and_never_a_substring_of_the_url() {
    let fixture = Fixture::plane();
    let root = &fixture.root;
    assert_eq!(
        compare_url("https://github.com/acme/plane.git", "charter/abc", root).as_deref(),
        Some("https://github.com/acme/plane/compare/charter/abc?expand=1")
    );
    assert_eq!(
        compare_url("https://gitlab.com/acme/plane.git", "charter/abc", root).as_deref(),
        Some(
            "https://gitlab.com/acme/plane/-/merge_requests/new\
             ?merge_request%5Bsource_branch%5D=charter/abc"
        )
    );
    // The bug the substring check could never get right: a self-hosted GitLab with a
    // `mirrors/github.com/…` namespace was handed a GitHub compare URL.
    assert_eq!(
        compare_url(
            "https://gitlab.com/mirrors/github.com/acme/plane.git",
            "b",
            root
        )
        .as_deref(),
        Some(
            "https://gitlab.com/mirrors/github.com/acme/plane/-/merge_requests/new\
             ?merge_request%5Bsource_branch%5D=b"
        )
    );
    assert_eq!(compare_url("https://evil.example/a/b", "x", root), None);
    assert_eq!(
        compare_url("git@github.com:acme/plane.git", "x", root),
        None
    );
}

// --------------------------------------------------------------------------------------- //
// pushing, to a bare repository in this test's own directory                                //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_save_lands_on_the_branch_head_is_on_and_the_record_is_cleared() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    std::fs::write(fixture.root.join("personas/steward/memory/m.md"), "m").unwrap();
    // A record left by an earlier, worse day. A clean push deletes it rather than writing
    // "pushed": there is no condition left to carry.
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        r#"{"outcome": "failed", "branch": "main", "head": "deadbeef"}"#,
    )
    .unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed main via gh"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "a save"
    );
    assert!(!push_record_path(&fixture.root).exists(), "the record");
}

#[test]
fn a_branch_that_requires_a_pull_request_gets_one_rather_than_a_stranded_commit() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    // A real pre-receive hook refusing `refs/heads/main` in GitHub's own wording. Charter may
    // name a cause it RECOGNISED, never one it inferred, so the rejection is the evidence.
    std::fs::create_dir_all(bare.join("hooks")).unwrap();
    stand_in::program(
        &bare,
        "hooks/pre-receive",
        "#!/bin/sh\nwhile read _ _ ref; do\n  case \"$ref\" in refs/heads/main)\n    echo \
         'remote: error: GH006: Protected branch update failed for refs/heads/main.' >&2\n    \
         exit 1;; esac\ndone\nexit 0\n",
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    // rc 0: the commit reached the remote, under another name.
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("requires a pull request"), "{said}");
    assert!(said.contains("open it: https://github.com/"), "{said}");
    // A protected branch is not a remote that moved, and is never said to be one.
    assert!(!said.contains("remote moved"), "{said}");
    let short = ask(&fixture.root, &["rev-parse", "--short", "HEAD"]);
    let branch = format!("purlis/{}", short.trim());
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", &branch]).trim(),
        "a save",
        "it landed on {branch}"
    );
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "",
        "and never on the protected branch"
    );
    // The record is what carries the open pull request to the next save.
    let record = push_record(&fixture.root).expect("a record");
    assert_eq!(record["outcome"], "branched");
    assert_eq!(record["landed"], branch);
    assert_eq!(
        record["url"],
        format!("https://github.com/acme/plane/compare/{branch}?expand=1")
    );
}

/// A save of new work to a `main` the remote on `host` refuses as protected: what it said.
fn saved_past_a_protected_main(host: &str) -> String {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_on(host);
    std::fs::create_dir_all(bare.join("hooks")).unwrap();
    stand_in::program(
        &bare,
        "hooks/pre-receive",
        "#!/bin/sh\nwhile read _ _ ref; do\n  case \"$ref\" in refs/heads/main)\n    echo \
         'remote: error: protected branch hook declined' >&2\n    exit 1;; esac\ndone\nexit 0\n",
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    said
}

#[test]
fn a_protected_main_on_github_asks_for_a_pull_request() {
    let said = saved_past_a_protected_main("github.com");
    assert!(
        said.contains("'main' requires a pull request — pushed purlis/"),
        "{said}"
    );
    assert!(said.contains("After the PR merges"), "{said}");
}

#[test]
fn a_protected_main_on_gitlab_asks_for_a_merge_request() {
    let said = saved_past_a_protected_main("gitlab.com");
    assert!(
        said.contains("'main' requires a merge request — pushed purlis/"),
        "{said}"
    );
    assert!(said.contains("After the MR merges"), "{said}");
    assert!(!said.contains("pull request"), "{said}");
}

#[test]
fn an_open_pull_request_branch_is_advanced_rather_than_replaced() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    // A live record naming a branch the remote already has, at this plane's own HEAD.
    let head = ask(&fixture.root, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/charter/abc1234",
        ],
    );
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "branched", "branch": "main", "landed": "charter/abc1234", "head": "{head}"}}"#
        ),
    )
    .unwrap();

    let reuse = open_pull_request_branch(&fixture.root);

    // There is no upstream, so the record's commit cannot be shown to have landed — and "I
    // could not check" must never read as "it landed".
    assert_eq!(reuse.as_deref(), Some("charter/abc1234"));
    // Once the branch has reached the tracked upstream the record is spent and the branch is
    // never resurrected.
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    run(
        &fixture.root,
        &["branch", "--set-upstream-to=origin/main", "main"],
    );
    assert!(is_spent(&fixture.root, &head));
    assert_eq!(open_pull_request_branch(&fixture.root), None);
}

#[test]
fn a_push_that_simply_fails_is_reported_and_the_save_is_still_a_success() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    // The remote goes away between the commit and the push — a network, in the only shape a
    // test can have one.
    std::fs::remove_dir_all(&bare).unwrap();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "an ordinary push failure is not a failed save");
    assert_eq!(fixture.head_subject(), "a save");
    assert!(said.contains("the gh push failed"), "{said}");
    assert!(said.contains("Check `gh auth status`."), "{said}");
    assert!(
        !said.contains("remote moved"),
        "a failure is not a remote that moved: {said}"
    );
    let record = push_record(&fixture.root).expect("a record");
    assert_eq!(record["outcome"], "failed");
    let detail = record["detail"].as_str().unwrap_or_default();
    assert!(
        !detail.is_empty() && said.contains(detail.lines().next().unwrap_or_default()),
        "the record carries what git said: {record}"
    );
}

#[test]
fn a_remote_that_moved_is_fetched_rebased_onto_and_pushed_again() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    // Somebody else's commit, already on the remote.
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    std::fs::write(theirs.join("theirs.md"), "theirs").unwrap();
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-m", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("remote moved"), "{said}");
    assert!(said.contains("Pushed main via gh"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "a save"
    );
    // Rebased, not merged: their commit is the parent of ours.
    assert_eq!(
        ask(&bare, &["log", "-2", "--format=%s", "main"])
            .lines()
            .nth(1)
            .unwrap_or_default(),
        "theirs"
    );
}

#[test]
fn a_record_is_written_for_what_did_not_land_and_carries_the_commit_it_is_about() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "").unwrap();

    let back = record_push(
        &root,
        PushResult {
            detail: "! [remote rejected]".into(),
            ..PushResult::of(Outcome::Failed, "main")
        },
        "cafebabe",
    );

    assert_eq!(back.outcome, Outcome::Failed);
    let written = push_record(&root).expect("a record");
    assert_eq!(written["outcome"], "failed");
    assert_eq!(written["head"], "cafebabe");
    // A record with no `outcome` is no record: a defect in this file must not take a session
    // down, and must not be believed either.
    std::fs::write(push_record_path(&root), "{}").unwrap();
    assert_eq!(push_record(&root), None);
    std::fs::write(push_record_path(&root), "not json").unwrap();
    assert_eq!(push_record(&root), None);
}

#[test]
fn a_record_that_was_edited_cannot_put_a_word_of_its_own_into_gits_argv() {
    // `plane-push.json` is machine-local state anything running as the operator can rewrite,
    // and both values taken out of it reach argv. `merge-base --is-ancestor --help` exits 0,
    // which this module would read as "it landed" — and a memory that "landed" is never pushed
    // again.
    let fixture = Fixture::plane();
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    let head = ask(&fixture.root, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    run(
        &fixture.root,
        &["remote", "add", "origin", "git@github.com:acme/plane.git"],
    );
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    run(
        &fixture.root,
        &["branch", "--set-upstream-to=origin/main", "main"],
    );

    assert!(is_spent(&fixture.root, &head), "a real sha still answers");
    assert!(!is_spent(&fixture.root, "--help"), "and a flag never does");
    assert!(
        !is_spent(&fixture.root, "HEAD"),
        "nor a revision purlis did not write"
    );

    let record = |landed: &str| {
        std::fs::write(
            push_record_path(&fixture.root),
            format!(
                r#"{{"outcome": "branched", "branch": "main", "landed": "{landed}", "head": "0000000"}}"#
            ),
        )
        .unwrap();
        open_pull_request_branch(&fixture.root)
    };
    assert_eq!(record("purlis/abc1234").as_deref(), Some("purlis/abc1234"));
    // A branch a push made before the rename is still waiting on carries on (V93j).
    assert_eq!(
        record("charter/abc1234").as_deref(),
        Some("charter/abc1234")
    );
    // The branch the whole pull-request path exists to leave alone.
    assert_eq!(record("main"), None);
    assert_eq!(record("charter/--force"), None);
    assert_eq!(record("purlis/--force"), None);
    assert_eq!(record("other/abc1234"), None);
    assert_eq!(record(""), None);
}

#[test]
fn a_planted_push_record_cannot_hang_the_save_or_be_read_whole() {
    // `save` reads this file on every run that pushes, so the three things a record must not
    // be are three ways to stop an operator's everyday command. Each assertion below goes red
    // on its own if the guard it is about is removed, and the FIFO one reports rather than
    // hangs — an unguarded read of a FIFO never returns, and a test that hangs is not a test.
    let fixture = Fixture::plane();
    let record = push_record_path(&fixture.root);
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    let good = r#"{"outcome": "failed", "branch": "main", "head": "cafebabe"}"#;

    std::fs::write(&record, good).unwrap();
    assert!(push_record(&fixture.root).is_some(), "an ordinary record");

    // Too big to read whole. git cannot carry a FIFO, but a sparse file packs small and
    // arrives full size, and this one is still valid JSON with an outcome — so a reader
    // without the bound answers `Some` and the assertion below is the whole check.
    let padding = " ".repeat(crate::reopen::MAX_BYTES as usize);
    std::fs::write(
        &record,
        format!(r#"{{"outcome": "failed", "branch": "main", "head": "cafebabe"{padding}}}"#),
    )
    .unwrap();
    assert_eq!(push_record(&fixture.root), None, "a record too big to read");

    // Reached through a link. What it holds decides which remote branch the next save pushes
    // to, so a record from somewhere else is not this plane's record.
    let elsewhere = fixture.root.parent().unwrap().join("theirs.json");
    std::fs::write(&elsewhere, good).unwrap();
    std::fs::remove_file(&record).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &record).unwrap();
    assert_eq!(push_record(&fixture.root), None, "a linked record");

    // A FIFO is not a link, so the link check waves it through and the read never returns.
    std::fs::remove_file(&record).unwrap();
    let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(&record))
        .expect("mkfifo runs");
    assert!(made.success(), "the test needs a fifo to plant");
    let (say, heard) = std::sync::mpsc::channel();
    let asked = fixture.root.clone();
    // In a thread, because the whole point is that the unguarded version never returns: the
    // deadline turns a hang into a failure instead of a run that never ends.
    std::thread::spawn(move || say.send(push_record(&asked)));
    let answered = heard
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("reading a fifo record must not block the save");
    assert_eq!(answered, None, "a fifo record was accepted");
}

#[test]
fn the_record_is_written_where_the_operator_put_their_state_and_read_back_from_there() {
    // `$CHARTER_HOME` moves the state directory verbatim, and `doctor` already resolves it —
    // so a `save` that hardcoded `<root>/.charter` wrote the record where nothing would ever
    // look for it. Asked of `plane::state_dir` itself, because a test that set the variable in
    // this process would leak it into every other test in this binary.
    let fixture = Fixture::plane();
    assert_eq!(
        push_record_path(&fixture.root),
        crate::plane::state_dir(&fixture.root).join("plane-push.json")
    );
    assert_eq!(
        crate::plane::state_dir(&fixture.root),
        fixture.root.join(".charter"),
        "and with no variable set it is the plane's own"
    );
}

#[test]
fn a_protected_branch_is_recognised_only_from_words_a_forge_actually_says() {
    for rejection in [
        "remote: error: GH006: Protected branch update failed",
        "! [remote rejected] main -> main (protected branch hook declined)",
        "remote: error: pre-receive hook declined",
        "remote: You are not allowed to push code to protected branches",
        "remote: create a merge_request for this branch",
        "remote: Required status check \"ci\" is expected.",
        // A GitHub ruleset that protects the branch (GH013, GitHub docs "About rulesets"),
        // GitHub's counterpart of GitLab's protected branch: only its branch-protection rule
        // lines say so.
        "remote: error: GH013: Repository rule violations found for refs/heads/main.\n\
         remote: - Changes must be made through a pull request.",
        "remote: error: GH013: Repository rule violations found for refs/heads/main.\n\
         remote: - Cannot update this protected ref.",
    ] {
        assert!(is_protected_rejection(rejection), "{rejection}");
    }
    for ordinary in [
        "! [rejected] main -> main (non-fast-forward)",
        "fatal: could not read from remote repository",
        "error: failed to push some refs",
        // GH013 is also how GitHub refuses a push for what it carries rather than where it
        // goes: secret push protection, and file-size, path and commit-message rulesets. None
        // of them is a protected branch, and a save holding a token must not be told one is.
        "remote: error: GH013: Repository rule violations found for refs/heads/main.\n\
         remote: - GITHUB PUSH PROTECTION\n\
         remote:   Push cannot contain secrets\n\
         ! [remote rejected] main -> main (push declined due to repository rule violations)",
        "remote: error: GH013: Repository rule violations found for refs/heads/main.\n\
         remote: - File size is above the limit",
        "! [remote rejected] main -> main (push declined due to repository rule violations)",
        "",
    ] {
        assert!(!is_protected_rejection(ordinary), "{ordinary}");
    }
}

// --------------------------------------------------------------------------------------- //
// how far a save goes: `[plane] mode` (charter-app#293, ADR 0051)                            //
// --------------------------------------------------------------------------------------- //

impl Fixture {
    /// Replace the plane's `charter.toml` — committed, so it is not itself the save's work.
    fn with_settings(&self, toml: &str) {
        std::fs::write(self.root.join("charter.toml"), toml).unwrap();
        run(&self.root, &["commit", "-q", "-am", "settings"]);
    }
}

#[test]
fn a_plane_whose_mode_is_off_is_never_committed_and_is_told_why() {
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"off\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let before = fixture.commits();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.commits(), before, "{said}");
    assert!(
        said.contains("[plane] mode is off (charter.toml), so purlis commits nothing here"),
        "{said}"
    );
    assert_eq!(
        ask(&fixture.root, &["diff", "--cached", "--name-only"]).trim(),
        "",
        "and nothing was staged either"
    );
}

#[test]
fn a_plane_whose_mode_is_commit_is_committed_and_the_remote_is_left_where_it_was() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "a save");
    assert!(
        said.contains("Not pushed: [plane] mode is commit (charter.toml)."),
        "{said}"
    );
    assert_eq!(ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(), "");
}

#[test]
fn a_pr_mode_whose_origin_is_on_no_forge_charter_knows_commits_and_says_so() {
    // A request mode opens its PR through the GitHub or GitLab adapter; on any other host a save
    // commits and goes no further, and the plane carries a notice rather than a block
    // (charter-app#295). The request modes against a forge are
    // `tests/a_pr_mode_save_keeps_one_pr_open_…`, where a stand-in `gh` answers: here nothing
    // may reach a real one.
    for mode in ["pr", "pr-merge"] {
        let fixture = Fixture::plane();
        run(
            &fixture.root,
            &[
                "remote",
                "add",
                "origin",
                "git@forge.example.invalid:acme/plane.git",
            ],
        );
        fixture.with_settings(&format!("[plane]\nmode = \"{mode}\"\n"));
        std::fs::write(fixture.root.join("work.md"), "work").unwrap();

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(fixture.head_subject(), "a save");
        assert!(said.contains("committed only"), "{said}");
        assert!(!said.contains("cannot open the pull request"), "{said}");
        let line = journal(&fixture.root).pop().expect("a journal line");
        assert_eq!(line["outcome"], "committed", "{mode}");
        let standing = standing(&fixture.root);
        assert_ne!(standing.stage, Stage::Blocked, "{mode}: {standing:?}");
        assert!(!standing.pushes, "{mode}");
        assert!(
            standing
                .notice
                .as_deref()
                .is_some_and(|why| why.contains("GitHub or GitLab")),
            "{mode}: {standing:?}"
        );
    }
}

#[test]
fn a_commit_left_unpushed_is_pushed_by_the_next_save_even_with_nothing_new_to_commit() {
    // What a launch's save is for (ADR 0051): the push quitting gave up on, or a commit an agent
    // made with plain git, is carried on — by a plane that names a mode. One that names none
    // keeps `charter save`'s recorded "Nothing to save".
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    fixture.with_settings("[plane]\nmode = \"push\"\n");
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "by an agent"]);
    assert_eq!(standing(&fixture.root).stage, Stage::Committed);

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: false,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("carrying on 1 commit"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "by an agent",
        "{said}"
    );
    assert_eq!(journal(&fixture.root).pop().unwrap()["outcome"], "saved");
    assert_eq!(standing(&fixture.root).stage, Stage::Saved);
}

#[test]
fn a_push_lands_on_the_target_branch_the_settings_name() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(&fixture.root, &["checkout", "-q", "-b", "trunk"]);
    fixture.with_settings("[plane]\nmode = \"push\"\nbranch = \"trunk\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed trunk via gh"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "trunk"]).trim(),
        "a save"
    );
    assert_eq!(ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(), "");
}

const SETTINGS_SIGN_CHILD: &str = "CHARTER_TEST_SETTINGS_SIGN_MARK";

#[test]
fn a_plane_that_says_sign_asks_the_signer_without_being_told_on_the_command_line() {
    // Re-run in a child whose HOME signs every commit through a stand-in that SIGNS and counts
    // (`testgit::home_that_signs`): the product's git keeps HOME, so run in this process the
    // test would hand the developer's own signer — a 1Password prompt — a fixture's commit.
    // The HOME's `commit.gpgsign = true` is the machine's default, and the repo turns it off,
    // so only `[plane] sign` can be what asked the signer.
    if let Some(ran) = std::env::var_os(SETTINGS_SIGN_CHILD) {
        let ran = PathBuf::from(ran);
        let fixture = Fixture::plane();
        run(&fixture.root, &["config", "commit.gpgsign", "false"]);
        fixture.with_settings("[plane]\nsign = true\n");
        std::fs::write(fixture.root.join("work.md"), "work").unwrap();

        let (code, said) = fixture.save(Request {
            root: &fixture.root,
            message: Some("signed by the settings"),
            sign: false,
            no_push: true,
            cwd: &fixture.root,
            provenance: None,
            for_a_chat: false,
        });

        assert_eq!(code, 0, "{said}");
        assert!(
            ask(&fixture.root, &["cat-file", "commit", "HEAD"]).contains("\ngpgsig "),
            "the commit is unsigned: {said}"
        );
        assert_eq!(
            std::fs::read_to_string(&ran)
                .unwrap_or_default()
                .lines()
                .count(),
            1
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let (home, ran) = crate::testgit::home_that_signs(&top);

    crate::testrun::rerun(
        &[
            "planegit::tests::a_plane_that_says_sign_asks_the_signer_without_being_told_on_the_command_line",
        ],
        &[
            (SETTINGS_SIGN_CHILD, ran.as_os_str()),
            ("HOME", home.as_os_str()),
        ],
    );
}

#[test]
fn a_save_with_no_message_says_what_changed_in_the_planes_own_words() {
    let fixture = Fixture::plane();
    for path in [
        "personas/steward/memory/a.md",
        "personas/steward/memory/b.md",
        "personas/_dispatch/2026-09.host.jsonl",
        "workspaces/ide/todos/t.json",
        "workspaces/ide/workspace.md",
        "inventory/repos.json",
    ] {
        let file = fixture.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        fixture.head_subject(),
        "charter save: 6 files (steward memory 2, dispatch 1, ide todos 1, ide workspace 1, \
         +1 more)"
    );
}

#[test]
fn one_file_is_one_file() {
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("personas/steward/memory/a.md"), "x").unwrap();
    let (_, said) = fixture.save(Request {
        root: &fixture.root,
        message: None,
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });
    assert_eq!(
        fixture.head_subject(),
        "charter save: 1 file (steward memory 1)",
        "{said}"
    );
}

// --------------------------------------------------------------------------------------- //
// the save journal (charter-app#293)                                                        //
// --------------------------------------------------------------------------------------- //

#[test]
fn every_save_attempt_is_one_line_of_the_journal_saying_how_it_ended() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    let _ = fixture.just_save(); // nothing left to save

    let lines = journal(&fixture.root);
    assert_eq!(lines.len(), 2, "{lines:?}");
    let saved = &lines[0];
    assert_eq!(saved["target"], "plane");
    assert_eq!(saved["trigger"], "cli");
    assert_eq!(saved["mode"], "push");
    assert_eq!(saved["files"], 1);
    assert_eq!(
        saved["commit"],
        ask(&fixture.root, &["rev-parse", "HEAD"]).trim(),
    );
    assert_eq!(saved["outcome"], "saved");
    assert!(saved["at"].as_f64().is_some_and(|at| at > 0.0));
    assert!(saved["ms"].as_u64().is_some());
    assert_eq!(lines[1]["outcome"], "skipped");
    assert_eq!(lines[1]["commit"], serde_json::Value::Null);
}

#[test]
fn a_secret_the_scan_caught_is_journalled_as_held_and_a_commit_mode_as_committed() {
    let fixture = Fixture::plane();
    std::fs::write(
        fixture.root.join("personas/steward/memory/m.md"),
        "token: ghp_0123456789abcdefghijklmnopqrstuvwxyz\n",
    )
    .unwrap();
    let _ = fixture.just_save();
    assert_eq!(journal(&fixture.root)[0]["outcome"], "held");

    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let _ = fixture.just_save();
    let line = &journal(&fixture.root)[0];
    assert_eq!(
        (line["mode"].as_str(), line["outcome"].as_str()),
        (Some("commit"), Some("committed"))
    );
}

#[test]
fn the_journal_keeps_its_newest_five_hundred_lines() {
    let fixture = Fixture::plane();
    let path = journal_path(&fixture.root);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old: String = (0..500).map(|n| format!("{{\"n\": {n}}}\n")).collect();
    std::fs::write(&path, old).unwrap();

    let _ = fixture.just_save();

    let lines = journal(&fixture.root);
    assert_eq!(lines.len(), 500);
    assert_eq!(lines[0]["n"], 1, "the oldest went");
    assert_eq!(lines[499]["outcome"], "skipped", "the newest came");
}

// --------------------------------------------------------------------------------------- //
// review of #331                                                                            //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_target_branch_that_is_not_the_one_checked_out_is_never_pushed_to_or_rebased_onto() {
    // Rebasing `main` onto a `trunk` that moved would replay main's history onto trunk and
    // rewrite the local main: nothing rewrites anyone's history (ADR 0051).
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    run(&bare, &["branch", "trunk", "main"]);
    let remote_trunk = ask(&bare, &["rev-parse", "trunk"]);
    fixture.with_settings("[plane]\nmode = \"push\"\nbranch = \"trunk\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        fixture.head_subject(),
        "a save",
        "committed on main: {said}"
    );
    assert!(
        said.contains(
            "Not pushed: this plane is on main, and [plane] branch is trunk (charter.toml)."
        ),
        "{said}"
    );
    assert!(!said.contains("remote moved"), "it rebased: {said}");
    assert_eq!(ask(&bare, &["rev-parse", "trunk"]), remote_trunk);
    let line = &journal(&fixture.root)[0];
    assert_eq!(line["outcome"], "blocked");
    assert_eq!(
        line["detail"],
        "this plane is on main, and [plane] branch is trunk"
    );
}

#[test]
fn the_alias_is_named_as_itself_when_it_decided_the_mode() {
    let fixture = Fixture::plane();
    fixture.with_settings("[memory]\nshare = \"commit\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let (_, said) = fixture.just_save();
    assert!(
        said.contains("Not pushed: [memory] share is commit (charter.toml)."),
        "{said}"
    );
}

#[test]
fn a_refusal_is_journalled_in_its_own_words() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "").unwrap();
    let mut said = String::new();
    let mut say = |line: Say| said.push_str(&format!("{line}\n"));
    let code = save(
        &Request {
            root: &root,
            message: None,
            sign: false,
            no_push: false,
            cwd: &root,
            provenance: None,
            for_a_chat: false,
        },
        &mut say,
    );
    assert_eq!(code, 1);
    let line = &journal(&root)[0];
    assert_eq!(line["outcome"], "failed");
    assert!(
        line["detail"]
            .as_str()
            .unwrap_or("")
            .contains("is not a git repository"),
        "{line}"
    );
}

#[test]
fn a_planes_push_names_its_commit_by_id() {
    // #4515: over a ref gone bad, `HEAD` can read as a push of nothing, which deletes the branch.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    let asked = crate::worktree::git::tally::asked(&fixture.root);
    let pushes: Vec<&Vec<String>> = asked
        .iter()
        .filter(|argv| argv.iter().any(|word| word == "push"))
        .collect();
    assert!(!pushes.is_empty(), "{asked:?}");
    for push in pushes {
        assert!(
            !push.iter().any(|word| word.starts_with("HEAD:")),
            "{push:?}"
        );
    }
}

#[test]
fn a_tag_called_as_the_branch_does_not_send_a_planes_push_to_a_branch_of_its_own() {
    // `rev-parse --abbrev-ref HEAD` answers `heads/main` here.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(&fixture.root, &["tag", "main"]);
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    let refs = run(&bare, &["for-each-ref", "--format=%(refname)"]);
    assert!(refs.lines().any(|name| name == "refs/heads/main"), "{refs}");
    assert!(!refs.contains("refs/heads/heads"), "{refs}");
}

const REFUSED_SIGN_CHILD: &str = "CHARTER_TEST_REFUSED_SIGN_MARK";

#[test]
fn a_save_asked_to_sign_whose_signer_refuses_commits_nothing_unsigned() {
    // Run in a child whose HOME's signer FAILS (`testgit::signing_home`), never the
    // developer's own. A save asked to sign — here by `[plane] sign` — that cannot sign stops:
    // an unsigned commit is exactly what the operator asked not to make.
    if std::env::var_os(REFUSED_SIGN_CHILD).is_some() {
        let fixture = Fixture::plane();
        fixture.with_a_remote();
        run(&fixture.root, &["config", "commit.gpgsign", "false"]);
        fixture.with_settings("[plane]\nsign = true\n");
        std::fs::write(fixture.root.join("work.md"), "work").unwrap();
        let before = fixture.commits();

        let (code, said) = fixture.just_save();

        assert_eq!(code, 1, "{said}");
        assert_eq!(
            fixture.commits(),
            before,
            "an unsigned commit was made: {said}"
        );
        assert!(said.contains("could not sign the commit"), "{said}");
        let line = &journal(&fixture.root)[0];
        assert_eq!(line["outcome"], "failed");
        assert!(
            line["detail"]
                .as_str()
                .unwrap_or("")
                .contains("could not sign"),
            "{line}"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().canonicalize().unwrap();
    let (home, ran) = crate::testgit::signing_home(&top);
    crate::testrun::rerun(
        &["planegit::tests::a_save_asked_to_sign_whose_signer_refuses_commits_nothing_unsigned"],
        &[
            (REFUSED_SIGN_CHILD, ran.as_os_str()),
            ("HOME", home.as_os_str()),
        ],
    );
}

// --------------------------------------------------------------------------------------- //
// where unsaved work sits: the Saving view's stage (charter-app#294)                        //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_plane_whose_work_is_on_the_remote_is_saved() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Saved, "{got:?}");
    assert_eq!(got.changed, Vec::<String>::new());
    assert_eq!(got.ahead, Some(0));
}

#[test]
fn a_changed_file_and_a_new_one_are_both_what_the_next_save_takes() {
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("README.md"), "two\n").unwrap();
    std::fs::write(fixture.root.join("personas/steward/memory/new.md"), "n").unwrap();

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Changed);
    assert_eq!(got.changed, ["README.md", "personas/steward/memory/new.md"]);
}

#[test]
fn a_commit_the_remote_does_not_have_is_committed_and_counted() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    std::fs::write(fixture.root.join("a.md"), "a").unwrap();
    let _ = fixture.just_save();
    // An agent's own commits, with plain git, on a plane whose saves push.
    for name in ["b.md", "c.md"] {
        std::fs::write(fixture.root.join(name), name).unwrap();
        run(&fixture.root, &["add", name]);
        run(&fixture.root, &["commit", "-q", "-m", name]);
    }

    let got = standing(&fixture.root);

    assert_eq!(
        (got.stage, got.ahead, got.pushes),
        (Stage::Committed, Some(2), true),
        "{got:?}"
    );
}

#[test]
fn a_push_that_conflicted_and_has_not_landed_since_is_blocked() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "conflict", "branch": "main", "head": "{}", "detail": "CONFLICT (content): Merge conflict in a.md"}}"#,
            head.trim()
        ),
    )
    .unwrap();

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Blocked);
    assert_eq!(
        got.blocked.as_deref(),
        Some("CONFLICT (content): Merge conflict in a.md")
    );
}

/// The remote-tracking branch at the commit the plane pushed, as a fetch of it would leave it.
fn tracks_what_it_pushed(fixture: &Fixture) {
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
}

/// A push record as a build before qw348 wrote every failed rebase: `conflict`, naming nothing.
fn a_conflict_that_names_nothing(fixture: &Fixture) {
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(push_record_path(&fixture.root).parent().unwrap()).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "conflict", "branch": "main", "head": "{}", "detail": ""}}"#,
            head.trim()
        ),
    )
    .unwrap();
}

#[test]
fn a_conflict_record_that_names_nothing_is_no_block_and_asks_for_a_save() {
    // qw382: the title bar read "Blocked: conflict" for good, and nothing was in conflict.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    a_conflict_that_names_nothing(&fixture);

    let got = standing(&fixture.root);

    assert_ne!(got.stage, Stage::Blocked, "{got:?}");
    assert_eq!(got.blocked, None);
    assert_eq!(got.push_failed.as_deref(), Some(STOPPED_EARLIER));
    assert!(!got.resolve_offered);
}

#[test]
fn a_real_conflict_record_names_its_files_and_offers_resolve() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(push_record_path(&fixture.root).parent().unwrap()).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "conflict", "branch": "main", "head": "{}", "detail": "the remote changed the same lines in: a.md", "conflicts": ["a.md"]}}"#,
            head.trim()
        ),
    )
    .unwrap();

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Blocked);
    assert_eq!(
        got.blocked.as_deref(),
        Some("the remote changed the same lines in: a.md")
    );
    assert_eq!(got.conflicts, vec!["a.md".to_string()]);
    assert!(got.resolve_offered);
}

/// A rebase of `main` onto a branch that changed README.md the other way, stopped on it.
fn a_rebase_stopped_on_a_conflict(fixture: &Fixture) {
    run(&fixture.root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(fixture.root.join("README.md"), "side\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "side"]);
    run(&fixture.root, &["checkout", "-q", "main"]);
    std::fs::write(fixture.root.join("README.md"), "main\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "main"]);
    let stopped = crate::testgit::run(&fixture.root, &["rebase", "side"]);
    assert!(!stopped.ok(), "the rebase stops on the conflict");
}

/// A merge of `side` into `main` stopped at the root on README.md, as a build from before
/// #5824 F7 left one.
fn a_merge_stopped_on_a_conflict(fixture: &Fixture) {
    run(&fixture.root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(fixture.root.join("README.md"), "side\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "side"]);
    run(&fixture.root, &["checkout", "-q", "main"]);
    std::fs::write(fixture.root.join("README.md"), "main\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "main"]);
    let stopped = crate::testgit::run(&fixture.root, &["merge", "--no-edit", "side"]);
    assert!(!stopped.ok(), "the merge stops on the conflict");
    assert!(fixture.root.join(".git/MERGE_HEAD").exists());
}

/// **A stop an older build left at the root is never carried on from the window** (#5824 F7):
/// Continue and Skip refuse and say why, and the stop is left exactly as it was.
#[test]
fn continue_and_skip_refuse_a_rebase_or_merge_an_older_build_left_at_the_root() {
    for stopped in [
        a_rebase_stopped_on_a_conflict,
        a_merge_stopped_on_a_conflict,
    ] {
        let fixture = Fixture::plane();
        stopped(&fixture);
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
        let before = gitstate::stopped(&fixture.root);

        for refused in [
            resolve_continue(&fixture, &["README.md"]),
            resolve::skip(&fixture.root),
        ] {
            assert!(
                refused_with(
                    &refused,
                    "from before purlis settled conflicts off to the side"
                ),
                "{refused:?}"
            );
        }

        assert_eq!(
            gitstate::stopped(&fixture.root),
            before,
            "the stop was touched"
        );
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
    }
}

/// **Abort puts a stop an older build left at the root away, in one step** (#5824 F7): `rebase
/// --abort` for a rebase, `merge --abort` for a merge, and the project is as it was before it.
#[test]
fn abort_puts_away_a_rebase_or_merge_an_older_build_left_at_the_root() {
    for stopped in [
        a_rebase_stopped_on_a_conflict,
        a_merge_stopped_on_a_conflict,
    ] {
        let fixture = Fixture::plane();
        stopped(&fixture);

        assert_eq!(resolve::abort(&fixture.root), resolve::Settled::Aborted);

        assert!(gitstate::stopped(&fixture.root).is_none());
        assert_eq!(
            run(&fixture.root, &["symbolic-ref", "HEAD"]).trim(),
            "refs/heads/main"
        );
        assert_eq!(
            ask(&fixture.root, &["log", "-1", "--format=%s"]).trim(),
            "main"
        );
        assert_eq!(
            std::fs::read_to_string(fixture.root.join("README.md")).unwrap(),
            "main\n"
        );
        assert!(matches!(
            resolve::abort(&fixture.root),
            resolve::Settled::Refused(_)
        ));
    }
}

/// git's untracked cache is built again once Abort has put the stop away, so a file made in the
/// second the last one was written is still seen.
#[test]
fn an_unsaved_file_made_in_the_second_the_index_was_written_is_seen_after_abort_at_the_root() {
    for stopped in [
        a_rebase_stopped_on_a_conflict,
        a_merge_stopped_on_a_conflict,
    ] {
        let fixture = Fixture::plane();
        twoclones::write(&fixture.root, "notes/kept.md", "kept\n");
        twoclones::commit(&fixture.root, "notes");
        stopped(&fixture);
        twoclones::made_in_the_indexs_second(&fixture.root, "notes/unsaved.md", "unsaved\n");

        assert_eq!(resolve::abort(&fixture.root), resolve::Settled::Aborted);

        let seen = changed_paths(&fixture.root).unwrap();
        assert!(seen.contains(&"notes/unsaved.md".to_owned()), "{seen:?}");
    }
}

#[test]
fn a_rebase_stopped_with_every_file_added_is_still_said_to_be_a_rebase() {
    // Review of qw382: with nothing left unmerged, the window offered a chat, which may not
    // continue a rebase in the plane root.
    let fixture = Fixture::plane();
    a_rebase_stopped_on_a_conflict(&fixture);
    std::fs::write(fixture.root.join("README.md"), "both\n").unwrap();
    run(&fixture.root, &["add", "README.md"]);

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Blocked, "{got:?}");
    assert!(got.conflicts.is_empty(), "{got:?}");
    assert_eq!(got.stopped_by, Some("rebase"));
    assert!(!got.resolve_offered);
}

#[test]
fn a_merge_stopped_on_a_conflict_is_said_to_be_a_merge() {
    let fixture = Fixture::plane();
    run(&fixture.root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(fixture.root.join("README.md"), "side\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "side"]);
    run(&fixture.root, &["checkout", "-q", "main"]);
    std::fs::write(fixture.root.join("README.md"), "main\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "main"]);
    assert!(!crate::testgit::run(&fixture.root, &["merge", "side"]).ok());

    let got = standing(&fixture.root);

    assert_eq!(got.stopped_by, Some("merge"));
    assert_eq!(got.conflicts, vec!["README.md".to_string()]);
}

#[test]
fn save_on_a_clean_plane_whose_push_stopped_retries_it_and_clears_the_record() {
    // qw382: a clean tree and no mode answered "Nothing to save", and the record held.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    a_conflict_that_names_nothing(&fixture);

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("Nothing to save"), "{said}");
    assert!(push_record(&fixture.root).is_none(), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "mine",
        "{said}"
    );
    assert_eq!(standing(&fixture.root).stage, Stage::Saved);
}

#[test]
fn save_on_a_clean_plane_whose_push_really_conflicts_records_the_files_today() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("theirs.md"), "mine, not theirs").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    a_conflict_that_names_nothing(&fixture);

    let (_, said) = fixture.just_save();

    let got = standing(&fixture.root);
    assert_eq!(got.stage, Stage::Blocked, "{said}");
    assert_eq!(
        got.blocked.as_deref(),
        Some("the remote changed the same lines in: theirs.md"),
        "{said}"
    );
    assert_eq!(got.conflicts, vec!["theirs.md".to_string()]);
    assert!(got.resolve_offered);
}

#[test]
fn the_windows_save_pushes_a_mode_less_planes_commits_the_remote_lacks() {
    // The dispatcher's ruling on qw382: Save in the window never says "nothing to save" while
    // the plane has commits its upstream lacks, whatever the mode.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);

    let (code, said) = pressed_save(&fixture);

    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("Nothing to save"), "{said}");
    assert!(said.contains("carrying on 1 commit"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "mine",
        "{said}"
    );
}

/// The window's Save, as the button presses it.
fn pressed_save(fixture: &Fixture) -> (u8, String) {
    let mut said = String::new();
    let code = save_as(
        &Request {
            root: &fixture.root,
            message: None,
            sign: false,
            no_push: false,
            cwd: &fixture.root,
            provenance: None,
            for_a_chat: false,
        },
        Trigger::Manual,
        &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        },
    );
    (code, said)
}

#[test]
fn after_an_update_clears_the_record_the_windows_save_pushes_what_it_replayed() {
    // Review of qw382: an Update on a mode-less plane deleted the record, and Save then said
    // "Nothing to save" with the replayed commit unpushed.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(push_record_path(&fixture.root).parent().unwrap()).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "conflict", "branch": "main", "head": "{}", "detail": "the remote changed the same lines in: mine.md", "conflicts": ["mine.md"]}}"#,
            head.trim()
        ),
    )
    .unwrap();
    run(
        &fixture.root,
        &[
            "fetch",
            "-q",
            &bare.display().to_string(),
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    );
    let plane = crate::planesave::Settings::read(&fixture.root).plane;
    let moved = update::bring_in(
        &fixture.root,
        &plane,
        "main",
        &forge::Caller::window(),
        WRITE,
        true,
        &mut |_: Say| {},
    );
    assert!(matches!(moved, Updated::Moved(_)), "{moved:?}");
    assert!(push_record(&fixture.root).is_none(), "the Update forgot it");

    let (code, said) = pressed_save(&fixture);

    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("Nothing to save"), "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "mine",
        "{said}"
    );
}

#[test]
fn a_clean_plane_with_no_record_still_has_nothing_to_save() {
    // `purlis save` keeps its recorded answer for a mode-less plane: the retry is for a push
    // that stopped, and the window's own press is the other reason to push.
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);

    let (_, said) = fixture.just_save();

    assert!(said.contains("Nothing to save"), "{said}");
}

#[test]
fn a_commit_waiting_on_its_pull_request_is_pushed_with_the_pr_open() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "branched", "branch": "main", "landed": "charter/abc", "url": "https://github.com/acme/plane/compare/charter/abc", "head": "{}"}}"#,
            head.trim()
        ),
    )
    .unwrap();

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::PrOpen);
    assert_eq!(
        got.pr.as_deref(),
        Some("https://github.com/acme/plane/compare/charter/abc")
    );
}

#[test]
fn a_plane_whose_save_stops_at_the_commit_is_saved_once_nothing_is_left_to_take() {
    // No remote at all: a save commits and can go no further, so nothing more is unsaved.
    let fixture = Fixture::plane();
    let got = standing(&fixture.root);
    assert_eq!((got.stage, got.pushes), (Stage::Saved, false), "{got:?}");

    // A remote, and a mode that stops at the commit.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    std::fs::write(fixture.root.join("a.md"), "a").unwrap();
    let _ = fixture.just_save();
    let got = standing(&fixture.root);
    assert_eq!((got.stage, got.pushes), (Stage::Saved, false), "{got:?}");
}

#[test]
fn commits_are_counted_against_the_target_branch_the_settings_name() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    run(&fixture.root, &["checkout", "-q", "-b", "trunk"]);
    fixture.with_settings("[plane]\nmode = \"push\"\nbranch = \"trunk\"\n");
    std::fs::write(fixture.root.join("a.md"), "a").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");

    let got = standing(&fixture.root);

    assert_eq!(
        (got.stage, got.ahead, got.branch.as_str()),
        (Stage::Saved, Some(0), "trunk")
    );
}

#[test]
fn a_plane_that_is_not_a_repository_is_blocked_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("charter.toml"), "").unwrap();
    let got = standing(dir.path());
    assert_eq!(got.stage, Stage::Blocked);
    assert_eq!(
        got.blocked.as_deref(),
        Some("this plane is not a git repository, so there is nothing to commit to")
    );
}

// --------------------------------------------------------------------------------------- //
// auto-save's view of the plane, and what comes in (charter-app#296)                        //
// --------------------------------------------------------------------------------------- //

#[test]
fn the_fingerprint_moves_when_what_is_unsaved_moves_and_only_then() {
    let fixture = Fixture::plane();
    let clean = fingerprint(&fixture.root);
    assert_eq!(
        fingerprint(&fixture.root),
        clean,
        "asked twice, nothing changed"
    );

    std::fs::write(fixture.root.join("a.md"), "one").unwrap();
    let first = fingerprint(&fixture.root);
    assert_ne!(first, clean);
    std::fs::write(fixture.root.join("a.md"), "one and more").unwrap();
    assert_ne!(
        fingerprint(&fixture.root),
        first,
        "the same file, written again"
    );
}

#[test]
fn commits_on_the_remote_are_counted_as_incoming_and_a_clean_tree_is_fast_forwarded() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let got = fetch(&fixture.root, true).expect("fetched");

    assert_eq!((got.behind, got.moved), (1, true), "{got:?}");
    assert_ne!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert!(
        fixture.root.join("theirs.md").is_file(),
        "their file is here now"
    );
    assert_eq!(standing(&fixture.root).behind, Some(0));
}

#[test]
fn a_fetch_keeps_the_upstream_commit_the_remote_named_where_no_chat_writes() {
    // #2156: what the team's off is checked against is the remote's answer to purlis's own
    // fetch, kept in this machine's config home, never a ref in the clone.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    let theirs = ask(&bare, &["rev-parse", "refs/heads/main"])
        .trim()
        .to_owned();

    fetch(&fixture.root, false).expect("fetched");
    assert_eq!(
        crate::sandbox::local::fetched_upstream(&fixture.root).as_deref(),
        Some(theirs.as_str())
    );

    // A remote-tracking ref moved in the clone is not what was fetched.
    let mine = ask(&fixture.root, &["rev-parse", "HEAD"]).trim().to_owned();
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", &mine],
    );
    assert_eq!(
        crate::sandbox::local::fetched_upstream(&fixture.root).as_deref(),
        Some(theirs.as_str())
    );
}

#[test]
fn a_tree_with_work_in_it_is_told_what_is_incoming_and_never_moved() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let got = fetch(&fixture.root, true).expect("fetched");

    assert_eq!((got.behind, got.moved), (1, false), "{got:?}");
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert_eq!(standing(&fixture.root).behind, Some(1));
}

#[test]
fn quitting_commits_at_once_and_gives_a_push_that_never_answers_only_its_bound() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    std::fs::create_dir_all(bare.join("hooks")).unwrap();
    // A remote that takes the push and never answers. Quitting leaves that push running, as
    // it says, so the test ends the hook itself, by the id the hook wrote: the push then
    // fails and goes. Once only: the push that is tried again after it is refused at once.
    let hook_said = bare.join("the-hook-that-never-answers");
    let ends = stand_in::Ends::named_in(&hook_said);
    stand_in::program(
        &bare,
        "hooks/pre-receive",
        &format!(
            "#!/bin/sh\n[ -e '{0}' ] && exit 1\necho $$ > '{0}.part'\nmv '{0}.part' '{0}'\n\
             exec sleep 30\n",
            hook_said.display()
        ),
    );
    fixture.with_settings("[plane]\nmode = \"push\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let before = fixture.commits();

    let started = std::time::Instant::now();
    let got = crate::autosave::at_quit(&fixture.root, Duration::from_secs(2));
    let took = started.elapsed();

    assert!(took < Duration::from_secs(6), "quit waited {took:?}");
    assert_eq!(got, crate::autosave::AtQuit::CommittedPushStillRunning);
    assert_eq!(fixture.commits(), before + 1, "the work was committed");
    assert_eq!(journal(&fixture.root)[0]["trigger"], "quit");
    let hook = stand_in::pid_named_in(&hook_said, Duration::from_secs(5));
    drop(ends);
    #[cfg(unix)]
    if let Some(hook) = hook {
        assert!(
            stand_in::is_gone(hook, Duration::from_secs(10)),
            "the test left its own hook running"
        );
    }
    #[cfg(not(unix))]
    let _ = hook;
}

#[test]
fn quitting_a_plane_with_nothing_to_save_or_auto_save_off_does_nothing() {
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"push\"\n");
    assert_eq!(
        crate::autosave::at_quit(&fixture.root, Duration::from_secs(2)),
        crate::autosave::AtQuit::Nothing
    );

    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"push\"\nautosave = false\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let before = fixture.commits();
    assert_eq!(
        crate::autosave::at_quit(&fixture.root, Duration::from_secs(2)),
        crate::autosave::AtQuit::Nothing
    );
    assert_eq!(fixture.commits(), before);
}

#[test]
fn with_auto_save_off_incoming_commits_are_counted_and_never_pulled() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let got = fetch(&fixture.root, false).expect("fetched");

    assert_eq!((got.behind, got.moved), (1, false), "{got:?}");
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
}

// --------------------------------------------------------------------------------------- //
// `charter save --pull`: the app's incoming path, asked for from a terminal (#375)          //
// --------------------------------------------------------------------------------------- //

impl Fixture {
    fn pull(&self) -> (u8, String) {
        let mut said = String::new();
        let mut say = |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        };
        let code = super::pull(&self.root, &mut say);
        (code, said)
    }
}

#[test]
fn a_pull_brings_incoming_commits_into_a_clean_tree_and_says_how_many() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();

    let (code, said) = fixture.pull();

    assert_eq!(code, 0, "{said}");
    assert!(fixture.root.join("theirs.md").is_file(), "{said}");
    assert!(said.contains("Brought in 1 incoming commit"), "{said}");
}

#[test]
fn a_pull_with_nothing_incoming_says_so() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );

    let (code, said) = fixture.pull();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Nothing incoming"), "{said}");
}

#[test]
fn a_pull_into_a_tree_with_work_in_it_leaves_it_and_says_why_without_failing() {
    // The save that follows commits the work; a pull is not what may cost it.
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let (code, said) = fixture.pull();

    assert_eq!(code, 0, "{said}");
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert!(said.contains("1 incoming commit not brought in"), "{said}");
    assert!(said.contains("unsaved changes"), "{said}");
}

#[test]
fn a_pull_into_a_tree_with_conflicts_is_refused_and_names_them() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    // A merge of two sides that both changed README.md, stopped on its conflict.
    run(&fixture.root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(fixture.root.join("README.md"), "side\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "side"]);
    run(&fixture.root, &["checkout", "-q", "main"]);
    std::fs::write(fixture.root.join("README.md"), "main\n").unwrap();
    run(&fixture.root, &["commit", "-q", "-am", "main"]);
    let _ = crate::testgit::run(&fixture.root, &["merge", "side"]);
    assert!(fixture.root.join(".git/MERGE_HEAD").exists());
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let (code, said) = fixture.pull();

    assert_eq!(code, 1, "{said}");
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert!(said.contains("conflict"), "{said}");
    assert!(said.contains("README.md"), "{said}");
}

#[test]
fn a_pull_with_nowhere_to_fetch_from_fails_in_words() {
    let fixture = Fixture::plane();
    let (code, said) = fixture.pull();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("origin is not on a forge purlis knows"),
        "{said}"
    );
}

// --------------------------------------------------------------------------------------- //
// review of #335                                                                            //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_push_that_failed_leaves_the_plane_committed_and_says_why_rather_than_blocked() {
    // Offline is not blocked: auto-save tries again later, and a conflict is what stops it.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(fixture.root.join(".charter")).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        format!(
            r#"{{"outcome": "failed", "branch": "main", "head": "{}", "detail": "Could not resolve host: github.com"}}"#,
            head.trim()
        ),
    )
    .unwrap();

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Committed, "{got:?}");
    assert_eq!(got.blocked, None);
    assert_eq!(
        got.push_failed.as_deref(),
        Some("Could not resolve host: github.com")
    );
}

#[test]
fn a_second_save_of_a_plane_while_one_runs_is_refused_and_leaves_no_journal_line() {
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let running = Claim::of(&fixture.root).expect("the first save");
    let before = fixture.commits();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("A save of this plane is already running"),
        "{said}"
    );
    assert_eq!(fixture.commits(), before);
    assert!(journal(&fixture.root).is_empty());
    drop(running);
    assert_eq!(
        fixture.just_save().0,
        0,
        "the next save, once the first is done"
    );
}

/// Another process's hold on the plane's save lock: a lock taken through a file of its own,
/// as `flock` sees another process's (#2002).
fn held_elsewhere(root: &Path) -> std::fs::File {
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".git").join(SAVE_LOCK))
        .expect("the lock file opens");
    lock.try_lock().expect("nobody holds it yet");
    lock
}

#[test]
fn a_save_another_process_is_running_refuses_a_second_and_the_next_one_goes_ahead() {
    // The window's Save, `purlis save` in a terminal and the session host's auto-save are
    // three processes: each claims the plane through a lock in its git directory.
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let elsewhere = held_elsewhere(&fixture.root);
    let before = fixture.commits();

    assert!(
        Claim::of(&fixture.root).is_none(),
        "the plane was claimed twice"
    );
    let (code, said) = fixture.just_save();
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("A save of this plane is already running"),
        "{said}"
    );
    assert_eq!(fixture.commits(), before);

    drop(elsewhere);
    assert_eq!(
        fixture.just_save().0,
        0,
        "the next save, once the other is done"
    );
}

#[test]
fn a_claim_holds_the_plane_against_every_other_process_until_it_is_let_go_of() {
    let fixture = Fixture::plane();
    let claim = Claim::of(&fixture.root).expect("nobody holds it");

    let other = std::fs::OpenOptions::new()
        .write(true)
        .open(fixture.root.join(".git").join(SAVE_LOCK))
        .expect("the claim's lock file is in the git directory");
    assert!(
        matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "another process could save while this one holds the claim"
    );

    drop(claim);
    other.try_lock().expect("let go of with the claim");
}

/// Whether another process could take the plane's save lock now: a lock taken through a file
/// of its own, as `flock` sees another process's, and let go of at once.
fn free_elsewhere(root: &Path) -> bool {
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".git").join(SAVE_LOCK))
        .expect("the lock file opens");
    let free = lock.try_lock().is_ok();
    if free {
        lock.unlock().expect("let go of");
    }
    free
}

#[test]
fn two_claims_of_one_repository_in_one_process_share_its_lock_until_the_last_lets_go() {
    // A claim nested in another, of the same repository reached by another spelling, is this
    // process's own rule to settle, as it was before the lock: the two share it.
    let fixture = Fixture::plane();
    let link = fixture
        .root
        .parent()
        .unwrap()
        .join("the-plane-through-a-link");
    std::os::unix::fs::symlink(&fixture.root, &link).unwrap();
    let outer = Claim::of(&fixture.root).expect("nobody holds it");

    let nested = Claim::of(&link).expect("the nested claim shares this process's lock");
    assert!(!free_elsewhere(&fixture.root));

    drop(nested);
    assert!(
        !free_elsewhere(&fixture.root),
        "the nested claim let go of the outer one's lock"
    );
    drop(outer);
    assert!(
        free_elsewhere(&fixture.root),
        "the lock outlived its claims"
    );
}

#[test]
fn a_fetch_that_fails_lets_go_of_the_plane_for_every_other_process() {
    // No remote to fetch from: the fetch answers an error, and its claim goes with it.
    let fixture = Fixture::plane();

    assert!(fetch(&fixture.root, true).is_err());

    assert!(
        free_elsewhere(&fixture.root),
        "the failed fetch kept the lock"
    );
    assert!(Claim::of(&fixture.root).is_some());
}

#[test]
fn a_save_then_a_fetch_in_one_process_each_take_the_plane_in_turn() {
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");

    assert!(
        fetch(&fixture.root, true).is_ok(),
        "the save kept the plane"
    );
}

#[test]
fn a_fetch_waits_its_turn_behind_a_running_save() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let running = Claim::of(&fixture.root).expect("a save");
    assert!(fetch(&fixture.root, true).is_err());
    drop(running);
    assert!(fetch(&fixture.root, true).is_ok());
}

#[test]
fn reading_where_unsaved_work_sits_never_writes_the_index_a_save_needs() {
    // A plain `git status` refreshes stale stat data and writes `.git/index` under
    // `index.lock` — which a save's `git add -A` landing at that moment failed on, from the
    // title bar asking every ten seconds. The read must be read-only.
    let fixture = Fixture::plane();
    let index = fixture.root.join(".git/index");
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&index)
        .unwrap()
        .set_modified(old)
        .unwrap();
    // A tracked file whose stat data no longer matches the index: a refresh would rewrite it.
    // Its mtime is set, not left to the write: git compares whole seconds, so a rewrite in the
    // second the fixture committed in matched, and this test only saw a refresh when the
    // commit and the rewrite straddled a second — about one run in twenty under load.
    let readme = fixture.root.join("README.md");
    std::fs::write(&readme, "one\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&readme)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let before = std::fs::metadata(&index).unwrap().modified().unwrap();

    let _ = standing(&fixture.root);

    assert_eq!(
        std::fs::metadata(&index).unwrap().modified().unwrap(),
        before
    );
}

// --------------------------------------------------------------------------------------- //
// the blocked state and its ways out (charter-app#295)                                      //
// --------------------------------------------------------------------------------------- //

#[test]
fn two_machines_appending_to_one_log_and_index_union_the_log_and_rebuild_the_index() {
    let fixture = Fixture::plane();
    // The rules `init` writes, committed as a plane carries them.
    crate::scaffold::ensure_gitattributes(&fixture.root.join(".gitattributes")).unwrap();
    std::fs::create_dir_all(fixture.root.join("personas/_dispatch")).unwrap();
    std::fs::write(
        fixture.root.join("personas/_dispatch/2026-09.a.jsonl"),
        "{\"n\":0}\n",
    )
    .unwrap();
    std::fs::write(
        fixture.root.join("personas/steward/memory/MEMORY.md"),
        "- [one](one.md)\n",
    )
    .unwrap();
    // The memories the index names, here and on each machine below (one.md, theirs.md,
    // mine.md): a save rebuilds the index from the memory files the merged tree holds, and a
    // rebuilt index lists only memories that exist (#5824 F4, #5864). An index line with no
    // file behind it would be dropped, not kept.
    std::fs::write(
        fixture.root.join("personas/steward/memory/one.md"),
        "# one\n",
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(
        &fixture.root,
        &["commit", "-q", "-m", "the rules and the files"],
    );
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );

    // Somebody else appends to both and pushes first.
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    append(
        &theirs.join("personas/_dispatch/2026-09.a.jsonl"),
        "{\"n\":1}\n",
    );
    append(
        &theirs.join("personas/steward/memory/MEMORY.md"),
        "- [theirs](theirs.md)\n",
    );
    std::fs::write(
        theirs.join("personas/steward/memory/theirs.md"),
        "# theirs\n",
    )
    .unwrap();
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-am", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);

    // This machine appends to the same two files, and saves.
    append(
        &fixture.root.join("personas/_dispatch/2026-09.a.jsonl"),
        "{\"n\":2}\n",
    );
    append(
        &fixture.root.join("personas/steward/memory/MEMORY.md"),
        "- [mine](mine.md)\n",
    );
    std::fs::write(
        fixture.root.join("personas/steward/memory/mine.md"),
        "# mine\n",
    )
    .unwrap();
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed main"), "{said}");
    let index =
        std::fs::read_to_string(fixture.root.join("personas/steward/memory/MEMORY.md")).unwrap();
    assert!(
        index.contains("theirs.md") && index.contains("mine.md"),
        "{index}"
    );
}

#[test]
fn a_push_mode_replay_rebuilds_a_memory_index_both_machines_added_to_with_no_union_rule() {
    let fixture = Fixture::plane();
    // No `.gitattributes`: nothing merges the index by lines.
    let store = fixture.root.join("personas/steward/memory");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("one.md"), "# One\n").unwrap();
    std::fs::write(
        store.join("MEMORY.md"),
        "# Memory Index\n\n- [One](one.md)\n",
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "one memory"]);
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );

    // Somebody else remembers something and pushes first.
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    let their_store = theirs.join("personas/steward/memory");
    std::fs::write(their_store.join("theirs.md"), "# Theirs\n").unwrap();
    append(&their_store.join("MEMORY.md"), "- [Theirs](theirs.md)\n");
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-m", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);

    // This machine remembers something else, and saves.
    std::fs::write(store.join("mine.md"), "# Mine\n").unwrap();
    append(&store.join("MEMORY.md"), "- [Mine](mine.md)\n");
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed main"), "{said}");
    let index = std::fs::read_to_string(store.join("MEMORY.md")).unwrap();
    assert!(!index.contains("<<<<<<<"), "{index}");
    for memory in ["one.md", "theirs.md", "mine.md"] {
        assert_eq!(index.matches(memory).count(), 1, "{memory} in {index}");
    }
}

/// A memory store this machine removed stays removed after a push-mode replay (#5864 review):
/// the replay leaves its index out rather than writing a bare header back.
#[test]
fn a_push_mode_replay_keeps_a_removed_memory_store_removed() {
    let fixture = Fixture::plane();
    let store = fixture.root.join("personas/devops/memory");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("one.md"), "# One\n").unwrap();
    std::fs::write(
        store.join("MEMORY.md"),
        "# Memory Index\n\n- [One](one.md)\n",
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "one memory"]);
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );

    // Somebody else changes something else and pushes first.
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    std::fs::write(theirs.join("notes.md"), "theirs\n").unwrap();
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-m", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);

    // This machine removes the persona's memory, and saves.
    run(&fixture.root, &["rm", "-q", "-r", "personas/devops"]);
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed main"), "{said}");
    assert!(!store.join("MEMORY.md").exists());
    let tree = run(&fixture.root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!tree.contains("personas/devops"), "{tree}");
}

/// **Both sides' extra rules survive a replay** (#5864 review): where the remote and this
/// machine each added a rule this build does not write to the `.gitattributes` block, a
/// push-mode replay keeps both, not only the local pick's.
#[test]
fn a_rule_only_the_remote_holds_survives_a_replay_where_both_sides_changed_the_block() {
    let fixture = Fixture::plane();
    let rules = fixture.root.join(".gitattributes");
    crate::scaffold::ensure_gitattributes(&rules).unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "the rules"]);
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    // A rule added on the block's last rule line, as a newer build would.
    let with_rule = |path: &Path, rule: &str| {
        let text = std::fs::read_to_string(path).unwrap();
        let last = "sessions/index.md merge=union\n";
        let at = text.rfind(last).unwrap() + last.len();
        std::fs::write(path, format!("{}{rule}\n{}", &text[..at], &text[at..])).unwrap();
    };

    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    with_rule(&theirs.join(".gitattributes"), "theirs/*.jsonl merge=union");
    run(&theirs, &["commit", "-q", "-am", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);

    with_rule(&rules, "mine/*.jsonl merge=union");
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Pushed main"), "{said}");
    let text = std::fs::read_to_string(&rules).unwrap();
    assert!(!text.contains("<<<<<<<"), "{text}");
    for rule in ["theirs/*.jsonl merge=union", "mine/*.jsonl merge=union"] {
        assert_eq!(text.matches(rule).count(), 1, "{rule} in {text}");
    }
}

fn append(path: &Path, text: &str) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}

#[test]
fn a_conflict_names_the_files_it_is_in() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    std::fs::write(fixture.root.join("notes.md"), "base\n").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "base"]);
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    std::fs::write(theirs.join("notes.md"), "theirs\n").unwrap();
    run(&theirs, &["commit", "-q", "-am", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);
    std::fs::write(fixture.root.join("notes.md"), "mine\n").unwrap();

    let (_, said) = fixture.just_save();

    let got = standing(&fixture.root);
    assert_eq!(got.stage, Stage::Blocked, "{said}");
    assert_eq!(got.conflicts, ["notes.md"], "{got:?}");
}

#[test]
fn a_file_the_secret_scan_held_back_is_named_and_blocks_nothing_until_a_clean_save() {
    let fixture = Fixture::plane();
    let note = "personas/steward/memory/m.md";
    std::fs::write(
        fixture.root.join(note),
        "token: ghp_0123456789abcdefghijklmnopqrstuvwxyz\n",
    )
    .unwrap();
    let _ = fixture.just_save();

    let got = standing(&fixture.root);
    assert_eq!(got.stage, Stage::Changed, "{got:?}");
    assert_eq!(got.blocked, None, "{got:?}");
    assert_eq!(held_paths(&fixture), [note]);

    std::fs::write(fixture.root.join(note), "clean\n").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    let got = standing(&fixture.root);
    assert!(got.held.is_empty(), "{got:?}");
    assert!(
        !matches!(got.stage, Stage::Changed | Stage::Blocked),
        "{got:?}"
    );
}

#[test]
fn a_pr_mode_on_a_remote_no_forge_adapter_serves_keeps_committing_and_says_why_it_goes_no_further()
{
    // Not blocked: auto-save pauses on blocked, and a commit is still what a save can do here.
    let fixture = Fixture::plane();
    run(
        &fixture.root,
        &["remote", "add", "origin", "git@git.corp:team/plane.git"],
    );
    fixture.with_settings("[plane]\nmode = \"pr\"\n");

    let got = standing(&fixture.root);

    assert_ne!(got.stage, Stage::Blocked);
    assert_eq!(
        got.notice.as_deref(),
        Some(
            "[plane] mode is pr, and this plane's origin is not a GitHub or GitLab forge purlis knows, so a save goes no further than a commit"
        )
    );
}

#[test]
fn a_memory_file_deleted_is_saved_because_a_deletion_carries_no_secret() {
    // charter-app#301 found it: going LOCAL untracks a workspace's memory, and the secret
    // guard asked the index for a file the save was deleting — "could not read what is
    // staged" — and refused every save that removed a memory.
    let fixture = Fixture::plane();
    std::fs::write(
        fixture.root.join("personas/steward/memory/old.md"),
        "an old note\n",
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "a memory"]);
    std::fs::remove_file(fixture.root.join("personas/steward/memory/old.md")).unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(ask(&fixture.root, &["status", "--porcelain"]), "");
}

#[test]
fn a_block_resolved_by_hand_clears_without_a_save() {
    // A secret the scan caught: held back while the file is there, not once it is gone. It blocks
    // nothing else, so the plane has unsaved work and is not blocked.
    let fixture = Fixture::plane();
    let leak = fixture.root.join("personas/steward/memory/m.md");
    std::fs::write(&leak, "token: ghp_0123456789abcdefghijklmnopqrstuvwxyz\n").unwrap();
    let _ = fixture.just_save();
    let got = standing(&fixture.root);
    assert_eq!(got.stage, Stage::Changed, "{got:?}");
    assert_eq!(got.held.len(), 1, "{got:?}");
    std::fs::remove_file(&leak).unwrap();
    assert!(standing(&fixture.root).held.is_empty());

    // The plane on another branch than [plane] branch: blocked while it is, not after.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    fixture.with_settings("[plane]\nmode = \"push\"\nbranch = \"trunk\"\n");
    let got = standing(&fixture.root);
    assert_eq!(got.stage, Stage::Blocked, "{got:?}");
    assert_eq!(
        got.blocked.as_deref(),
        Some("this plane is on main, and [plane] branch is trunk")
    );
    run(&fixture.root, &["checkout", "-q", "-b", "trunk"]);
    assert_ne!(standing(&fixture.root).stage, Stage::Blocked);
}

// --------------------------------------------------------------------------------------- //
// a tree git stopped part-way through something is never saved (#433)                       //
// --------------------------------------------------------------------------------------- //

impl Fixture {
    /// README.md changed on `side` and on `main` both, with HEAD on `main`.
    fn diverged(&self) {
        run(&self.root, &["checkout", "-q", "-b", "side"]);
        std::fs::write(self.root.join("README.md"), "side\n").unwrap();
        run(&self.root, &["commit", "-q", "-am", "side"]);
        run(&self.root, &["checkout", "-q", "main"]);
        std::fs::write(self.root.join("README.md"), "main\n").unwrap();
        run(&self.root, &["commit", "-q", "-am", "main"]);
    }

    /// Save, and assert it was refused as blocked with nothing staged or committed.
    fn refused(&self, words: &str) -> String {
        let head = ask(&self.root, &["rev-parse", "HEAD"]);
        let staged = ask(&self.root, &["diff", "--cached", "--name-only"]);
        let unmerged = ask(&self.root, &["diff", "--name-only", "--diff-filter=U"]);

        let (code, said) = self.just_save();

        assert_eq!(code, 1, "{said}");
        assert!(said.contains("Not saved"), "{said}");
        assert!(said.contains(words), "{said}");
        assert_eq!(ask(&self.root, &["rev-parse", "HEAD"]), head, "{said}");
        assert_eq!(
            ask(&self.root, &["diff", "--cached", "--name-only"]),
            staged,
            "nothing staged: {said}"
        );
        assert_eq!(
            ask(&self.root, &["diff", "--name-only", "--diff-filter=U"]),
            unmerged,
            "a conflict is still one: {said}"
        );
        let last = journal(&self.root).pop().expect("journalled");
        assert_eq!(last["outcome"], "blocked", "{last}");
        assert!(
            last["detail"].as_str().unwrap_or("").contains(words),
            "{last}"
        );
        let got = standing(&self.root);
        assert_eq!(got.stage, Stage::Blocked, "{got:?}");
        assert!(
            got.blocked.as_deref().unwrap_or("").contains(words),
            "{got:?}"
        );
        said
    }
}

#[test]
fn a_save_in_a_conflicted_merge_is_refused_and_commits_no_markers() {
    let fixture = Fixture::plane();
    fixture.diverged();
    std::fs::write(fixture.root.join("mine.md"), "mine\n").unwrap();
    let _ = crate::testgit::run(&fixture.root, &["merge", "side"]);
    assert!(fixture.root.join(".git/MERGE_HEAD").exists());

    let said = fixture.refused("git merge --abort");

    assert!(said.contains("README.md"), "{said}");
    assert_eq!(
        standing(&fixture.root).conflicts,
        vec!["README.md".to_string()]
    );
    let committed = ask(&fixture.root, &["show", "HEAD:README.md"]);
    assert!(!committed.contains("<<<<<<<"), "{committed}");
}

/// The index of a merge stopped part-way is the person's: a file they staged there that holds a
/// secret stays staged, and nothing is committed or pushed.
#[test]
fn a_save_in_a_stopped_merge_leaves_what_the_person_staged_and_commits_nothing() {
    let fixture = Fixture::plane();
    fixture.diverged();
    let _ = crate::testgit::run(&fixture.root, &["merge", "side"]);
    assert!(fixture.root.join(".git/MERGE_HEAD").exists());
    let secret = ["pass", "word: hunter", "2is\n"].concat();
    std::fs::write(fixture.root.join("mine.md"), &secret).unwrap();
    run(&fixture.root, &["add", "mine.md"]);
    let index = ask(&fixture.root, &["ls-files", "--stage"]);
    let refs = ask(
        &fixture.root,
        &["for-each-ref", "refs/heads", "refs/remotes"],
    );

    let said = fixture.refused("git merge --abort");

    assert!(index.contains("mine.md"), "{index}");
    assert_eq!(
        ask(&fixture.root, &["ls-files", "--stage"]),
        index,
        "{said}"
    );
    assert_eq!(
        ask(
            &fixture.root,
            &["for-each-ref", "refs/heads", "refs/remotes"]
        ),
        refs,
        "{said}"
    );
}

#[test]
fn a_save_while_a_rebase_is_stopped_part_way_is_refused() {
    let fixture = Fixture::plane();
    fixture.diverged();
    let _ = crate::testgit::run(&fixture.root, &["rebase", "side"]);

    fixture.refused("git rebase --continue");
}

#[test]
fn a_save_while_a_revert_is_stopped_is_refused() {
    let fixture = Fixture::plane();
    fixture.diverged();
    // Reverting `main~1` ("one") conflicts with `main`, which changed the line it added.
    let _ = crate::testgit::run(&fixture.root, &["revert", "--no-edit", "main~1"]);
    assert!(fixture.root.join(".git/REVERT_HEAD").exists());

    fixture.refused("git revert --abort");
}

#[test]
fn a_save_during_a_bisect_is_refused() {
    let fixture = Fixture::plane();
    run(&fixture.root, &["bisect", "start"]);
    std::fs::write(fixture.root.join("work.md"), "work\n").unwrap();

    fixture.refused("git bisect reset");
}

#[test]
fn once_the_merge_is_finished_the_save_goes_ahead() {
    let fixture = Fixture::plane();
    fixture.diverged();
    let _ = crate::testgit::run(&fixture.root, &["merge", "side"]);
    fixture.refused("git merge --abort");
    std::fs::write(fixture.root.join("README.md"), "both\n").unwrap();
    run(&fixture.root, &["add", "README.md"]);
    run(&fixture.root, &["commit", "-q", "--no-edit"]);
    std::fs::write(fixture.root.join("work.md"), "work\n").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("after"),
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });

    assert_eq!(code, 0, "{said}");
    assert_eq!(fixture.head_subject(), "after");
    assert_ne!(standing(&fixture.root).stage, Stage::Blocked);
}

#[test]
fn aborting_the_merge_by_hand_clears_the_planes_block_at_once() {
    let fixture = Fixture::plane();
    fixture.diverged();
    let _ = crate::testgit::run(&fixture.root, &["merge", "side"]);
    fixture.refused("git merge --abort");

    run(&fixture.root, &["merge", "--abort"]);

    let got = standing(&fixture.root);
    assert_ne!(got.stage, Stage::Blocked, "{got:?}");
    assert!(got.conflicts.is_empty(), "{got:?}");
}

// --------------------------------------------------------------------------------------- //
// the small answers the rest is built from (#464)                                           //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_stage_is_named_by_the_word_the_window_reads() {
    // `app/src/saving.ts` switches on these strings; a stage the window cannot name is shown
    // as nothing at all.
    let words: Vec<&str> = [
        Stage::Blocked,
        Stage::Changed,
        Stage::Committed,
        Stage::PrOpen,
        Stage::Saved,
    ]
    .into_iter()
    .map(Stage::word)
    .collect();
    assert_eq!(
        words,
        ["blocked", "changed", "committed", "pr-open", "saved"]
    );
}

#[test]
fn a_message_naming_every_group_it_has_counts_none_as_more() {
    let staged: Vec<String> = [
        "personas/steward/memory/a.md",
        "personas/_dispatch/b.jsonl",
        "workspaces/ide/todos/c.md",
        "README.md",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        summary(&staged, "charter"),
        "charter save: 4 files (README.md 1, dispatch 1, ide todos 1, steward memory 1)"
    );
}

#[test]
fn a_save_counts_skill_changes_by_the_skill_they_are_of() {
    let staged: Vec<String> = [
        "skills/deploy/SKILL.md",
        "skills/deploy.toml",
        "workspaces/ops/skills/review/SKILL.md",
        "personas/steward/skills/triage/scripts/run.sh",
        "workspaces/ops/todos/c.md",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        summary(&staged, "purlis"),
        "purlis save: 5 files (skill deploy 2, ops skill review 1, ops todos 1, steward skill \
         triage 1)"
    );
}

#[test]
fn the_signers_words_are_kept_and_gits_progress_hints_and_bare_prefixes_are_not() {
    let err = "Rebasing (1/1)\rerror: gpg failed to sign the data\n\
               \n\
               hint: Could not execute the todo command\n\
               error:\n\
               error: failed to write commit object\n";
    assert_eq!(signer_said(err), "gpg failed to sign the data");
    assert_eq!(
        signer_said("hint: nothing but a hint\nfailed to write commit object"),
        "the signer gave no reason"
    );
}

#[test]
fn a_claim_asked_for_within_a_bound_is_had_once_its_holder_lets_go_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let held = Claim::of(&root).expect("nobody holds it yet");
    assert!(
        Claim::within(&root, Duration::from_millis(120)).is_none(),
        "a claim still held when the bound runs out is not had"
    );
    let letting_go = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(held);
    });
    let started = std::time::Instant::now();
    let had = Claim::within(&root, Duration::from_secs(10));
    letting_go.join().unwrap();
    assert!(had.is_some(), "the holder let go well inside the bound");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "it waited {:?} for a claim let go after 150 ms",
        started.elapsed()
    );
}

#[test]
fn the_push_record_is_stamped_with_the_time_it_is_now() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let stamped = now();
    assert!(
        (stamped - before).abs() < 60.0,
        "stamped {stamped}, and it is {before}"
    );
}

// ------------------------------------------------------------------------------------------ //
// One shared standing per plane (FD-11, #651).
// ------------------------------------------------------------------------------------------ //

/// How many files the shared-standing fixture holds: a few thousand by default, and the 300,000
/// of the ticket's monorepo when `CHARTER_STANDING_FILES` says so (`stress.yml`).
fn fixture_files() -> usize {
    std::env::var("CHARTER_STANDING_FILES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(2_000)
}

/// A plane holding `files` committed files in directories of a thousand, and one changed.
fn a_large_plane(files: usize) -> Fixture {
    let fixture = Fixture::plane();
    for n in 0..files {
        let dir = fixture.root.join(format!("tree/{:04}", n / 1000));
        if n % 1000 == 0 {
            std::fs::create_dir_all(&dir).unwrap();
        }
        std::fs::write(dir.join(format!("{n}.txt")), "x\n").unwrap();
    }
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "many"]);
    std::fs::write(fixture.root.join("README.md"), "changed\n").unwrap();
    fixture
}

/// `calls` callers on `threads` threads at once, each asking `ask` of the plane.
fn at_once(threads: usize, calls: usize, ask: &(dyn Fn() + Sync)) {
    let start = std::sync::Barrier::new(threads);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                start.wait();
                for _ in 0..calls {
                    ask();
                }
            });
        }
    });
}

#[test]
fn pollers_at_once_without_the_shared_standing_run_git_in_the_plane_side_by_side() {
    // The measurement's own control: the four pollers each reading the standing for itself
    // overlap in one repo, which is what the shared standing below is measured against.
    let plane = a_large_plane(fixture_files());
    let before = git::tally(&plane.root);

    at_once(4, 2, &|| {
        standing(&plane.root);
    });

    let after = git::tally(&plane.root);
    assert!(after.most_at_once > 1, "{after:?}");
    assert!(
        after.spawned - before.spawned >= 8 * 5,
        "{before:?} {after:?}"
    );
}

#[test]
fn pollers_at_once_share_one_standing_and_never_run_git_in_the_plane_two_at_a_time() {
    let plane = a_large_plane(fixture_files());
    let one = {
        let before = git::tally(&plane.root).spawned;
        standing(&plane.root);
        git::tally(&plane.root).spawned - before
    };
    let before = git::tally(&plane.root);

    // The four pollers: auto-save's look, the title bar, the Saving tab and the alerts, which
    // read the root's dirt from the same standing (FD-11).
    at_once(4, 2, &|| {
        assert_eq!(shared_standing(&plane.root).stage, Stage::Changed);
        let alerts = crate::alerts::read(&crate::alerts::Asking {
            root: &plane.root,
            active: None,
            standing: &plane.root,
            shared: true,
        });
        assert!(alerts.stopped.is_none(), "{alerts:?}");
    });

    let after = git::tally(&plane.root);
    let statuses = git::tally::asked(&plane.root)
        .iter()
        .filter(|argv| argv.iter().any(|arg| arg == "status"))
        .count();
    assert_eq!(
        statuses, 2,
        "one for the lone standing, one shared by every poller"
    );
    assert_eq!(
        after.most_at_once, 1,
        "two git processes ran in the plane at once"
    );
    assert!(
        after.spawned - before.spawned <= one,
        "eight reads cost {} git processes, one costs {one}",
        after.spawned - before.spawned
    );
}

#[test]
fn a_commit_is_in_the_next_shared_standing_without_anyone_saying_so() {
    let plane = Fixture::plane();
    std::fs::write(plane.root.join("README.md"), "two\n").unwrap();
    assert_eq!(shared_standing(&plane.root).stage, Stage::Changed);

    run(&plane.root, &["commit", "-q", "-am", "two"]);

    assert_ne!(shared_standing(&plane.root).stage, Stage::Changed);
}

#[test]
fn an_edit_is_in_the_next_shared_standing_once_the_watcher_says_the_plane_moved() {
    let plane = Fixture::plane();
    assert!(shared_standing(&plane.root).changed.is_empty());

    std::fs::write(plane.root.join("README.md"), "two\n").unwrap();
    touch(&plane.root);

    assert_eq!(
        shared_standing(&plane.root).changed,
        vec!["README.md".to_owned()]
    );
}

#[test]
fn auto_saves_fingerprint_of_a_standing_already_read_runs_no_git() {
    let plane = Fixture::plane();
    std::fs::write(plane.root.join("README.md"), "two\n").unwrap();
    let read = standing(&plane.root);
    let before = git::tally(&plane.root).spawned;

    let seen = fingerprint_of(&plane.root, &read);

    assert_eq!(git::tally(&plane.root).spawned, before);
    assert!(
        seen.starts_with(run(&plane.root, &["rev-parse", "HEAD"]).trim()),
        "{seen}"
    );
}

#[test]
fn a_save_leaves_the_index_carrying_gits_untracked_cache() {
    // `core.untrackedCache` (FD-11): the save's `git add` already writes the index, so it is the
    // write that adds the cache. charter's own reads never write it (`git::UNTRACKED_CACHE`).
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    let index = std::fs::read(fixture.root.join(".git/index")).unwrap();
    assert!(
        index.windows(4).any(|w| w == b"UNTR"),
        "no untracked cache in the index"
    );
}

/// How many directories a read of every untracked file in `root` opened, read as the shared
/// standing reads (with the monitor where git has one), as git's own trace
/// says (`read_directory`'s `opendir`, which git reports only when it read through its
/// untracked cache), or `None` when the read did not use the cache at all.
fn directories_opened_by_a_read(root: &Path) -> Option<u64> {
    let trace = tempfile::NamedTempFile::new().unwrap();
    let out = crate::forklock::output(
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(git::Tuning::here().for_a_read())
            .args([
                "--no-optional-locks",
                "status",
                "--porcelain",
                "--untracked-files=all",
            ])
            .env("GIT_TRACE2_EVENT", trace.path())
            // `read_directory`'s counts are nested deeper than the event target's default.
            .env("GIT_TRACE2_EVENT_NESTING", "10"),
    )
    .unwrap();
    assert!(out.status.success(), "{out:?}");
    std::fs::read_to_string(trace.path())
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|event| event["key"] == "opendir")
        .and_then(|event| event["value"].as_str()?.parse().ok())
}

#[test]
fn after_a_save_a_read_of_every_untracked_file_opens_none_of_the_folders_it_did_not_touch() {
    // #5505: the shared standing reads with `--untracked-files=all`, which git serves from
    // its untracked cache only when the cache was written for that mode. The save, which
    // writes the index anyway, leaves one that is; a read then opens no folder it left alone.
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    for n in 0..20 {
        let dir = fixture.root.join(format!("notes/{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.md"), "note").unwrap();
    }
    // Past git's racy window: a folder modified in the second the index is written is never
    // trusted to the cache, and is opened again by every read.
    std::thread::sleep(std::time::Duration::from_millis(1100));

    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    // A read without the cache opens every folder, more than twenty here. The root may be
    // opened: the save's journal, written after the index, moves it the first time.
    let opened = directories_opened_by_a_read(&fixture.root);
    assert!(opened.is_some_and(|n| n <= 1), "{opened:?}");
}

#[test]
fn after_a_save_the_standing_still_sees_every_file_added_edited_or_removed_since() {
    // The caches a save leaves are an answer about the tree when it was written: a file new
    // in a folder the cache remembers as clean, a deep new folder, an edit and a removal are
    // each still in the standing.
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nmode = \"commit\"\n");
    std::fs::create_dir_all(fixture.root.join("notes/a")).unwrap();
    std::fs::write(fixture.root.join("notes/a/kept.md"), "kept").unwrap();
    std::fs::write(fixture.root.join("notes/gone.md"), "gone").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    assert!(standing(&fixture.root).changed.is_empty());

    std::fs::write(fixture.root.join("notes/a/new.md"), "new").unwrap();
    std::fs::create_dir_all(fixture.root.join("notes/b/c")).unwrap();
    std::fs::write(fixture.root.join("notes/b/c/deep.md"), "deep").unwrap();
    std::fs::write(fixture.root.join("README.md"), "edited\n").unwrap();
    std::fs::remove_file(fixture.root.join("notes/gone.md")).unwrap();

    assert_eq!(
        standing(&fixture.root).changed,
        [
            "README.md",
            "notes/a/new.md",
            "notes/b/c/deep.md",
            "notes/gone.md"
        ]
    );
}

#[test]
fn the_untracked_cache_is_asked_for_only_where_the_operators_config_says_nothing() {
    // A `-c` on the command line beats every config file, so charter passes one only when no
    // config sets `core.untrackedCache`: an operator's `false` (or `keep`) is theirs.
    let fixture = Fixture::plane();
    assert_eq!(
        git::untracked_cache(&fixture.root),
        Some(git::UNTRACKED_CACHE)
    );

    run(&fixture.root, &["config", "core.untrackedCache", "false"]);
    assert_eq!(git::untracked_cache(&fixture.root), None);

    run(&fixture.root, &["config", "core.untrackedCache", "keep"]);
    assert_eq!(git::untracked_cache(&fixture.root), None);
}

// --------------------------------------------------------------------------------------- //
// provenance trailers (GL-8, V67)                                                           //
// --------------------------------------------------------------------------------------- //

fn an_agent_run() -> crate::provenance::Provenance {
    crate::provenance::Provenance {
        harness: Some("claude-code".into()),
        model: Some("claude-opus-5-5".into()),
        chat: Some("01J9ZQ3W5Y7X8V6T4R2P0N1M3K".into()),
        persona: Some("steward".into()),
        change: None,
    }
}

impl Fixture {
    fn save_for(&self, message: &str, provenance: Option<&crate::provenance::Provenance>) -> u8 {
        std::fs::write(self.root.join("notes.md"), message).unwrap();
        let (code, said) = self.save(Request {
            root: &self.root,
            message: Some(message),
            sign: false,
            no_push: true,
            cwd: &self.root,
            provenance,
            for_a_chat: false,
        });
        assert_eq!(code, 0, "{said}");
        code
    }

    /// HEAD's trailers, as git itself parses them.
    fn head_trailers(&self) -> String {
        run(
            &self.root,
            &["log", "-1", "--format=%(trailers:only,unfold)"],
        )
        .trim()
        .to_owned()
    }
}

#[test]
fn a_save_an_agent_run_asked_for_carries_its_trailers_after_the_operators_own() {
    let fixture = Fixture::plane();
    let run_ = an_agent_run();
    fixture.save_for(
        "memory: one lesson\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>",
        Some(&run_),
    );
    assert_eq!(
        fixture.head_trailers(),
        "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\n\
         Assisted-by: claude-code:claude-opus-5-5\n\
         Purlis-Chat: 01J9ZQ3W5Y7X8V6T4R2P0N1M3K\n\
         Purlis-Persona: steward"
    );
    assert_eq!(fixture.head_subject(), "memory: one lesson");
}

#[test]
fn a_save_nobody_ran_for_an_agent_carries_no_trailer() {
    let fixture = Fixture::plane();
    fixture.save_for("by hand", None);
    assert_eq!(fixture.head_trailers(), "");
}

#[test]
fn a_plane_that_follows_the_kernel_says_assisted_by_llm() {
    let fixture = Fixture::plane();
    std::fs::write(
        fixture.root.join("charter.toml"),
        "[plane]\nname = \"fixture\"\nassisted_by = \"llm\"\n",
    )
    .unwrap();
    let run_ = an_agent_run();
    fixture.save_for("a save", Some(&run_));
    assert!(
        fixture
            .head_trailers()
            .starts_with("Assisted-by: LLM\nPurlis-Chat: "),
        "{}",
        fixture.head_trailers()
    );
}

#[test]
fn a_projects_trailer_config_runs_nothing_and_the_agents_own_lines_stay_as_written() {
    let fixture = Fixture::plane();
    let ran = fixture.root.parent().unwrap().join("trailer command ran");
    run(
        &fixture.root,
        &[
            "config",
            "trailer.foo.command",
            &format!("touch '{}'; echo v", ran.display()),
        ],
    );
    run(
        &fixture.root,
        &["config", "trailer.Assisted-by.ifexists", "replace"],
    );
    let run_ = an_agent_run();
    fixture.save_for(
        "a save\n\nCo-authored-by:x\nRefs:\nhttps://example.com/a",
        Some(&run_),
    );

    assert!(!ran.exists(), "a trailer command ran");
    let body = run(&fixture.root, &["log", "-1", "--format=%B"]);
    assert!(
        body.starts_with("a save\n\nCo-authored-by:x\nRefs:\nhttps://example.com/a\nAssisted-by: "),
        "{body}"
    );
    assert!(!body.contains("foo:"), "{body}");
}

// --------------------------------------------------------------------------------------- //
// what holds incoming commits off, one reason at a time (#464)                              //
// --------------------------------------------------------------------------------------- //

#[test]
fn incoming_commits_are_held_off_by_a_commit_of_the_planes_own() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);

    let got = fetch(&fixture.root, true).expect("fetched");

    assert!(matches!(got.held, Some(Held::Ahead(1))), "{got:?}");
    assert!(!got.moved, "{got:?}");
}

/// Under a chat's sandbox, incoming commits that change a file the sandbox denies are left
/// on the remote-tracking branch: git would write the files it may, skip that one, and leave
/// the project half-updated with HEAD unmoved (qw346). Outside one they come in as before.
#[test]
fn incoming_commits_a_chats_sandbox_would_stop_partway_are_left_for_the_window() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let got = {
        let _sandbox = crate::sandbox::held::stand_in(&["theirs.md"]);
        fetch(&fixture.root, true).expect("fetched")
    };

    assert_eq!((got.behind, got.moved), (1, false), "{got:?}");
    let Some(Held::Sandbox(files)) = &got.held else {
        panic!("{got:?}");
    };
    assert_eq!(files, &["theirs.md"]);
    let why = got.held.as_ref().unwrap().why();
    assert!(
        why.starts_with("this chat's sandbox does not let it write `theirs.md`"),
        "{why}"
    );
    assert!(why.contains("half-updated"), "{why}");
    assert!(
        why.contains("`purlis save --pull` in their own terminal"),
        "{why}"
    );
    // Nothing was started: the commit, the tree and git's own state are as they were.
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert!(
        !fixture.root.join("theirs.md").exists(),
        "a file was written"
    );
    assert_eq!(ask(&fixture.root, &["status", "--porcelain"]), "");

    // A sandbox that denies none of the files the commits change holds nothing off.
    let got = {
        let _sandbox = crate::sandbox::held::stand_in(&["other.md"]);
        fetch(&fixture.root, true).expect("fetched")
    };
    assert_eq!((got.moved, &got.held), (true, &None), "{got:?}");
    assert!(fixture.root.join("theirs.md").is_file());
}

/// `purlis save --pull` under a chat's sandbox says why nothing came in, and does not stop
/// the save that follows: what it commits is still the person's work (qw346).
#[test]
fn a_pull_a_chats_sandbox_would_stop_partway_says_so_and_brings_nothing_in() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let mut said = String::new();
    let code = {
        let _sandbox = crate::sandbox::held::stand_in(&["theirs.md"]);
        pull(&fixture.root, &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        })
    };
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(
            "1 incoming commit not brought in: this chat's sandbox does not let it write \
             `theirs.md`"
        ),
        "{said}"
    );
    assert!(
        !fixture.root.join("theirs.md").exists(),
        "a file was written"
    );
}

/// A save whose push the remote refuses because it moved rebases onto it. Under a chat's
/// sandbox that rebase is not started where it would stop partway: the commit stays local,
/// nothing is called a conflict, and the tree is left whole (qw346).
#[test]
fn a_saves_rebase_a_chats_sandbox_would_stop_partway_is_not_started() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    let mine = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let (pushed, said) = {
        let _sandbox = crate::sandbox::held::stand_in(&["theirs.md"]);
        push_within(&fixture, false, WRITE)
    };

    assert_eq!(pushed.outcome, Outcome::Failed, "{said}");
    assert!(
        said.contains(
            "Committed locally, but this chat's sandbox does not let it write `theirs.md`"
        ),
        "{said}"
    );
    assert!(said.contains("Nothing was rebased or pushed."), "{said}");
    assert!(!said.contains("conflict"), "{said}");
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), mine);
    assert!(
        !fixture.root.join("theirs.md").exists(),
        "a file was written"
    );
    assert!(fixture.root.join("mine.md").is_file());
    assert_eq!(ask(&fixture.root, &["status", "--porcelain"]), "");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "theirs"
    );
    let record = push_record(&fixture.root).expect("a record");
    assert_eq!(record["outcome"], "failed");

    // The same save from the window, under no sandbox, lands it.
    let (pushed, said) = push_within(&fixture, false, WRITE);
    assert_eq!(pushed.outcome, Outcome::Pushed, "{said}");
    assert!(fixture.root.join("theirs.md").is_file());
}

#[test]
fn incoming_commits_wait_while_another_git_holds_the_index() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join(".git/index.lock"), "").unwrap();

    let got = fetch(&fixture.root, true).expect("fetched");

    assert!(matches!(got.held, Some(Held::IndexLocked)), "{got:?}");
    assert!(!got.moved, "{got:?}");
}

#[test]
fn a_file_git_ignores_in_the_way_of_a_fast_forward_is_named_and_nothing_is_called_moved() {
    // Their commit adds a file this clone ignores (its own `info/exclude`) and has a copy of:
    // `status` does not list an ignored file, so it is looked for by name before anything moves.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    let theirs = fixture.root.parent().unwrap().join("theirs");
    run(
        fixture.root.parent().unwrap(),
        &[
            "clone",
            "-q",
            &bare.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    run(&theirs, &["config", "user.name", "Other"]);
    run(&theirs, &["config", "user.email", "other@example.invalid"]);
    std::fs::write(theirs.join("local.txt"), "theirs").unwrap();
    run(&theirs, &["add", "-A"]);
    run(&theirs, &["commit", "-q", "-m", "theirs"]);
    run(&theirs, &["push", "-q", "origin", "main"]);
    std::fs::create_dir_all(fixture.root.join(".git/info")).unwrap();
    std::fs::write(fixture.root.join(".git/info/exclude"), "local.txt\n").unwrap();
    std::fs::write(fixture.root.join("local.txt"), "mine, ignored").unwrap();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

    let got = fetch(&fixture.root, true).expect("fetched");

    assert_eq!(got.behind, 1, "{got:?}");
    assert!(!got.moved, "{got:?}");
    assert_eq!(got.held, Some(Held::InTheWay(vec!["local.txt".to_owned()])));
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert_eq!(
        std::fs::read_to_string(fixture.root.join("local.txt")).unwrap(),
        "mine, ignored"
    );
}

#[test]
fn a_request_mode_on_a_forge_charter_knows_and_a_push_mode_anywhere_carry_no_notice() {
    // The notice is for a request mode charter cannot open a request in, and for nothing else.
    let fixture = Fixture::plane();
    fixture.with_a_remote();
    fixture.with_settings("[plane]\nmode = \"pr\"\n");
    let got = standing(&fixture.root);
    assert_eq!(got.notice, None, "{got:?}");

    let fixture = Fixture::plane();
    run(
        &fixture.root,
        &["remote", "add", "origin", "git@git.corp:team/plane.git"],
    );
    fixture.with_settings("[plane]\nmode = \"push\"\n");
    let got = standing(&fixture.root);
    assert_eq!(got.notice, None, "{got:?}");
}

#[test]
fn a_merge_stopped_with_nothing_unmerged_leaves_the_last_pushs_conflicts_to_settle() {
    // The files a stopped merge left unmerged are the ones to settle now; a merge stopped with
    // none (`--no-commit`) has none to offer, so the record's list is still the answer.
    let fixture = Fixture::plane();
    run(&fixture.root, &["checkout", "-q", "-b", "side"]);
    std::fs::write(fixture.root.join("side.md"), "side").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "side"]);
    run(&fixture.root, &["checkout", "-q", "main"]);
    let head = ask(&fixture.root, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    record_push(
        &fixture.root,
        PushResult {
            conflicts: vec!["theirs.md".into()],
            ..PushResult::of(Outcome::Conflict, "main")
        },
        &head,
    );
    run(
        &fixture.root,
        &["merge", "-q", "--no-commit", "--no-ff", "side"],
    );

    let got = standing(&fixture.root);

    assert_eq!(got.stage, Stage::Blocked, "{got:?}");
    assert_eq!(got.conflicts, ["theirs.md"], "{got:?}");
}

// --------------------------------------------------------------------------------------- //
// the pull-request path and the rebase, at their edges (#464)                               //
// --------------------------------------------------------------------------------------- //

/// A bare remote whose pre-receive hook refuses `refs/heads/main` in GitHub's words, and runs
/// `otherwise` for every other branch.
fn protect_main(bare: &Path, otherwise: &str) {
    std::fs::create_dir_all(bare.join("hooks")).unwrap();
    stand_in::program(
        bare,
        "hooks/pre-receive",
        &format!(
            "#!/bin/sh\nwhile read _ _ ref; do\n  case \"$ref\" in refs/heads/main)\n    echo \
             'remote: error: GH006: Protected branch update failed for refs/heads/main.' >&2\n    \
             exit 1;; esac\ndone\n{otherwise}\n"
        ),
    );
}

#[test]
fn a_charter_branch_a_push_before_the_rename_left_waiting_is_advanced_and_no_purlis_one_made() {
    // V93j: the open request is from `charter/<sha>`, as a push before the rename named it.
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    protect_main(&bare, "exit 0");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    let fresh = push_record(&fixture.root).expect("a record")["landed"]
        .as_str()
        .expect("a branch")
        .to_owned();
    let old = fresh.replacen("purlis/", "charter/", 1);
    assert_ne!(old, fresh);
    run(&bare, &["branch", "-m", &fresh, &old]);
    let record = std::fs::read_to_string(push_record_path(&fixture.root)).unwrap();
    std::fs::write(
        push_record_path(&fixture.root),
        record.replace(&fresh, &old),
    )
    .unwrap();

    std::fs::write(fixture.root.join("more.md"), "more").unwrap();
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        push_record(&fixture.root).expect("a record")["landed"],
        old.as_str()
    );
    let branches = ask(
        &bare,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/purlis",
            "refs/heads/charter",
        ],
    );
    assert_eq!(branches.trim(), old, "one branch, one request");
    assert_eq!(
        ask(&bare, &["rev-parse", &old]),
        ask(&fixture.root, &["rev-parse", "HEAD"]),
        "carrying both saves"
    );
}

#[test]
fn a_second_save_past_a_protected_main_advances_the_branch_its_open_request_is_from() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    protect_main(&bare, "exit 0");
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();
    let (code, said) = fixture.just_save();
    assert_eq!(code, 0, "{said}");
    let first = push_record(&fixture.root).expect("a record")["landed"]
        .as_str()
        .expect("a branch")
        .to_owned();

    std::fs::write(fixture.root.join("more.md"), "more").unwrap();
    let (code, said) = fixture.just_save();

    assert_eq!(code, 0, "{said}");
    assert_eq!(
        push_record(&fixture.root).expect("a record")["landed"],
        first.as_str()
    );
    let branches = ask(
        &bare,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/purlis",
            "refs/heads/charter",
        ],
    );
    assert_eq!(branches.trim(), first, "one branch, one request");
    assert_eq!(
        ask(&bare, &["rev-parse", &first]),
        ask(&fixture.root, &["rev-parse", "HEAD"]),
        "carrying both saves"
    );
}

#[test]
fn a_commit_no_branch_would_take_is_stranded_and_the_record_says_what_the_remote_said() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    protect_main(
        &bare,
        "echo 'remote: branch pushes are closed today' >&2\nexit 1",
    );
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (_, said) = fixture.just_save();

    assert!(said.contains("also failed"), "{said}");
    let record = push_record(&fixture.root).expect("a record");
    assert_eq!(record["outcome"], "stranded", "{record}");
    assert!(
        record["detail"]
            .as_str()
            .is_some_and(|d| d.contains("branch pushes are closed today")),
        "{record}"
    );
}

#[test]
fn a_signed_rebase_that_really_conflicts_is_a_conflict_and_not_the_signers_refusal() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("theirs.md"), "mine, not theirs").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    run(
        &fixture.root,
        &["fetch", "-q", &bare.display().to_string(), "main"],
    );

    let rebased = rebase_onto_fetched(&fixture.root, "FETCH_HEAD", true, Duration::from_secs(30));

    assert_eq!(rebased, Rebased::Conflict(vec!["theirs.md".into()]));
}

#[test]
fn a_rebase_git_did_not_finish_for_a_reason_of_its_own_is_not_called_out_of_time() {
    // Killed by a signal that is not charter's — here a filter that kills the git running it —
    // git has no exit code, and it is still not charter's deadline that stopped it.
    let fixture = Fixture::plane();
    let bare = a_remote_no_rebase_can_finish_onto(&fixture);
    run(
        &fixture.root,
        &["fetch", "-q", &bare.display().to_string(), "main"],
    );

    let rebased = with_a_smudge("kill -9 $PPID; cat", || {
        rebase_onto_fetched(&fixture.root, "FETCH_HEAD", false, Duration::from_secs(30))
    });

    // Nor a conflict (qw348): nothing is unmerged, so it is git's own failure, in its words.
    assert!(matches!(rebased, Rebased::Failed(_)), "{rebased:?}");
}

#[test]
fn a_breakdown_names_every_directory_it_can_show_and_counts_only_the_ones_it_cannot() {
    let said_for = |dirs: usize| {
        let staged: Vec<String> = (0..dirs).map(|n| format!("d{n:02}/f.md")).collect();
        let mut said = String::new();
        let mut say = |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        };
        show_what_is_staged(Path::new("/plane"), &staged, &mut say);
        said
    };

    let all = said_for(BREAKDOWN_ROWS);
    assert!(
        all.contains(&format!("d{:02}", BREAKDOWN_ROWS - 1)),
        "{all}"
    );
    assert!(!all.contains("more directories"), "{all}");

    let more = said_for(BREAKDOWN_ROWS + 1);
    assert!(more.contains("… and 1 more directories"), "{more}");
}

#[test]
fn an_empty_message_is_no_message_and_the_save_says_what_changed_itself() {
    let fixture = Fixture::plane();
    std::fs::write(fixture.root.join("personas/steward/memory/a.md"), "x").unwrap();
    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some(""),
        sign: false,
        no_push: true,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: false,
    });
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        fixture.head_subject(),
        "charter save: 1 file (steward memory 1)"
    );
}

#[test]
fn the_standing_reads_an_unchanged_file_once_and_a_changed_one_again() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("workspace.json");
    let asked = std::cell::Cell::new(0);
    // What a file holds, by whether it holds anything.
    let ask = |answer: bool| {
        asked.set(asked.get() + 1);
        secrets_in("a.md", if answer { "password: hunter2is" } else { "" })
    };
    let remembered = |file: &Path, ask: &dyn Fn() -> Sightings| {
        let read = || {
            Ok(super::OnDiskRead {
                found: ask(),
                unread: false,
            })
        };
        !super::remembered(file, read).found.is_empty()
    };
    let write = |text: &str, age: u64| {
        std::fs::write(&file, text).unwrap();
        let at = SystemTime::now() - Duration::from_secs(age);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(at)
            .unwrap();
    };
    write("{}", 60);
    assert!(!remembered(&file, &|| ask(false)));
    assert!(
        !remembered(&file, &|| ask(true)),
        "an unchanged file is not read again"
    );
    assert_eq!(asked.get(), 1);

    write("{\"a\": 1}", 61);
    assert!(
        remembered(&file, &|| ask(true)),
        "a changed file is read again"
    );
    assert_eq!(asked.get(), 2);

    // The same length, written again.
    write("{\"b\": 1}", 62);
    assert!(!remembered(&file, &|| ask(false)));
    assert_eq!(asked.get(), 3);

    // Modified a moment ago: its times may not have moved yet, so it is asked every time.
    std::fs::write(&file, "{\"c\": 1}").unwrap();
    assert!(remembered(&file, &|| ask(true)));
    assert!(remembered(&file, &|| ask(true)));
    assert_eq!(asked.get(), 5);

    // A file whose metadata cannot be read is asked every time.
    let gone = dir.path().join("gone.json");
    assert!(remembered(&gone, &|| ask(true)));
    assert!(remembered(&gone, &|| ask(true)));
    assert_eq!(asked.get(), 7);
}

/// ADR 0141, #10576: a save holds back what it flags and saves the rest.
/// Every file the save's scan opened, by path: each test looks only for its own.
static READS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

pub(super) fn reads(file: &Path) {
    READS.lock().unwrap().push(file.to_path_buf());
}

/// Every way git refuses a move because of what is only on disk is known by its words, and leaves
/// what is there as it was.
#[test]
fn each_of_gits_refusals_to_write_over_a_file_is_known_for_one() {
    type Case = (&'static str, fn(&Path), fn(&Path), fn(&Path));
    let cases: [Case; 4] = [
        (
            "not uptodate. Cannot merge",
            |root| std::fs::write(root.join("a.md"), "before\n").unwrap(),
            |root| std::fs::write(root.join("a.md"), "theirs\n").unwrap(),
            |root| std::fs::write(root.join("a.md"), "mine\n").unwrap(),
        ),
        (
            "would be overwritten by merge",
            |_| {},
            |root| std::fs::write(root.join("a.md"), "theirs\n").unwrap(),
            |root| std::fs::write(root.join("a.md"), "mine\n").unwrap(),
        ),
        (
            "would be removed by merge",
            |root| std::fs::write(root.join("a.md"), "before\n").unwrap(),
            |root| std::fs::remove_file(root.join("a.md")).unwrap(),
            // Here still, and git is told to track it no more.
            |root| {
                run(root, &["rm", "-q", "--cached", "a.md"]);
                std::fs::write(root.join("a.md"), "mine\n").unwrap();
            },
        ),
        (
            "would lose untracked files",
            |_| {},
            |root| std::fs::write(root.join("a.md"), "theirs\n").unwrap(),
            |root| {
                std::fs::create_dir(root.join("a.md")).unwrap();
                std::fs::write(root.join("a.md/kept"), "mine\n").unwrap();
            },
        ),
    ];
    for (words, before, theirs, mine) in cases {
        let fixture = Fixture::plane();
        let root = fixture.root.as_path();
        std::fs::write(root.join("seed.md"), "seed\n").unwrap();
        before(root);
        run(root, &["add", "-A"]);
        run(root, &["commit", "-q", "-m", "before"]);
        let start = fixture.head();
        theirs(root);
        run(root, &["add", "-A"]);
        run(root, &["commit", "-q", "-m", "theirs"]);
        let tip = fixture.head();
        run(root, &["reset", "-q", "--hard", start.trim()]);
        mine(root);

        let refused = git::run(root, &["reset", "-q", "--keep", tip.trim()], git::READ).unwrap();

        assert!(!refused.ok(), "{words}: git moved");
        assert!(refused.err.contains(words), "{words}: {}", refused.err);
        assert!(would_write_over(&refused), "{words}: {}", refused.err);
        assert_eq!(fixture.head(), start, "{words}");
        let kept = root.join("a.md/kept");
        let file = if kept.is_file() {
            kept
        } else {
            root.join("a.md")
        };
        assert_eq!(std::fs::read_to_string(file).unwrap(), "mine\n", "{words}");
    }
}

mod held_back {
    use super::*;

    const SECRET: &str = "# the deploy\n\npassword: hunter2is\n";

    fn write(fixture: &Fixture, path: &str, text: &str) {
        let file = fixture.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// Whether any commit, ref or reflog of `repo` reaches a blob holding `text`.
    fn reaches(repo: &Path, text: &str) -> bool {
        ask(repo, &["rev-list", "--objects", "--all", "--reflog"])
            .lines()
            .filter_map(|line| line.split(' ').next())
            .filter(|sha| ask(repo, &["cat-file", "-t", sha]).trim() == "blob")
            .any(|sha| ask(repo, &["cat-file", "blob", sha]).contains(text))
    }

    /// The remote moved in the very file held back here, so nothing can be replayed over it: what
    /// is on disk is the only copy of it, and stays.
    #[test]
    fn a_push_that_meets_a_change_to_the_held_file_never_writes_over_it() {
        // One the project has, and one that is new on both sides.
        for base in [
            vec![("held.md", b"before\n" as &[u8])],
            vec![("a.md", b"a\n" as &[u8])],
        ] {
            let scene = Scene::new(&base);
            scene.theirs("theirs", |dir| {
                std::fs::write(dir.join("held.md"), "theirs\n").unwrap();
            });
            write(&scene.fixture, "held.md", SECRET);
            write(&scene.fixture, "mine.md", "mine\n");

            let (_, said) = scene.fixture.just_save();

            assert_eq!(scene.at("held.md"), SECRET.as_bytes(), "{said}");
            assert_eq!(
                ask(&scene.fixture.root, &["show", "HEAD:mine.md"]),
                "mine\n",
                "what is not held is committed here: {said}"
            );
            let last = journal(&scene.fixture.root).pop().expect("journalled");
            assert_eq!(last["outcome"], "blocked", "it met the remote: {last}");
            assert!(said.contains("held.md"), "{said}");
        }
    }

    /// What was staged for a file that is not on disk may be its only copy: it is not committed,
    /// it is not erased, and it is named with the object that holds it.
    #[test]
    fn a_held_file_that_is_only_staged_is_named_and_its_text_is_kept() {
        let fixture = committing();
        write(&fixture, "notes.md", SECRET);
        run(&fixture.root, &["add", "notes.md"]);
        let object = ask(&fixture.root, &["rev-parse", ":notes.md"]);
        let object = object.trim();
        std::fs::remove_file(fixture.root.join("notes.md")).unwrap();
        write(&fixture, "other.md", "more\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(
            ask(&fixture.root, &["cat-file", "blob", object]),
            SECRET,
            "the only copy is gone: {said}"
        );
        assert!(said.contains("notes.md") && said.contains(object), "{said}");
        assert!(!said.contains("hunter2is"), "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", "notes.md"]), "");
        assert!(!reaches(&fixture.root, "hunter2is"));
        let last = journal(&fixture.root).pop().expect("journalled");
        assert_eq!(last["held"][0]["path"], "notes.md", "{last}");
    }

    /// A staged version that is not what is on disk is let go of, and said.
    #[test]
    fn a_staged_version_that_is_not_the_one_on_disk_is_said_to_be_unstaged() {
        let fixture = committing();
        write(&fixture, "notes.md", SECRET);
        run(&fixture.root, &["add", "notes.md"]);
        write(&fixture, "notes.md", "# the deploy\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert!(
            said.contains("Another version of notes.md was staged"),
            "{said}"
        );
        assert_eq!(
            ask(&fixture.root, &["show", "HEAD:notes.md"]),
            "# the deploy\n"
        );
        assert!(!stores(&fixture.root, "hunter2is"), "{said}");
    }

    /// The same where git cannot say what is unsaved, at whichever look it fails: nothing is
    /// replayed on a guess, and nothing is put back.
    #[test]
    fn a_push_retry_that_cannot_read_what_is_unsaved_writes_over_nothing() {
        for failing in 0..4 {
            let scene = Scene::new(&[("held.md", b"before\n")]);
            scene.theirs("theirs", |dir| {
                std::fs::write(dir.join("held.md"), "theirs\n").unwrap();
                std::fs::write(dir.join("theirs.md"), "theirs\n").unwrap();
            });
            write(&scene.fixture, "held.md", SECRET);
            write(&scene.fixture, "mine.md", "mine\n");
            let looks = std::cell::Cell::new(0);

            let (_, said) = with_status(
                move |_| {
                    looks.set(looks.get() + 1);
                    looks.get() == failing + 1
                },
                || scene.fixture.just_save(),
            );

            assert_eq!(scene.at("held.md"), SECRET.as_bytes(), "{failing}: {said}");
            assert_eq!(
                ask(&scene.fixture.root, &["show", "HEAD:mine.md"]),
                "mine\n",
                "{failing}: {said}"
            );
            assert!(!scene.fixture.root.join("theirs.md").exists(), "{said}");
        }
    }

    /// A status that failed is no clean project: it says so, and nothing is said to be saved.
    #[test]
    fn a_project_whose_status_cannot_be_read_is_blocked_and_never_saved() {
        let fixture = Fixture::plane();
        write(&fixture, "mine.md", "mine\n");

        let seen = with_status(|_| true, || standing(&fixture.root));

        assert_eq!(seen.stage, Stage::Blocked);
        let why = seen.blocked.expect("why");
        assert!(why.contains("could not say what is unsaved"), "{why}");
        assert_eq!(standing(&fixture.root).stage, Stage::Changed);
    }

    #[test]
    fn the_others_are_committed_and_pushed_and_the_flagged_one_stays_on_disk_unstaged() {
        let (fixture, bare) = published();
        write(&fixture, "a.md", "one\n");
        write(&fixture, "held.md", SECRET);
        write(&fixture, "z.md", "two\n");

        let mut said = String::new();
        let code = super::super::save_as(
            &Request {
                root: &fixture.root,
                message: Some("a save"),
                sign: false,
                no_push: false,
                cwd: &fixture.root,
                provenance: None,
                for_a_chat: false,
            },
            Trigger::Quiet,
            &mut |line| said.push_str(&format!("{line}\n")),
        );

        assert_eq!(code, 0, "{said}");
        assert!(
            said.contains("held.md:3  (credential assignment)"),
            "{said}"
        );
        assert!(!said.contains("hunter2is"), "{said}");
        let pushed = ask(&bare, &["ls-tree", "-r", "--name-only", "main"]);
        assert!(
            pushed.contains("a.md") && pushed.contains("z.md"),
            "{pushed}"
        );
        assert!(!pushed.contains("held.md"), "{pushed}");
        assert_eq!(
            std::fs::read_to_string(fixture.root.join("held.md")).unwrap(),
            SECRET
        );
        assert_eq!(
            ask(&fixture.root, &["status", "--porcelain"]).trim(),
            "?? held.md"
        );
        assert!(!reaches(&fixture.root, "hunter2is"));
        assert!(!reaches(&bare, "hunter2is"));
    }

    #[test]
    fn a_tracked_files_earlier_version_stays_committed() {
        let fixture = Fixture::plane();
        assert_eq!(fixture.save_with("notes.md", b"before\n").0, 0);
        write(&fixture, "notes.md", SECRET);
        write(&fixture, "other.md", "more\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:notes.md"]), "before\n");
        assert_eq!(ask(&fixture.root, &["show", ":notes.md"]), "before\n");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
        assert!(!reaches(&fixture.root, "hunter2is"));
    }

    #[test]
    fn no_commit_is_made_when_every_changed_file_is_held() {
        let fixture = Fixture::plane();
        let before = fixture.commits();
        let (code, said) = fixture.save_with("held.md", SECRET.as_bytes());

        assert_eq!(code, 1, "{said}");
        assert_eq!(fixture.commits(), before, "{said}");
        assert!(said.contains(HELD_BACK), "{said}");
        let line = journal(&fixture.root).pop().expect("a journal line");
        assert_eq!(line["outcome"], "held", "{line}");
        assert_eq!(line["detail"], HELD_BACK, "{line}");
        assert_eq!(
            line["held"],
            serde_json::json!([{
                "path": "held.md",
                "reason": "value",
                "was": null,
                "found": [{
                    "line": 3,
                    "kind": "credential assignment",
                    "certainty": "guess",
                }],
            }]),
            "{line}"
        );
    }

    /// A plane told to commit and go no further.
    fn committing() -> Fixture {
        let fixture = Fixture::plane();
        std::fs::write(
            fixture.root.join("charter.toml"),
            "[plane]\nname = \"fixture\"\nmode = \"commit\"\n",
        )
        .unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "how it saves"]);
        fixture
    }

    #[test]
    fn a_link_in_memory_is_held_and_the_rest_saved() {
        let fixture = Fixture::plane();
        let link = "personas/steward/memory/leak.md";
        std::os::unix::fs::symlink("../../../charter.toml", fixture.root.join(link)).unwrap();
        write(&fixture, "other.md", "more\n");
        assert_eq!(held_paths(&fixture), [link]);

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert!(said.contains(link), "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", link]), "");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
    }

    #[test]
    fn held_files_alone_are_nothing_for_an_automatic_save_and_a_mended_one_is() {
        let fixture = Fixture::plane();
        assert_eq!(fixture.save_with("other.md", b"more\n").0, 0);
        write(&fixture, "held.md", SECRET);

        let seen = standing(&fixture.root);
        assert_eq!(seen.blocked, None);
        assert_eq!(seen.changed, Vec::<String>::new());
        assert_eq!(seen.held.len(), 1);
        assert_eq!(
            seen.held[0].found[0].certainty,
            secretshape::Certainty::Guess
        );
        assert_ne!(seen.stage, Stage::Saved, "a held file is unsaved work");
        assert!(!crate::autosave::worth_saving(&seen));

        write(&fixture, "held.md", "# the deploy\n");
        let seen = standing(&fixture.root);
        assert_eq!(seen.changed, ["held.md"]);
        assert!(seen.held.is_empty(), "{:?}", seen.held);
        assert!(crate::autosave::worth_saving(&seen));
    }

    #[test]
    fn every_value_in_a_held_file_is_listed_and_the_surest_speaks_for_it() {
        let fixture = Fixture::plane();
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        write(
            &fixture,
            "held.md",
            &format!("password: hunter2is\n\nand {token}\n"),
        );
        let held = standing(&fixture.root).held;
        assert_eq!(held.len(), 1, "{held:?}");
        let mut lines: Vec<_> = held[0].found.iter().map(|one| one.line).collect();
        lines.sort();
        assert_eq!(lines, [Some(1), Some(3)]);
        let surest = held[0].surest().expect("a value");
        assert_eq!(
            (surest.line, surest.certainty),
            (Some(3), secretshape::Certainty::Definite)
        );
        let (_, said) = fixture.just_save();
        assert!(
            said.contains("held.md:1  (") && said.contains("held.md:3  ("),
            "{said}"
        );
    }

    /// The loose and packed objects of `repo` that hold `text`, reached by anything or not.
    fn stores(repo: &Path, text: &str) -> bool {
        ask(
            repo,
            &[
                "cat-file",
                "--batch-all-objects",
                "--batch-check=%(objectname) %(objecttype)",
            ],
        )
        .lines()
        .filter_map(|line| line.strip_suffix(" blob"))
        .any(|sha| ask(repo, &["cat-file", "blob", sha]).contains(text))
    }

    /// A held file is known before git is handed any of it, and one staged by hand before the save
    /// is taken out of the index and the object store again, whatever the save then ends in.
    #[test]
    fn no_ending_of_a_save_leaves_a_held_file_staged_or_in_the_object_store() {
        for (staged, refused) in [(false, false), (true, false), (true, true)] {
            let fixture = Fixture::plane();
            write(&fixture, "held.md", SECRET);
            write(&fixture, "other.md", "more\n");
            if staged {
                run(&fixture.root, &["add", "held.md"]);
                assert!(stores(&fixture.root, "hunter2is"), "the premise");
            }
            if refused {
                // A second name refuses the whole save.
                std::fs::hard_link(fixture.root.join("other.md"), fixture.root.join("again.md"))
                    .unwrap();
            }

            let (code, said) = fixture.just_save();

            assert_eq!(code == 0, !refused, "{staged} {refused}: {said}");
            assert_eq!(ask(&fixture.root, &["ls-files", "held.md"]), "", "{said}");
            assert!(!stores(&fixture.root, "hunter2is"), "{staged} {refused}");
            let line = journal(&fixture.root).pop().expect("a journal line");
            assert_eq!(line["held"][0]["path"], "held.md", "{line}");
        }
    }

    /// The line of a held memory stays out of the committed index, and that difference alone is
    /// nothing for a save to take.
    #[test]
    fn a_held_memorys_index_line_is_not_committed_and_starts_no_save() {
        let fixture = committing();
        let index = "personas/steward/memory/MEMORY.md";
        let old = "# Memory\n\n- [Old](old.md)\n";
        write(&fixture, "personas/steward/memory/old.md", "# Old\n");
        write(&fixture, index, old);
        assert_eq!(fixture.just_save().0, 0);

        write(&fixture, "personas/steward/memory/held.md", SECRET);
        write(&fixture, "personas/steward/memory/new.md", "# New\n");
        let disk = format!("{old}- [Held](held.md)\n- [New](new.md)\n");
        write(&fixture, index, &disk);
        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(
            ask(&fixture.root, &["show", &format!("HEAD:{index}")]),
            format!("{old}- [New](new.md)\n")
        );
        assert_eq!(
            std::fs::read_to_string(fixture.root.join(index)).unwrap(),
            disk
        );
        let seen = standing(&fixture.root);
        assert_eq!(seen.changed, Vec::<String>::new());
        assert_eq!(seen.waiting, [index]);
        assert!(!crate::autosave::worth_saving(&seen));
        let before = fixture.commits();
        fixture.just_save();
        assert_eq!(fixture.commits(), before, "nothing more to commit");
    }

    /// A file moved and then held keeps its old name committed: no commit drops it. The same for
    /// each file of a workspace that was renamed.
    #[test]
    fn a_file_moved_and_held_keeps_its_old_name_committed() {
        let body = "a line of ordinary words\n".repeat(20);
        for (old, new) in [
            ("old.md", "new.md"),
            ("workspaces/a/memory/n.md", "workspaces/b/memory/n.md"),
        ] {
            let fixture = committing();
            write(&fixture, old, &body);
            write(&fixture, "gone.md", "something else altogether\n");
            assert_eq!(fixture.just_save().0, 0);
            std::fs::remove_file(fixture.root.join(old)).unwrap();
            std::fs::remove_file(fixture.root.join("gone.md")).unwrap();
            write(&fixture, new, &format!("{body}password: hunter2is\n"));

            let (code, said) = fixture.just_save();

            assert_eq!(code, 0, "{said}");
            assert_eq!(ask(&fixture.root, &["show", &format!("HEAD:{old}")]), body);
            assert_eq!(ask(&fixture.root, &["ls-files", "gone.md"]), "", "{said}");
            let seen = standing(&fixture.root);
            assert_eq!(seen.held[0].path, new);
            assert_eq!(seen.held[0].was.as_deref(), Some(old));
            assert_eq!(seen.changed, Vec::<String>::new());

            // Mended, it moves in one commit.
            write(&fixture, new, &body);
            assert_eq!(fixture.just_save().0, 0);
            assert_eq!(ask(&fixture.root, &["ls-files", old]), "");
            assert_eq!(ask(&fixture.root, &["show", &format!("HEAD:{new}")]), body);
        }
    }

    /// Building git's memory of the folders again reads every one of them, so it is done only where
    /// an untracked file is left unsaved.
    #[test]
    fn a_save_that_leaves_no_new_file_behind_keeps_what_git_remembers_of_the_folders() {
        let fixture = committing();
        write(&fixture, "held.md", "before\n");
        assert_eq!(fixture.just_save().0, 0);
        let rebuilt = || {
            crate::worktree::git::tally::asked(&fixture.root)
                .iter()
                .filter(|args| args.iter().any(|arg| arg == "--no-untracked-cache"))
                .count()
        };
        let before = rebuilt();

        write(&fixture, "held.md", SECRET);
        write(&fixture, "other.md", "more\n");
        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(held_paths(&fixture), ["held.md"]);
        assert_eq!(rebuilt(), before, "a tracked file is held, and none is new");
    }

    /// A short note whose text changed more than it stayed: known by its text inside the new one, by
    /// being the only one of its file name, or by its workspace's folder being gone.
    #[test]
    fn a_short_note_moved_and_held_keeps_its_old_name_committed() {
        let note = "# Deploy\n\nask the release chat\n";
        let more = format!("{SECRET}{}", "another line of words\n".repeat(20));
        for (old, new, kept) in [
            ("a.md", "b.md", true),
            ("notes/a.md", "other/a.md", false),
            (
                "workspaces/a/memory/note.md",
                "workspaces/b/memory/note.md",
                false,
            ),
        ] {
            let fixture = committing();
            write(&fixture, old, note);
            write(&fixture, "gone.md", "something else altogether\n");
            if old.starts_with("workspaces/") {
                // Another removed file of the same name, which the workspace's folder tells apart.
                write(&fixture, "aside/note.md", "not that one either\n");
            }
            assert_eq!(fixture.just_save().0, 0);
            let folder = old.split('/').take(2).collect::<Vec<_>>().join("/");
            if old.starts_with("workspaces/") {
                std::fs::remove_dir_all(fixture.root.join(folder)).unwrap();
                std::fs::remove_file(fixture.root.join("aside/note.md")).unwrap();
            } else {
                std::fs::remove_file(fixture.root.join(old)).unwrap();
            }
            std::fs::remove_file(fixture.root.join("gone.md")).unwrap();
            let text = if kept {
                format!("{note}{more}")
            } else {
                more.clone()
            };
            write(&fixture, new, &text);

            let (code, said) = fixture.just_save();

            assert_eq!(code, 0, "{old}: {said}");
            assert_eq!(ask(&fixture.root, &["show", &format!("HEAD:{old}")]), note);
            assert_eq!(ask(&fixture.root, &["ls-files", "gone.md"]), "", "{said}");
            assert_eq!(standing(&fixture.root).held[0].was.as_deref(), Some(old));
        }
    }

    /// Two removed files of its name: nothing says which it was, so neither is kept.
    #[test]
    fn a_file_name_two_removed_files_had_says_nothing_of_where_a_held_one_was() {
        let fixture = committing();
        write(&fixture, "a/note.md", "the first of the two notes\n");
        write(&fixture, "b/note.md", "the second of the two notes\n");
        assert_eq!(fixture.just_save().0, 0);
        for old in ["a/note.md", "b/note.md"] {
            std::fs::remove_file(fixture.root.join(old)).unwrap();
        }
        write(&fixture, "c/note.md", SECRET);

        assert_eq!(standing(&fixture.root).held[0].was, None);
    }

    /// The same for a file that gains a value between the look and its staging.
    #[test]
    fn a_moved_file_held_once_it_was_staged_keeps_its_old_name_committed() {
        let fixture = committing();
        let body = "a line of ordinary words\n".repeat(20);
        write(&fixture, "old.md", &body);
        assert_eq!(fixture.just_save().0, 0);
        std::fs::rename(fixture.root.join("old.md"), fixture.root.join("new.md")).unwrap();
        write(&fixture, "other.md", "more\n");
        let held = format!("{body}password: hunter2is\n");

        let (code, said) = doing_at(
            &BEFORE_THE_ADD,
            move |root| std::fs::write(root.join("new.md"), &held).unwrap(),
            || fixture.just_save(),
        );

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:old.md"]), body, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
        assert_eq!(ask(&fixture.root, &["ls-files", "new.md"]), "", "{said}");
        assert!(said.contains("old name, old.md"), "{said}");
        assert_eq!(
            standing(&fixture.root).held[0].was.as_deref(),
            Some("old.md")
        );
    }

    /// Where a moved file came from is remembered: a second look opens no file.
    #[test]
    fn a_second_look_at_a_moved_and_held_file_opens_no_file() {
        let fixture = committing();
        let body = "a line of ordinary words\n".repeat(20);
        write(&fixture, "old.md", &body);
        assert_eq!(fixture.just_save().0, 0);
        std::fs::remove_file(fixture.root.join("old.md")).unwrap();
        write(&fixture, "new.md", &format!("{body}password: hunter2is\n"));
        let file = fixture.root.join("new.md");
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        let opened = || {
            READS
                .lock()
                .unwrap()
                .iter()
                .filter(|one| **one == file)
                .count()
        };

        assert_eq!(
            standing(&fixture.root).held[0].was.as_deref(),
            Some("old.md")
        );
        let first = opened();
        assert!(first > 0, "the premise: the first look reads it");
        assert_eq!(
            standing(&fixture.root).held[0].was.as_deref(),
            Some("old.md")
        );
        assert_eq!(opened(), first, "the second look opened it again");
    }

    /// A held file made in the second git's untracked cache was written, in a folder nothing
    /// touches after, is still named once the save has written the index in a later second.
    #[test]
    fn a_held_file_made_in_the_second_the_index_was_written_is_still_named() {
        let fixture = committing();
        write(&fixture, "notes/kept.md", "kept\n");
        assert_eq!(fixture.just_save().0, 0);
        twoclones::made_in_the_indexs_second(&fixture.root, "notes/held.md", SECRET);
        write(&fixture, "top.md", "saved\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:top.md"]), "saved\n");
        let seen = standing(&fixture.root);
        assert_eq!(seen.held.len(), 1, "{seen:?}");
        assert_eq!(seen.held[0].path, "notes/held.md");
    }

    /// The same after a save of named files, which never looks at the held one.
    #[test]
    fn a_save_of_named_files_leaves_a_held_file_it_never_looked_at_named() {
        let fixture = committing();
        write(&fixture, "notes/kept.md", "kept\n");
        assert_eq!(fixture.just_save().0, 0);
        twoclones::made_in_the_indexs_second(&fixture.root, "notes/held.md", SECRET);
        write(&fixture, "top.md", "saved\n");
        let mut said = String::new();

        let code = save_paths(
            &Request {
                root: &fixture.root,
                message: Some("one file"),
                sign: false,
                no_push: false,
                cwd: &fixture.root,
                provenance: None,
                for_a_chat: false,
            },
            Trigger::Manual,
            &["top.md".to_owned()],
            &mut |line| said.push_str(&format!("{line}\n")),
        );

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:top.md"]), "saved\n");
        assert_eq!(held_paths(&fixture), ["notes/held.md"], "{said}");
    }

    /// Text in UTF-16 is read as the text it is, with a byte-order mark or without.
    #[test]
    fn text_in_utf_16_is_read_and_a_binary_is_not() {
        let little =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let big =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_be_bytes).collect() };
        let with = |mark: [u8; 2], text: Vec<u8>| [mark.to_vec(), text].concat();
        for bytes in [
            little(SECRET),
            big(SECRET),
            with([0xff, 0xfe], little(SECRET)),
            with([0xfe, 0xff], big(SECRET)),
            // Not UTF-16 at all, whatever its first bytes say.
            with([0xff, 0xfe], SECRET.as_bytes().to_vec()),
            // A NUL in it stops no part of it being read.
            with([0xfe, 0xff], [SECRET.as_bytes(), b"\0\0"].concat()),
            with(
                [0xff, 0xfe],
                little("a stray \0 one\n\npassword: hunter2is\n"),
            ),
        ] {
            let fixture = Fixture::plane();
            let (code, said) = fixture.save_with("notes.txt", &bytes);
            assert_eq!(code, 1, "{said}");
            assert!(said.contains("notes.txt:3  ("), "{said}");
        }
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with("notes.txt", &little("only ordinary words\n"));
        assert_eq!(code, 0, "{said}");
        assert!(!said.contains("Not scanned"), "{said}");
        let (code, said) = fixture.save_with("a.bin", b"\x89PNG\0\0\x01\x02 words");
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("a.bin (binary)"), "{said}");
    }

    /// What starts as UTF-16 does and is not: named as unread where nothing was found in it.
    #[test]
    fn what_is_not_text_once_read_as_utf_16_is_named_as_unread() {
        let mut utf_32 = vec![0xff, 0xfe, 0, 0];
        utf_32.extend(SECRET.chars().flat_map(|c| u32::from(c).to_le_bytes()));
        let marked = [b"\xff\xfe\0\0\x01\0".as_slice(), SECRET.as_bytes()].concat();
        let fixture = committing();
        let (code, said) = fixture.save_with("a.bin", &utf_32);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("a.bin (binary)"), "{said}");
        let fixture = committing();
        let (code, said) = fixture.save_with("a.bin", &marked);
        assert_eq!(code, 1, "{said}");
        assert_eq!(standing(&fixture.root).held[0].reason, HeldFor::Value);
        let fixture = committing();
        let (code, said) = fixture.save_with("workspaces/w/memory/a.md", &marked);
        assert_eq!(code, 1, "{said}");
    }

    /// The push reads the path a link holds, so a save holds the link back for it.
    #[cfg(unix)]
    #[test]
    fn a_link_whose_own_path_holds_a_key_is_held_back() {
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        for staged in [false, true] {
            let fixture = committing();
            std::os::unix::fs::symlink(format!("elsewhere/{token}"), fixture.root.join("link"))
                .unwrap();
            std::os::unix::fs::symlink("other.md", fixture.root.join("fine")).unwrap();
            write(&fixture, "other.md", "more\n");
            if staged {
                run(&fixture.root, &["add", "link"]);
            }

            let (code, said) = fixture.just_save();

            assert_eq!(code, 0, "{said}");
            assert_eq!(held_paths(&fixture), ["link"], "{said}");
            assert_eq!(ask(&fixture.root, &["ls-files", "link"]), "", "{said}");
            assert_eq!(ask(&fixture.root, &["show", "HEAD:fine"]), "other.md");
            assert!(!said.contains(&token), "{said}");
            assert!(!stores(&fixture.root, &token), "{said}");
        }
    }

    #[test]
    fn a_message_that_holds_a_key_is_refused_before_anything_is_staged() {
        let fixture = committing();
        write(&fixture, "other.md", "more\n");
        let before = fixture.head();
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        let message = format!("deploy with {token}");
        let mut said = String::new();

        let code = super::super::save_as(
            &Request {
                root: &fixture.root,
                message: Some(&message),
                sign: false,
                no_push: true,
                cwd: &fixture.root,
                provenance: None,
                for_a_chat: false,
            },
            Trigger::Cli,
            &mut |line| said.push_str(&format!("{line}\n")),
        );

        assert_eq!(code, 1, "{said}");
        assert!(said.contains("the message holds"), "{said}");
        assert!(!said.contains(&token), "{said}");
        assert_eq!(fixture.head(), before);
        assert_eq!(fixture.staged(), "");
        let last = journal(&fixture.root).pop().expect("journalled");
        assert!(!last.to_string().contains(&token), "{last}");
    }

    /// A held file that can no longer be read as text stays held until it is settled.
    #[test]
    fn a_held_file_that_can_no_longer_be_read_stays_held() {
        let fixture = Fixture::plane();
        assert_eq!(fixture.save_with("held.md", SECRET.as_bytes()).0, 1);
        let mut bytes = b"\0\0\x01".to_vec();
        bytes.extend_from_slice(SECRET.as_bytes());

        for _ in 0..2 {
            let (code, said) = fixture.save_with("held.md", &bytes);
            assert_eq!(code, 1, "{said}");
            assert_eq!(standing(&fixture.root).held[0].reason, HeldFor::Unreadable);
        }

        let (code, said) = fixture.save_with("held.md", b"# the deploy\n");
        assert_eq!(code, 0, "{said}");
        // One that was never held is a binary like any other.
        assert_eq!(fixture.save_with("other.bin", &bytes).0, 0);
    }

    /// Seen by the standing alone, with no save since: it stays held once it cannot be read, and is
    /// let go of once it reads clean or is gone.
    #[test]
    fn a_file_the_standing_saw_held_stays_held_once_it_cannot_be_read() {
        let mut not_text = b"\0\0\x01".to_vec();
        not_text.extend_from_slice(SECRET.as_bytes());
        let mut too_long = SECRET.as_bytes().to_vec();
        too_long.resize(SCAN_LIMIT + 1, b'x');
        for unread in [not_text, too_long] {
            let fixture = committing();
            write(&fixture, "held.md", SECRET);
            assert_eq!(held_paths(&fixture), ["held.md"]);
            assert!(journal(&fixture.root).is_empty(), "no save looked");
            std::fs::write(fixture.root.join("held.md"), &unread).unwrap();

            let (code, said) = fixture.just_save();

            assert_eq!(code, 1, "{said}");
            assert_eq!(ask(&fixture.root, &["ls-files", "held.md"]), "", "{said}");
            assert_eq!(standing(&fixture.root).held[0].reason, HeldFor::Unreadable);

            write(&fixture, "held.md", "# the deploy\n");
            assert_eq!(held_paths(&fixture), Vec::<String>::new());
            std::fs::write(fixture.root.join("held.md"), &unread).unwrap();
            // Let go of as one that held a value: a new file this long is held for its size alone.
            let held: Vec<HeldFor> = standing(&fixture.root)
                .held
                .into_iter()
                .map(|one| one.reason)
                .collect();
            let size = u64::try_from(unread.len()).unwrap();
            let for_its_size = (unread.len() > SCAN_LIMIT).then_some(HeldFor::Large(size));
            assert_eq!(held, for_its_size.into_iter().collect::<Vec<_>>());
        }
    }

    /// [`SECRET`] in a file that is no text.
    fn not_text() -> Vec<u8> {
        [b"\0\0\x01".as_slice(), SECRET.as_bytes()].concat()
    }

    /// Moved since, and no longer text: it is held under the name it has now.
    #[test]
    fn a_held_file_that_cannot_be_read_as_text_stays_held_where_it_is_moved() {
        for (old, new) in [
            ("notes/run.log", "logs/run.log"),
            ("workspaces/a/run.log", "workspaces/b/run.log"),
        ] {
            let fixture = committing();
            write(&fixture, old, SECRET);
            assert_eq!(held_paths(&fixture), [old], "the premise");
            std::fs::write(fixture.root.join(old), not_text()).unwrap();
            let folder = |path: &str| fixture.root.join(path).parent().unwrap().to_path_buf();
            std::fs::rename(folder(old), folder(new)).unwrap();
            write(&fixture, "other.md", "more\n");

            let (code, said) = fixture.just_save();

            assert_eq!(code, 0, "{said}");
            assert_eq!(ask(&fixture.root, &["ls-files", new]), "", "{said}");
            assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
            assert_eq!(held_paths(&fixture), [new]);
            assert_eq!(standing(&fixture.root).held[0].reason, HeldFor::Unreadable);
            assert!(!stores(&fixture.root, "hunter2is"), "{said}");
        }
    }

    /// The same for one moved between the look and the staging.
    #[test]
    fn a_held_file_moved_while_a_save_works_is_not_committed_under_its_new_name() {
        let fixture = committing();
        write(&fixture, "notes/run.log", SECRET);
        assert_eq!(held_paths(&fixture), ["notes/run.log"], "the premise");
        std::fs::write(fixture.root.join("notes/run.log"), not_text()).unwrap();
        write(&fixture, "other.md", "more\n");

        let (code, said) = doing_at(
            &BEFORE_THE_ADD,
            |root| std::fs::rename(root.join("notes"), root.join("logs")).unwrap(),
            || fixture.just_save(),
        );

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", "logs"]), "", "{said}");
        assert_eq!(held_paths(&fixture), ["logs/run.log"], "{said}");
    }

    /// A read that fails says nothing of what is in a file, so what was known of it stays known.
    #[cfg(unix)]
    #[test]
    fn a_held_file_that_cannot_be_opened_for_a_while_is_not_forgotten() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = committing();
        write(&fixture, "run.log", SECRET);
        assert_eq!(held_paths(&fixture), ["run.log"]);
        let file = fixture.root.join("run.log");
        std::fs::write(&file, not_text()).unwrap();
        let may = |mode| {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        may(0o000);
        assert!(std::fs::read(&file).is_err(), "the premise: it is shut");
        assert_eq!(held_paths(&fixture), ["run.log"]);
        may(0o644);

        let (code, said) = fixture.just_save();

        assert_eq!(code, 1, "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", "run.log"]), "", "{said}");
    }

    fn remembered_at(root: &Path) -> PathBuf {
        crate::plane::state_dir(root).join("held-files.json")
    }

    /// A project whose `.gitignore` does not name it, as an older one's may not.
    #[test]
    fn no_save_commits_the_list_of_held_files_even_where_nothing_ignores_it() {
        let fixture = committing();
        // The list alone, so that nothing else of the folder is part of what is asked.
        let ignores: String = crate::names::STATE_DIR
            .spellings()
            .map(|state| format!("/{state}/*\n!/{state}/held-files.json\n"))
            .collect();
        std::fs::write(fixture.root.join(".gitignore"), ignores).unwrap();
        run(&fixture.root, &["add", ".gitignore"]);
        run(&fixture.root, &["commit", "-q", "-m", "nothing ignores it"]);
        write(&fixture, "a.md", SECRET);
        assert_eq!(held_paths(&fixture), ["a.md"], "a look writes the list");
        let lists: Vec<String> = crate::names::STATE_DIR
            .spellings()
            .map(|state| format!("{state}/{}", crate::planegit::heldbefore::FILE))
            .collect();
        for list in &lists {
            if !fixture.root.join(list).exists() {
                write(&fixture, list, "{}\n");
            }
            let seen = ask(
                &fixture.root,
                &["status", "--porcelain", "-uall", "--", list],
            );
            assert_eq!(seen, format!("?? {list}\n"), "the premise: git sees it");
        }
        write(&fixture, "other.md", "more\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
        let changed = changed_paths(&fixture.root).unwrap();
        for list in &lists {
            assert_eq!(ask(&fixture.root, &["ls-files", list]), "", "{said}");
            assert!(
                !changed.contains(list),
                "nor is it unsaved work: {changed:?}"
            );
        }
    }

    fn remembered(root: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(remembered_at(root)).unwrap()).unwrap()
    }

    fn remembered_paths(root: &Path) -> Vec<String> {
        let file = remembered(root);
        let files = file["files"].as_array().unwrap();
        files
            .iter()
            .map(|one| one["path"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The window and the command can be of two builds: what a newer one wrote stays.
    #[test]
    fn what_a_newer_build_wrote_beside_a_held_file_is_kept() {
        let fixture = committing();
        write(&fixture, "a.md", SECRET);
        assert_eq!(held_paths(&fixture), ["a.md"]);
        let newer = crate::unknownkeys::as_a_newer_build_writes(&remembered(&fixture.root), &[]);
        std::fs::write(remembered_at(&fixture.root), newer.to_string()).unwrap();
        write(&fixture, "b.md", SECRET);

        assert_eq!(held_paths(&fixture), ["a.md", "b.md"]);

        let mut wanted = newer;
        wanted["files"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({ "path": "b.md", "reason": "value" }));
        assert_eq!(remembered(&fixture.root), wanted);
    }

    /// One of a newer version is asked and never written.
    #[test]
    fn a_newer_versions_list_of_held_files_is_read_and_left_as_it_is() {
        let fixture = committing();
        write(&fixture, "a.md", SECRET);
        assert_eq!(held_paths(&fixture), ["a.md"], "it makes the folder");
        let newer = serde_json::json!({
            "version": 2,
            "files": [{ "path": "run.log", "reason": "value" }],
        })
        .to_string();
        std::fs::write(remembered_at(&fixture.root), &newer).unwrap();
        std::fs::write(fixture.root.join("run.log"), not_text()).unwrap();

        assert_eq!(held_paths(&fixture), ["a.md", "run.log"]);

        let now = std::fs::read_to_string(remembered_at(&fixture.root)).unwrap();
        assert_eq!(now, newer);
    }

    /// Without the list, or with one that is damaged, the newest save that looked still says what
    /// was held, and the list is written again.
    #[test]
    fn a_list_of_held_files_that_is_gone_or_damaged_is_made_again_from_the_journal() {
        for damaged in [None, Some("{\"version\": 1, \"fil"), Some("[]")] {
            let fixture = committing();
            write(&fixture, "run.log", SECRET);
            assert_eq!(fixture.just_save().0, 1, "journalled as held");
            match damaged {
                Some(text) => std::fs::write(remembered_at(&fixture.root), text).unwrap(),
                None => std::fs::remove_file(remembered_at(&fixture.root)).unwrap(),
            }
            std::fs::write(fixture.root.join("run.log"), not_text()).unwrap();

            let (code, said) = fixture.just_save();

            assert_eq!(code, 1, "{damaged:?}: {said}");
            assert_eq!(ask(&fixture.root, &["ls-files", "run.log"]), "", "{said}");
            assert_eq!(remembered_paths(&fixture.root), ["run.log"], "{damaged:?}");
        }
    }

    /// Another process's save holds a file back while the standing looks: neither drops the
    /// other's.
    #[test]
    fn a_look_forgets_nothing_another_look_remembered_meanwhile() {
        let fixture = committing();
        write(&fixture, "a.md", SECRET);

        doing_at(
            &BEFORE_THE_HELD_LOCK,
            |root| {
                let other = serde_json::json!({
                    "version": 1,
                    "files": [{ "path": "theirs.log", "reason": "value" }],
                });
                std::fs::create_dir_all(crate::plane::state_dir(root)).unwrap();
                std::fs::write(remembered_at(root), other.to_string()).unwrap();
            },
            || assert_eq!(held_paths(&fixture), ["a.md"]),
        );

        assert_eq!(remembered_paths(&fixture.root), ["a.md", "theirs.log"]);
    }

    #[test]
    fn writers_at_once_each_keep_what_they_held_back() {
        let fixture = committing();
        let names: Vec<String> = (0..8).map(|n| format!("run-{n}.log")).collect();
        for name in &names {
            write(&fixture, name, "words\n");
        }
        let start = std::sync::Barrier::new(names.len());
        std::thread::scope(|scope| {
            for name in &names {
                let (root, start) = (&fixture.root, &start);
                scope.spawn(move || {
                    start.wait();
                    let held = blockedby::HeldFile::whole(name, HeldFor::Unreadable);
                    crate::planegit::heldbefore::also(root, &[held]);
                });
            }
        });
        assert_eq!(remembered_paths(&fixture.root), names);
    }

    /// Two workspaces are gone, and what the file holds says which it was in.
    #[test]
    fn a_held_file_of_a_renamed_workspace_is_matched_by_its_text_first() {
        let shared = "a line every workspace starts with\n".repeat(10);
        let of = |name: &str| format!("{shared}what {name} is for, in its own words\n");
        let fixture = committing();
        for name in ["0old", "a"] {
            write(
                &fixture,
                &format!("workspaces/{name}/workspace.md"),
                &of(name),
            );
        }
        assert_eq!(fixture.just_save().0, 0);
        for name in ["0old", "a"] {
            std::fs::remove_dir_all(fixture.root.join("workspaces").join(name)).unwrap();
        }
        let held = format!("{}password: hunter2is\n", of("a"));
        write(&fixture, "workspaces/b/workspace.md", &held);

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(
            standing(&fixture.root).held[0].was.as_deref(),
            Some("workspaces/a/workspace.md")
        );
        for (name, kept) in [("a", true), ("0old", false)] {
            let path = format!("workspaces/{name}/workspace.md");
            let there = !ask(&fixture.root, &["ls-files", &path]).is_empty();
            assert_eq!(there, kept, "{path}: {said}");
        }
    }

    /// Where its text says nothing either, two gone workspaces that had one do not.
    #[test]
    fn a_file_two_gone_workspaces_had_says_nothing_of_where_a_held_one_was() {
        let fixture = committing();
        for (name, text) in [("0old", "the first of two\n"), ("a", "another\n")] {
            write(&fixture, &format!("workspaces/{name}/workspace.md"), text);
        }
        assert_eq!(fixture.just_save().0, 0);
        for name in ["0old", "a"] {
            std::fs::remove_dir_all(fixture.root.join("workspaces").join(name)).unwrap();
        }
        write(&fixture, "workspaces/b/workspace.md", SECRET);

        assert_eq!(standing(&fixture.root).held[0].was, None);
    }

    /// A name git could take for a pattern is only a name.
    #[cfg(unix)]
    #[test]
    fn a_moved_file_whose_old_name_reads_as_a_pattern_keeps_it_committed() {
        for old in [":!old.md", ":(x)old.md", ":old.md"] {
            let fixture = committing();
            let body = "a line of ordinary words\n".repeat(20);
            write(&fixture, old, &body);
            run(&fixture.root, &["add", "-A"]);
            run(&fixture.root, &["commit", "-q", "-m", "a name"]);
            std::fs::remove_file(fixture.root.join(old)).unwrap();
            write(&fixture, "new.md", &format!("{body}password: hunter2is\n"));

            assert_eq!(standing(&fixture.root).held[0].was.as_deref(), Some(old));
        }
    }

    /// What is remembered of it is its name and why, never what it holds.
    #[test]
    fn what_is_remembered_of_a_held_file_is_its_name_and_reason() {
        let fixture = committing();
        write(&fixture, "held.md", SECRET);
        assert_eq!(held_paths(&fixture), ["held.md"]);
        let file = crate::plane::state_dir(&fixture.root).join("held-files.json");
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            kept,
            serde_json::json!({
                "version": 1,
                "files": [{ "path": "held.md", "reason": "value" }],
            })
        );

        std::fs::remove_file(fixture.root.join("held.md")).unwrap();
        assert_eq!(held_paths(&fixture), Vec::<String>::new());
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept["files"], serde_json::json!([]));
    }

    /// A save of one file says nothing of the others: what they were held for is still so.
    #[test]
    fn a_save_of_one_file_forgets_no_other_held_file() {
        let fixture = committing();
        write(&fixture, "a.md", SECRET);
        write(&fixture, "b.md", "password: correcthorse9\n");
        assert_eq!(fixture.just_save().0, 1);
        let found = super::super::secrets_on_disk(&fixture.root, "b.md");
        let mark = blockedby::mark_of("b.md", &found[0]);
        let mut said = String::new();
        let code =
            crate::planegit::heldacts::not_a_secret(&fixture.root, "b.md", &mark, &mut |line| {
                said.push_str(&format!("{line}\n"));
            });
        assert_eq!(code, Some(0), "{said}");

        let (_, said) = fixture.save_with("a.md", b"\0\0\x01 not text now");

        assert_eq!(ask(&fixture.root, &["ls-files", "a.md"]), "", "{said}");
        assert_eq!(held_paths(&fixture), ["a.md"]);
    }

    /// Moved over a file already saved, and held: both files stay as they were saved.
    #[test]
    fn a_file_moved_over_another_and_held_keeps_both_committed() {
        let fixture = committing();
        let body = "a line of ordinary words\n".repeat(20);
        write(&fixture, "a.md", &body);
        write(&fixture, "b.md", "something else altogether\n");
        assert_eq!(fixture.just_save().0, 0);
        std::fs::remove_file(fixture.root.join("a.md")).unwrap();
        write(&fixture, "b.md", &format!("{body}password: hunter2is\n"));
        write(&fixture, "other.md", "more\n");

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:a.md"]), body);
        assert_eq!(
            ask(&fixture.root, &["show", "HEAD:b.md"]),
            "something else altogether\n"
        );
    }

    /// A file that gains a value between the look and its staging is taken out again even where
    /// the save then refuses for another file.
    #[test]
    fn a_refusal_after_the_staging_leaves_no_flagged_file_staged() {
        let fixture = committing();
        write(&fixture, "late.md", "# the deploy\n");
        write(&fixture, "other.md", "more\n");

        let (code, said) = doing_at(
            &BEFORE_THE_ADD,
            |root| {
                std::fs::write(root.join("late.md"), SECRET).unwrap();
                let _ = std::fs::hard_link(root.join("other.md"), root.join("again.md"));
            },
            || fixture.just_save(),
        );

        assert_eq!(code, 1, "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", "late.md"]), "", "{said}");
        assert!(!stores(&fixture.root, "hunter2is"), "{said}");
    }

    /// One sentence for all of them names the file purlis is surest of.
    #[test]
    fn the_sentence_for_several_held_files_names_the_surest() {
        let fixture = Fixture::plane();
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        write(&fixture, "a.md", SECRET);
        write(&fixture, "b.md", &format!("use {token}\n"));
        let said = standing(&fixture.root).held_said().expect("held files");
        assert!(said.contains("b.md, line 1"), "{said}");
        assert!(said.contains("1 more file"), "{said}");
    }

    /// Whatever else stops the save, the files it would hold back are still named.
    #[test]
    fn held_files_are_listed_while_something_else_blocks_the_save() {
        let fixture = Fixture::plane();
        write(&fixture, "held.md", SECRET);
        std::fs::write(
            fixture.root.join("charter.toml"),
            "[plane]\nname = \"fixture\"\nmode = \"push\"\nbranch = \"trunk\"\n",
        )
        .unwrap();
        let seen = standing(&fixture.root);
        assert_eq!(seen.stage, Stage::Blocked);
        assert_eq!(held_paths(&fixture), ["held.md"]);
    }

    /// What a held file holds is remembered by its stamp, and what is allowed is asked each time:
    /// a second look opens nothing, and an entry committed since still answers.
    #[test]
    fn a_second_look_at_a_held_file_opens_no_file_and_still_hears_the_allowlist() {
        let fixture = Fixture::plane();
        write(&fixture, "held.md", SECRET);
        let file = fixture.root.join("held.md");
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        let opened = || {
            READS
                .lock()
                .unwrap()
                .iter()
                .filter(|one| **one == file)
                .count()
        };

        assert_eq!(held_paths(&fixture), ["held.md"]);
        assert_eq!(opened(), 1);
        assert_eq!(held_paths(&fixture), ["held.md"]);
        assert_eq!(opened(), 1, "the second look opened it again");

        write(
            &fixture,
            crate::scanallow::NEW_FILE,
            &crate::scanallow::with_entry(
                None,
                "held.md",
                &crate::scanallow::fingerprint("hunter2is"),
            ),
        );
        run(&fixture.root, &["add", crate::scanallow::NEW_FILE]);
        run(&fixture.root, &["commit", "-q", "-m", "allowed"]);
        assert_eq!(held_paths(&fixture), Vec::<String>::new());
        assert_eq!(opened(), 1, "a new entry is no reason to open it");
    }

    /// Once the rest is saved, a held file starts no attempt and writes no journal line, however
    /// long it waits.
    #[test]
    fn auto_save_tries_nothing_over_two_retry_periods_with_only_held_files_left() {
        let (fixture, _bare) = published();
        fixture.with_settings("[plane]\nname = \"fixture\"\nmode = \"push\"\n");
        write(&fixture, "held.md", SECRET);
        write(&fixture, "other.md", "more\n");
        let (code, said) = fixture.just_save();
        assert_eq!(code, 0, "{said}");
        let lines = journal(&fixture.root).len();
        let plane = crate::planesave::Settings::read(&fixture.root).plane;
        assert!(crate::autosave::on(&plane), "the premise");

        let mut quiet = crate::autosave::Quiet::default();
        let start = std::time::Instant::now();
        let look = |quiet: &mut crate::autosave::Quiet, after: Duration| {
            let seen = standing(&fixture.root);
            assert_eq!(seen.held.len(), 1, "{:?}", seen.held);
            quiet.tick(start + after, &plane, &seen, &fingerprint(&fixture.root))
        };
        for step in 0..=4 {
            assert_eq!(
                look(&mut quiet, crate::autosave::RETRY_AFTER / 2 * step),
                crate::autosave::Decision::Wait,
                "half period {step}"
            );
        }
        assert_eq!(journal(&fixture.root).len(), lines);

        // Mended, it is a change like any other.
        write(&fixture, "held.md", "# the deploy\n");
        assert!(crate::autosave::worth_saving(&standing(&fixture.root)));
    }

    /// Everything held back is no failure: quitting says so apart from a refused commit.
    #[test]
    fn quitting_with_only_held_files_reports_no_failed_save() {
        let fixture = committing();
        write(&fixture, "held.md", SECRET);
        assert_eq!(
            crate::autosave::at_quit(&fixture.root, Duration::from_secs(5)),
            crate::autosave::AtQuit::Nothing
        );
        assert!(journal(&fixture.root).is_empty(), "no save was tried");
    }

    /// The same where the file gained its value once the app had begun to quit.
    #[test]
    fn quitting_reports_a_file_held_back_as_it_is_staged_as_held_and_not_refused() {
        let fixture = committing();
        write(&fixture, "late.md", "# the deploy\n");
        assert_eq!(standing(&fixture.root).changed, ["late.md"], "the premise");

        let quit = doing_at(
            &BEFORE_THE_ADD,
            |root| std::fs::write(root.join("late.md"), SECRET).unwrap(),
            || crate::autosave::at_quit(&fixture.root, Duration::from_secs(5)),
        );

        assert_eq!(quit, crate::autosave::AtQuit::Held);
        assert_eq!(held_paths(&fixture), ["late.md"]);
        let last = journal(&fixture.root).pop().expect("journalled");
        assert_eq!(last["outcome"], "held", "{last}");
    }

    /// Holding a file back cannot take a credential out of a commit already made.
    #[test]
    fn a_credential_already_in_a_commit_still_blocks_the_push() {
        let (fixture, bare) = published();
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        write(&fixture, "deploy.md", &format!("use {token}\n"));
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "by hand"]);
        write(&fixture, "held.md", SECRET);
        let before = ask(&bare, &["rev-parse", "main"]);

        let (pushed, said) = push(&fixture, false);

        assert_eq!(pushed.outcome, Outcome::Blocked, "{said}");
        assert_eq!(pushed.detail, PUSH_SECRET_REFUSED);
        assert_eq!(ask(&bare, &["rev-parse", "main"]), before);
    }
}

/// ADR 0141, #10575: the save and the standing ask the allowlist as `HEAD` has it.
mod the_allowlist {
    use super::*;

    fn entry(value: &str) -> String {
        format!(
            "[[allow]]\nfingerprint = \"{}\"\nreason = \"a fixture\"\n",
            crate::scanallow::fingerprint(value)
        )
    }

    fn commit(fixture: &Fixture, path: &str, text: &str) {
        std::fs::write(fixture.root.join(path), text).unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "by the person"]);
    }

    fn holds(fixture: &Fixture, path: &str) -> bool {
        held_paths(fixture).iter().any(|held| held == path)
    }

    #[test]
    fn a_committed_entry_lets_its_value_through_the_save_and_the_standing_alike() {
        for name in crate::scanallow::spellings() {
            let fixture = Fixture::plane();
            std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();
            assert!(holds(&fixture, "notes.md"));

            run(&fixture.root, &["add", "README.md"]);
            std::fs::write(fixture.root.join(name), entry("hunter2is")).unwrap();
            run(&fixture.root, &["add", name]);
            run(
                &fixture.root,
                &["commit", "-q", "-m", "an entry", "--", name],
            );

            assert!(!holds(&fixture, "notes.md"), "{name}");
            let (code, said) = fixture.just_save();
            assert_eq!(code, 0, "{name}: {said}");
            assert_eq!(fixture.head_subject(), "a save", "{name}: {said}");
        }
    }

    #[test]
    fn an_entry_not_committed_yet_lets_nothing_through() {
        let fixture = Fixture::plane();
        std::fs::write(
            fixture.root.join(crate::scanallow::FILE),
            entry("hunter2is"),
        )
        .unwrap();
        let (code, said) = fixture.save_with("notes.md", b"password: hunter2is\n");

        assert_eq!(code, 1, "{said}");
        assert!(
            said.contains("notes.md:1  (credential assignment)"),
            "{said}"
        );
        assert!(holds(&fixture, "notes.md"));
    }

    #[test]
    fn an_allowed_value_never_answers_for_another_in_its_file() {
        let fixture = Fixture::plane();
        commit(&fixture, crate::scanallow::FILE, &entry("hunter2is"));
        let text = format!("password: hunter2is\n\nand {}\n", token());
        let (code, said) = fixture.save_with("notes.md", text.as_bytes());

        assert_eq!(code, 1, "{said}");
        assert!(
            said.contains("notes.md:3  (a token by its forge's prefix)"),
            "{said}"
        );
        let held = standing(&fixture.root).held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert_eq!(held[0].found.len(), 1, "{held:?}");
        assert_eq!(held[0].found[0].line, Some(3));
    }

    #[test]
    fn an_entry_taken_away_flags_a_file_nobody_touched_since() {
        let fixture = Fixture::plane();
        commit(&fixture, crate::scanallow::FILE, &entry("hunter2is"));
        let notes = fixture.root.join("notes.md");
        std::fs::write(&notes, "password: hunter2is\n").unwrap();
        // Settled, so what it holds is remembered.
        std::fs::File::options()
            .write(true)
            .open(&notes)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        assert!(!holds(&fixture, "notes.md"));

        std::fs::write(fixture.root.join(crate::scanallow::FILE), "").unwrap();
        run(&fixture.root, &["add", crate::scanallow::FILE]);
        run(&fixture.root, &["commit", "-q", "-m", "no entry"]);

        assert!(holds(&fixture, "notes.md"));
    }

    /// One entry for one private key lets it through the save, the commit scan and the push
    /// scan, and a different key with the same header through none of them.
    #[test]
    fn one_entry_for_a_private_key_answers_in_the_save_the_commit_and_the_push() {
        let header = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
        let pem = |mark: &str| {
            let line = format!("MIIEvQIBADANBgkqhkiG9w0{mark}").repeat(2);
            format!("{header}\n{line}\n{}\n", header.replace("BEGIN", "END"))
        };
        let print = secretshape::private_keys(&pem("BAQEFAASC"))[0].fingerprint();
        let allow = format!("[[allow]]\nfingerprint = \"{print}\"\nreason = \"a fixture\"\n");
        for (mark, let_through) in [("BAQEFAASC", true), ("Zz9EFAASC", false)] {
            let (fixture, bare) = published();
            commit(&fixture, crate::scanallow::FILE, &allow);
            std::fs::write(fixture.root.join("test.pem"), pem(mark)).unwrap();

            assert_eq!(!holds(&fixture, "test.pem"), let_through, "{mark}");
            run(&fixture.root, &["add", "test.pem"]);
            let scan = crate::diffscan::checked(&fixture.root).unwrap();
            assert_eq!(scan.refused.is_empty(), let_through, "{mark}");
            let (code, said) = fixture.save_with("other.md", b"more\n");
            assert_eq!(code, 0, "{mark}: {said}");
            assert_eq!(!said.contains("test.pem"), let_through, "{mark}: {said}");

            // Committed by hand, it is the push's scan that reads it.
            run(&fixture.root, &["add", "-A"]);
            crate::testgit::run(&fixture.root, &["commit", "-q", "-m", "by hand"]);
            let before = ask(&bare, &["rev-parse", "main"]);
            let (pushed, said) = push(&fixture, false);
            assert_eq!(
                pushed.outcome == Outcome::Pushed,
                let_through,
                "{mark}: {said}"
            );
            assert_eq!(
                ask(&bare, &["rev-parse", "main"]) != before,
                let_through,
                "{mark}: {said}"
            );
        }
    }

    #[test]
    fn no_save_takes_a_change_to_the_allowlist_not_even_the_windows() {
        for name in crate::scanallow::spellings() {
            for trigger in [
                Trigger::Cli,
                Trigger::Quiet,
                Trigger::SessionEnd,
                Trigger::Quit,
                Trigger::Manual,
            ] {
                let fixture = Fixture::plane();
                std::fs::write(fixture.root.join(name), entry("hunter2is")).unwrap();

                let (_, said) = saved_as(&fixture.root, trigger);

                assert!(said.contains(name), "{trigger:?}: {said}");
                assert!(said.contains(ALLOWLIST_CHANGED), "{trigger:?}: {said}");
                assert_eq!(fixture.head_subject(), "one", "{trigger:?}: {said}");
                assert_eq!(fixture.staged(), "", "{trigger:?}: {said}");
            }
        }
    }

    /// Moved with nothing in it changed, to its other name or to one that is no allowlist's: what is
    /// committed keeps it under the name it had.
    #[test]
    fn a_move_of_the_allowlist_leaves_it_committed_under_its_old_name() {
        let [new, old] = [crate::scanallow::NEW_FILE, crate::scanallow::FILE];
        assert_ne!(new, old, "the premise");
        for (from, to) in [(old, new), (new, old), (new, "kept.toml")] {
            for staged in [false, true] {
                let fixture = Fixture::plane();
                commit(&fixture, from, &entry("one-value"));
                std::fs::write(fixture.root.join("other.md"), "more\n").unwrap();
                std::fs::rename(fixture.root.join(from), fixture.root.join(to)).unwrap();
                if staged {
                    run(&fixture.root, &["add", "-A"]);
                }

                let (code, said) = saved_as(&fixture.root, Trigger::Manual);

                let case = format!("{from} to {to}, staged {staged}: {said}");
                assert_eq!(code, 0, "{case}");
                assert!(said.contains(ALLOWLIST_CHANGED), "{case}");
                assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
                assert_eq!(
                    ask(&fixture.root, &["show", &format!("HEAD:{from}")]),
                    entry("one-value"),
                    "{case}"
                );
                if crate::scanallow::is_the_file(to) {
                    assert_eq!(ask(&fixture.root, &["ls-files", to]), "", "{case}");
                }
                assert!(fixture.root.join(to).is_file(), "{case}");
            }
        }
    }

    /// One made after the look, and before the staging.
    #[test]
    fn a_change_to_the_allowlist_made_while_a_save_works_is_not_taken() {
        let fixture = Fixture::plane();
        let name = crate::scanallow::NEW_FILE;
        commit(&fixture, name, &entry("one-value"));
        std::fs::write(fixture.root.join("other.md"), "more\n").unwrap();

        let (code, said) = doing_at(
            &BEFORE_THE_ADD,
            move |root| std::fs::write(root.join(name), entry("hunter2is")).unwrap(),
            || saved_as(&fixture.root, Trigger::Manual),
        );

        assert_eq!(code, 0, "{said}");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
        assert_eq!(
            ask(&fixture.root, &["show", &format!("HEAD:{name}")]),
            entry("one-value"),
            "{said}"
        );
        assert!(said.contains(ALLOWLIST_CHANGED), "{said}");
        assert_eq!(fixture.staged(), "", "{said}");
    }

    /// A chat's edit of it beside an ordinary file: the window's Save takes the file, leaves the
    /// edit on disk and names it, and the project is not blocked by it.
    #[test]
    fn the_windows_save_takes_the_rest_and_leaves_an_edit_of_the_allowlist() {
        let fixture = Fixture::plane();
        let name = crate::scanallow::NEW_FILE;
        commit(&fixture, name, &entry("one-value"));
        let edited = [entry("one-value"), entry("hunter2is")].concat();
        std::fs::write(fixture.root.join(name), &edited).unwrap();
        std::fs::write(fixture.root.join("other.md"), "more\n").unwrap();
        // Staged by hand as well: what is staged is no way past it.
        run(&fixture.root, &["add", name]);

        let (code, said) = saved_as(&fixture.root, Trigger::Manual);

        assert_eq!(code, 0, "{said}");
        assert_eq!(
            ask(&fixture.root, &["show", "HEAD:other.md"]),
            "more\n",
            "{said}"
        );
        assert_eq!(
            ask(&fixture.root, &["show", &format!("HEAD:{name}")]),
            entry("one-value")
        );
        assert_eq!(
            std::fs::read_to_string(fixture.root.join(name)).unwrap(),
            edited
        );
        assert!(
            said.contains(name) && said.contains(ALLOWLIST_CHANGED),
            "{said}"
        );
        let seen = standing(&fixture.root);
        assert_ne!(seen.stage, Stage::Blocked);
        assert_eq!(
            (seen.held[0].path.as_str(), seen.held[0].reason),
            (name, HeldFor::Allowlist)
        );
    }
}

// --------------------------------------------------------------------------------------- //
// a push record that cannot be written is said (#1144)                                      //
// --------------------------------------------------------------------------------------- //

#[test]
fn a_push_record_that_cannot_be_written_is_carried_on_the_result_and_said() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // A directory where the record goes: no write lands there, as on a full disk.
    std::fs::create_dir_all(push_record_path(root)).unwrap();

    let blocked = record_push(root, PushResult::of(Outcome::Blocked, "main"), "abc");
    let pushed = record_push(root, PushResult::of(Outcome::Pushed, "main"), "abc");
    let mut said = Vec::new();
    let told = said_if_unrecorded(blocked.clone(), &mut |line| said.push(line));

    assert!(blocked.unrecorded.is_some(), "{blocked:?}");
    assert!(
        pushed.unrecorded.is_some(),
        "a stale record left in place is as wrong as one never written: {pushed:?}"
    );
    assert_eq!(told, blocked, "saying it changes nothing of the result");
    assert!(
        matches!(said.as_slice(), [Say::Warn(line)] if line.contains("not recorded")),
        "{said:?}"
    );
}

#[test]
fn a_push_record_written_or_cleared_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let blocked = record_push(root, PushResult::of(Outcome::Blocked, "main"), "abc");
    let pushed = record_push(root, PushResult::of(Outcome::Pushed, "main"), "abc");
    let mut said = Vec::new();
    said_if_unrecorded(blocked.clone(), &mut |line| said.push(line));

    assert_eq!(blocked.unrecorded, None);
    assert_eq!(pushed.unrecorded, None);
    assert!(!push_record_path(root).exists(), "a clean push clears it");
    assert!(said.is_empty(), "{said:?}");
}

/// A token-shaped value, built where it is used so no source file holds one.
fn token() -> String {
    ["ghp", "_0123456789abcdefABCDEF"].concat()
}

/// A plane on a stand-in forge that already has the plane's commit, and knows it has it.
fn published() -> (Fixture, PathBuf) {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/main",
        ],
    );
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    (fixture, bare)
}

/// SQ-7: a commit made by hand in the plane, then pushed by a save, is scanned before it is
/// pushed. A credential in its files or its message stops the push; nothing reaches the remote,
/// the value is never said, and the outcome is recorded as blocked.
#[test]
fn a_saves_push_of_a_hand_made_commit_holding_a_credential_is_refused() {
    for (file, message) in [
        (format!("T={}\n", token()), "by hand".to_owned()),
        ("plain\n".to_owned(), format!("by hand\n\nwith {}", token())),
    ] {
        let (fixture, bare) = published();
        let before = ask(&bare, &["rev-parse", "main"]);
        std::fs::write(fixture.root.join("notes.md"), &file).unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", &message]);

        let (pushed, said) = push(&fixture, false);

        assert_eq!(pushed.outcome, Outcome::Blocked, "{said}");
        assert_eq!(pushed.detail, PUSH_SECRET_REFUSED);
        assert!(said.contains("Not pushed"), "{said}");
        assert!(!said.contains(&token()), "{said}");
        assert_eq!(ask(&bare, &["rev-parse", "main"]), before, "{said}");
        assert_eq!(
            push_record(&fixture.root).unwrap()["outcome"],
            "blocked",
            "{said}"
        );
    }
}

/// A save's push to an origin that cannot be asked what it has, sending more commits than are
/// read for such a remote, is refused saying what a save needs: origin reached and asked. It is
/// never told to push some other way.
#[test]
fn a_saves_push_past_what_is_read_for_an_origin_that_cannot_be_asked_says_what_to_check() {
    let (fixture, bare) = published();
    let head = run(&fixture.root, &["rev-parse", "HEAD"]).trim().to_owned();
    let branch = run(&fixture.root, &["symbolic-ref", "HEAD"])
        .trim()
        .to_owned();
    let mut stream = String::new();
    for at in 1..=crate::diffscan::UNASKED_AT_MOST + 1 {
        stream.push_str(&format!(
            "commit {branch}\nmark :{at}\ncommitter A <a@b> 0 +0000\ndata 0\n"
        ));
        if at == 1 {
            stream.push_str(&format!("from {head}\n"));
        } else {
            stream.push_str(&format!("from :{}\n", at - 1));
        }
        stream.push('\n');
    }
    let mut fed = crate::forklock::spawn(
        std::process::Command::new("git")
            .args(["fast-import", "--quiet"])
            .current_dir(&fixture.root)
            .stdin(std::process::Stdio::piped()),
    )
    .unwrap();
    std::io::Write::write_all(fed.stdin.as_mut().unwrap(), stream.as_bytes()).unwrap();
    assert!(fed.wait().unwrap().success());
    std::fs::remove_dir_all(&bare).unwrap();

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Blocked, "{said}");
    assert!(said.contains("Not pushed"), "{said}");
    assert!(said.contains("origin could not be asked"), "{said}");
    assert!(said.contains("`purlis save`"), "{said}");
    assert!(!said.contains("worktree push"), "{said}");
}

/// What origin has is asked of origin: a commit it does not have is scanned before a save
/// pushes it, whatever the plane's own refs say origin has.
#[test]
fn a_saves_push_scans_what_origin_lacks_whatever_the_planes_own_refs_say() {
    let (fixture, bare) = published();
    let before = ask(&bare, &["rev-parse", "main"]);
    std::fs::write(fixture.root.join("notes.md"), format!("T={}\n", token())).unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "by hand"]);
    std::fs::write(fixture.root.join("notes.md"), "plain\n").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "tidy"]);
    run(
        &fixture.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Blocked, "{said}");
    assert_eq!(pushed.detail, PUSH_SECRET_REFUSED);
    assert_eq!(ask(&bare, &["rev-parse", "main"]), before, "{said}");
}

/// A credential origin already has, on any branch, is not the save's to answer for: origin
/// says it has it, and only what the push sends is read.
#[test]
fn a_saves_push_leaves_out_what_origin_says_it_has() {
    let (fixture, bare) = published();
    std::fs::write(fixture.root.join("old.md"), format!("T={}\n", token())).unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "long ago"]);
    run(
        &fixture.root,
        &[
            "push",
            "-q",
            &bare.display().to_string(),
            "HEAD:refs/heads/kept",
        ],
    );
    run(
        &fixture.root,
        &["update-ref", "-d", "refs/remotes/origin/main"],
    );
    std::fs::write(fixture.root.join("notes.md"), "plain\n").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "plain"]);

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Pushed, "{said}");
}

/// Train 77 review: a scan git cannot answer refuses the save's push (fail closed). The blob a
/// hand-made commit adds is taken out of the object store, so the push scan cannot read it:
/// nothing is pushed, the outcome is blocked, and the save says it could not scan.
#[test]
fn a_saves_push_whose_scan_git_cannot_answer_is_refused() {
    let (fixture, bare) = published();
    let before = ask(&bare, &["rev-parse", "main"]);
    std::fs::write(
        fixture.root.join("notes.md"),
        "plain, and unreadable soon\n",
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "by hand"]);
    let blob = ask(&fixture.root, &["rev-parse", "HEAD:notes.md"]);
    let blob = blob.trim();
    let objects = fixture.root.join(".git/objects");
    std::fs::remove_file(objects.join(&blob[..2]).join(&blob[2..])).expect("a loose blob");

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Blocked, "{said}");
    assert!(
        pushed.detail.starts_with("purlis could not scan"),
        "{}: {said}",
        pushed.detail
    );
    assert_eq!(ask(&bare, &["rev-parse", "main"]), before, "{said}");
    assert_eq!(push_record(&fixture.root).unwrap()["outcome"], "blocked");
}

/// The save's own scan lets personal data through — a plane's memory names people — so its push
/// does not refuse it either, and a clean commit made by hand is pushed as before.
#[test]
fn a_saves_push_of_personal_data_or_of_nothing_secret_goes_on() {
    let (fixture, bare) = published();
    std::fs::write(
        fixture.root.join("personas/steward/memory/people.md"),
        format!("Ada is {}\n", ["ada", "@lovelace.dev"].concat()),
    )
    .unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(
        &fixture.root,
        &[
            "commit",
            "-q",
            "-m",
            &format!(
                "people\n\nCo-Authored-By: Ada <{}>",
                ["ada", "@lovelace.dev"].concat()
            ),
        ],
    );

    let (pushed, said) = push(&fixture, false);

    assert_eq!(pushed.outcome, Outcome::Pushed, "{said}");
    assert_eq!(
        ask(&bare, &["rev-parse", "main"]),
        ask(&fixture.root, &["rev-parse", "HEAD"]),
        "{said}"
    );
}

// --------------------------------------------------------------------------------------- //
// resolving a save's conflict from the window (qw382)                                      //
// --------------------------------------------------------------------------------------- //

/// A plane whose own commit changes `theirs.md` the other way from the remote's, so a replay
/// of it stops on a conflict there.
fn a_plane_that_conflicts_with_its_remote() -> (Fixture, PathBuf) {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("theirs.md"), "mine, not theirs").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    (fixture, bare)
}

fn resolve_start(fixture: &Fixture) -> resolve::Settled {
    resolve::start(&fixture.root, &mut |_: Say| {})
}

fn resolve_continue(fixture: &Fixture, shown: &[&str]) -> resolve::Settled {
    let shown: Vec<String> = shown.iter().map(|s| (*s).to_string()).collect();
    resolve::carry_on(&fixture.root, &shown, &[], &mut |_: Say| {})
}

/// The resolve folder a Resolve cut for `fixture` (#5824 F7): where the conflict is settled.
fn folder(fixture: &Fixture) -> PathBuf {
    resolvefolder::folder(&fixture.root)
}

/// The subject of the merge a Resolve commits.
const MERGED: &str = "Bring main into this machine's saves";

#[test]
fn resolve_stops_on_the_conflict_and_continue_lands_it_once_the_markers_are_gone() {
    let (fixture, bare) = a_plane_that_conflicts_with_its_remote();

    assert_eq!(
        resolve_start(&fixture),
        resolve::Settled::Stopped(vec!["theirs.md".into()])
    );
    assert_eq!(standing(&fixture.root).stopped_by, Some(RESOLVING));
    assert!(
        gitstate::stopped(&fixture.root).is_none(),
        "the root never stops"
    );
    assert_eq!(
        resolve::sides(&fixture.root),
        Some(("theirs".to_string(), "mine".to_string()))
    );

    // The markers are still there: nothing is staged, and the folder stays as it is.
    let refused = resolve_continue(&fixture, &["theirs.md"]);
    assert!(
        matches!(&refused, resolve::Settled::Refused(why) if why.contains("conflict markers")),
        "{refused:?}"
    );
    assert_eq!(
        gitstate::unmerged(&folder(&fixture)),
        vec!["theirs.md".to_string()]
    );

    std::fs::write(folder(&fixture).join("theirs.md"), "both").unwrap();
    assert_eq!(
        resolve_continue(&fixture, &["theirs.md"]),
        resolve::Settled::Replayed
    );
    assert_eq!(
        run(&fixture.root, &["log", "--format=%s", "-1"]).trim(),
        MERGED
    );
    assert_eq!(
        std::fs::read_to_string(fixture.root.join("theirs.md")).unwrap(),
        "both"
    );
    let left = gitstate::stopped(&fixture.root);
    assert!(left.is_none(), "{left:?}");

    let (code, said) = pressed_save(&fixture);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        MERGED,
        "{said}"
    );
}

/// **A conflict a save's retry or an Update meets is settled by Resolve, never in a terminal**
/// (#5824 F7): the save says to press Resolve, the standing offers it, Update's answer names it,
/// and no git command for a person to type is said anywhere. Resolve then settles it in its folder.
#[test]
fn a_conflict_a_save_or_update_meets_is_settled_by_resolve_never_in_a_terminal() {
    let (fixture, bare) = a_plane_that_conflicts_with_its_remote();

    let (_, said) = pressed_save(&fixture);

    assert!(said.contains("Press Resolve"), "{said}");
    let got = standing(&fixture.root);
    assert!(got.resolve_offered, "{got:?}");
    let update = update::Left::Conflict(vec!["theirs.md".into()]).said("pull request");
    for words in [said.as_str(), update.as_str(), TO_RESOLVE] {
        assert!(!words.contains("git rebase"), "{words}");
        assert!(!words.contains("--continue"), "{words}");
    }
    assert!(update.contains(TO_RESOLVE), "{update}");

    assert_eq!(
        resolve_start(&fixture),
        resolve::Settled::Stopped(vec!["theirs.md".into()])
    );
    assert!(
        !standing(&fixture.root).resolve_offered,
        "Resolve is open, not offered"
    );
    std::fs::write(folder(&fixture).join("theirs.md"), "both").unwrap();
    assert_eq!(
        resolve_continue(&fixture, &["theirs.md"]),
        resolve::Settled::Replayed
    );
    let (pushed, _) = resolve::push_after(&fixture.root, &mut |_: Say| {});
    assert_eq!(pushed.map(|res| res.outcome), Some(Outcome::Pushed));
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        MERGED
    );
    assert_ne!(standing(&fixture.root).stage, Stage::Blocked);
}

#[test]
fn continue_stages_only_the_files_in_conflict() {
    let (fixture, _) = a_plane_that_conflicts_with_its_remote();
    resolve_start(&fixture);
    std::fs::write(folder(&fixture).join("theirs.md"), "both").unwrap();

    // A file not in conflict is never staged by the window.
    let outside = resolve_continue(&fixture, &["theirs.md", "README.md"]);
    assert!(
        matches!(&outside, resolve::Settled::Refused(why) if why.contains("`README.md`")),
        "{outside:?}"
    );
    // Nor is a commit continued with something else staged beside it.
    std::fs::write(folder(&fixture).join("other.md"), "other").unwrap();
    run(&folder(&fixture), &["add", "other.md"]);
    let staged = resolve_continue(&fixture, &["theirs.md"]);
    assert!(
        matches!(&staged, resolve::Settled::Refused(why) if why.contains("`other.md`")),
        "{staged:?}"
    );
    assert!(
        resolvefolder::resolving(&fixture.root).is_some(),
        "still open"
    );
}

#[test]
fn abort_removes_the_folder_and_the_plane_is_where_it_was() {
    let (fixture, _) = a_plane_that_conflicts_with_its_remote();
    let before = ask(&fixture.root, &["rev-parse", "HEAD"]);
    resolve_start(&fixture);

    assert_eq!(resolve::abort(&fixture.root), resolve::Settled::Aborted);

    assert!(gitstate::stopped(&fixture.root).is_none());
    assert!(!folder(&fixture).exists());
    assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
    assert!(matches!(
        resolve::abort(&fixture.root),
        resolve::Settled::Refused(_)
    ));
}

#[test]
fn resolve_with_nothing_in_conflict_replays_and_forgets_the_record() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    tracks_what_it_pushed(&fixture);
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();
    run(&fixture.root, &["add", "-A"]);
    run(&fixture.root, &["commit", "-q", "-m", "mine"]);
    a_conflict_that_names_nothing(&fixture);

    assert_eq!(resolve_start(&fixture), resolve::Settled::Replayed);
    assert!(push_record(&fixture.root).is_none());
}

/// A plane and its remote with a shared base, and a clone of the remote standing in for
/// somebody else: what the conflicts below are made of.
struct Scene {
    fixture: Fixture,
    theirs: PathBuf,
}

impl Scene {
    /// `base` committed on the plane and pushed, and a second clone at it.
    fn new(base: &[(&str, &[u8])]) -> Scene {
        let fixture = Fixture::plane();
        let bare = fixture.with_a_remote();
        for (path, bytes) in base {
            write(&fixture.root, path, bytes);
        }
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "base"]);
        run(
            &fixture.root,
            &[
                "push",
                "-q",
                &bare.display().to_string(),
                "HEAD:refs/heads/main",
            ],
        );
        tracks_what_it_pushed(&fixture);
        let theirs = fixture.root.parent().unwrap().join("theirs");
        run(
            fixture.root.parent().unwrap(),
            &[
                "clone",
                "-q",
                &bare.display().to_string(),
                &theirs.display().to_string(),
            ],
        );
        run(&theirs, &["config", "user.name", "Other"]);
        run(&theirs, &["config", "user.email", "other@example.invalid"]);
        Scene { fixture, theirs }
    }

    /// A commit on the remote, made in the other clone by `change` and pushed.
    fn theirs(&self, subject: &str, change: impl FnOnce(&Path)) {
        change(&self.theirs);
        run(&self.theirs, &["add", "-A"]);
        run(&self.theirs, &["commit", "-q", "-m", subject]);
        run(&self.theirs, &["push", "-q", "origin", "main"]);
    }

    /// A commit of the plane's own, made by `change`.
    fn mine(&self, subject: &str, change: impl FnOnce(&Path)) {
        change(&self.fixture.root);
        run(&self.fixture.root, &["add", "-A"]);
        run(&self.fixture.root, &["commit", "-q", "-m", subject]);
    }

    fn at(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.fixture.root.join(path)).unwrap_or_default()
    }
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, bytes).unwrap();
}

fn refused_with(settled: &resolve::Settled, words: &str) -> bool {
    matches!(settled, resolve::Settled::Refused(why) if why.contains(words))
}

#[test]
fn a_binary_conflict_is_the_persons_to_settle_and_continue_waits_for_it() {
    let scene = Scene::new(&[("logo.bin", b"base\0bytes")]);
    scene.theirs("theirs", |dir| write(dir, "logo.bin", b"theirs\0bytes"));
    scene.mine("mine", |dir| write(dir, "logo.bin", b"mine\0bytes"));

    assert_eq!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(vec!["logo.bin".into()])
    );
    assert_eq!(
        resolve::conflicts(&scene.fixture.root).by_hand,
        vec!["logo.bin".to_string()]
    );
    let refused = resolve_continue(&scene.fixture, &["logo.bin"]);
    assert!(refused_with(&refused, "`logo.bin`"), "{refused:?}");
    assert!(refused_with(&refused, "terminal"), "{refused:?}");

    // The person keeps this machine's side in the folder and stages it: carried on as staged.
    let settling = resolvefolder::folder(&scene.fixture.root);
    run(&settling, &["checkout", "--ours", "--", "logo.bin"]);
    run(&settling, &["add", "--", "logo.bin"]);
    assert_eq!(
        resolve_continue(&scene.fixture, &["logo.bin"]),
        resolve::Settled::Replayed
    );
    assert_eq!(scene.at("logo.bin"), b"mine\0bytes");
}

#[test]
fn a_file_one_side_deleted_is_never_carried_on_with_the_other_sides_copy() {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| {
        std::fs::remove_file(dir.join("a.md")).unwrap()
    });

    assert!(matches!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(_)
    ));
    assert_eq!(
        resolve::conflicts(&scene.fixture.root).by_hand,
        vec!["a.md".to_string()]
    );
    let refused = resolve_continue(&scene.fixture, &["a.md"]);
    assert!(refused_with(&refused, "`a.md`"), "{refused:?}");
    assert!(
        resolvefolder::resolving(&scene.fixture.root).is_some(),
        "still open"
    );
}

#[test]
fn a_change_git_carried_through_a_rename_is_kept_and_continue_accepts_it() {
    let scene = Scene::new(&[("a.md", b"one\n"), ("b.md", b"first\nsecond\n")]);
    scene.theirs("theirs", |dir| {
        write(dir, "a.md", b"theirs\n");
        run(dir, &["mv", "b.md", "c.md"]);
    });
    scene.mine("mine", |dir| {
        write(dir, "a.md", b"mine\n");
        write(dir, "b.md", b"first\nsecond, mine\n");
    });

    assert_eq!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(vec!["a.md".into()])
    );
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"both\n",
    );

    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Replayed
    );
    assert_eq!(scene.at("c.md"), b"first\nsecond, mine\n");
}

#[test]
fn a_cleanly_merged_file_staged_otherwise_stops_continue() {
    let scene = Scene::new(&[("a.md", b"one\n"), ("b.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| {
        write(dir, "a.md", b"mine\n");
        write(dir, "b.md", b"mine\n");
    });
    resolve_start(&scene.fixture);
    let settling = resolvefolder::folder(&scene.fixture.root);
    write(&settling, "a.md", b"both\n");
    write(&settling, "b.md", b"something else\n");
    run(&settling, &["add", "--", "b.md"]);

    let refused = resolve_continue(&scene.fixture, &["a.md"]);

    assert!(refused_with(&refused, "`b.md`"), "{refused:?}");
    assert_eq!(
        gitstate::unmerged(&settling),
        vec!["a.md".to_string()],
        "nothing was staged"
    );
}

/// **A line of several commits stops once, on every conflict at once** (#5824 F7): the folder
/// holds one merge, never a replay stopped commit by commit.
#[test]
fn a_line_of_several_commits_stops_once_on_every_conflict() {
    let scene = Scene::new(&[("x.md", b"one\n"), ("y.md", b"one\n")]);
    scene.theirs("theirs", |dir| {
        write(dir, "x.md", b"theirs\n");
        write(dir, "y.md", b"theirs\n");
    });
    scene.mine("first", |dir| write(dir, "x.md", b"mine\n"));
    scene.mine("second", |dir| write(dir, "y.md", b"mine\n"));

    assert_eq!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(vec!["x.md".into(), "y.md".into()])
    );
    let settling = resolvefolder::folder(&scene.fixture.root);
    write(&settling, "x.md", b"both\n");
    // One file settled is not all of them.
    assert!(refused_with(
        &resolve_continue(&scene.fixture, &["x.md", "y.md"]),
        "`y.md`"
    ));
    write(&settling, "y.md", b"both\n");
    assert_eq!(
        resolve_continue(&scene.fixture, &["x.md", "y.md"]),
        resolve::Settled::Replayed
    );
    assert_eq!(
        run(&scene.fixture.root, &["log", "--format=%s", "-1"]).trim(),
        MERGED
    );
    assert_eq!(scene.at("y.md"), b"both\n");
}

#[cfg(unix)]
#[test]
fn a_conflicted_file_turned_into_a_link_is_not_staged() {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));
    resolve_start(&scene.fixture);
    let settling = resolvefolder::folder(&scene.fixture.root);
    std::fs::remove_file(settling.join("a.md")).unwrap();
    std::os::unix::fs::symlink("README.md", settling.join("a.md")).unwrap();

    let refused = resolve_continue(&scene.fixture, &["a.md"]);

    assert!(refused_with(&refused, "not a plain file"), "{refused:?}");
}

#[test]
fn file_names_that_start_with_a_dash_or_hold_a_newline_are_staged_as_names() {
    let odd = "line\nbreak.md";
    let scene = Scene::new(&[("-x.md", b"one\n"), (odd, b"one\n")]);
    scene.theirs("theirs", |dir| {
        write(dir, "-x.md", b"theirs\n");
        write(dir, odd, b"theirs\n");
    });
    scene.mine("mine", |dir| {
        write(dir, "-x.md", b"mine\n");
        write(dir, odd, b"mine\n");
    });

    let resolve::Settled::Stopped(mut files) = resolve_start(&scene.fixture) else {
        panic!("it stops on the conflict");
    };
    files.sort();
    assert_eq!(files, vec!["-x.md".to_string(), odd.to_string()]);
    let settling = resolvefolder::folder(&scene.fixture.root);
    write(&settling, "-x.md", b"both\n");
    write(&settling, odd, b"both\n");
    assert_eq!(
        resolve_continue(&scene.fixture, &["-x.md", odd]),
        resolve::Settled::Replayed
    );
    assert_eq!(scene.at(odd), b"both\n");
}

#[test]
fn a_common_ancestor_marker_left_in_a_file_stops_continue() {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));
    resolve_start(&scene.fixture);
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"mine\n||||||| base\none\n",
    );

    let refused = resolve_continue(&scene.fixture, &["a.md"]);

    assert!(refused_with(&refused, "conflict markers"), "{refused:?}");
}

#[test]
fn a_settling_that_brings_nothing_of_this_machines_is_skipped() {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));
    resolve_start(&scene.fixture);
    // Settled as the remote has it: this machine's side has nothing left.
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"theirs\n",
    );

    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Empty
    );
    assert_eq!(
        resolve::skip(&scene.fixture.root),
        resolve::Settled::Replayed
    );

    assert_eq!(scene.at("a.md"), b"theirs\n");
    assert_eq!(
        run(&scene.fixture.root, &["log", "--format=%s", "-1"]).trim(),
        "theirs"
    );
    assert!(gitstate::stopped(&scene.fixture.root).is_none());
}

#[test]
fn after_a_resolve_the_push_carries_what_is_committed_and_leaves_new_files_alone() {
    let (fixture, bare) = a_plane_that_conflicts_with_its_remote();
    resolve_start(&fixture);
    std::fs::write(folder(&fixture).join("theirs.md"), "both").unwrap();
    std::fs::write(fixture.root.join("scratch.md"), "a chat's notes").unwrap();
    assert_eq!(
        resolve_continue(&fixture, &["theirs.md"]),
        resolve::Settled::Replayed
    );

    let (pushed, left) = resolve::push_after(&fixture.root, &mut |_: Say| {});

    assert_eq!(pushed.map(|res| res.outcome), Some(Outcome::Pushed));
    assert_eq!(left, vec!["scratch.md".to_string()]);
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        MERGED
    );
    assert!(
        ask(&bare, &["ls-tree", "--name-only", "main"])
            .lines()
            .all(|name| name != "scratch.md"),
        "not committed"
    );
}

#[test]
fn a_file_a_chats_sandbox_may_not_write_is_held_from_chats() {
    let root = Path::new("/plane");
    let files = vec![
        crate::names::PLANE_MANIFEST.write.to_string(),
        "notes.md".to_string(),
    ];
    assert_eq!(
        resolve::held_from_chats(root, &files),
        vec![crate::names::PLANE_MANIFEST.write.to_string()]
    );
}

#[test]
fn skip_never_drops_a_side_that_still_changes_files() {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));
    resolve_start(&scene.fixture);

    // Unsettled, then settled with a change of its own: neither is skipped.
    assert!(refused_with(
        &resolve::skip(&scene.fixture.root),
        "conflict markers"
    ));
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"both\n",
    );
    assert!(refused_with(
        &resolve::skip(&scene.fixture.root),
        "nothing left to bring"
    ));
    assert!(
        resolvefolder::resolving(&scene.fixture.root).is_some(),
        "still open"
    );
}

#[test]
fn a_project_that_stores_crlf_line_endings_can_continue() {
    let scene = Scene::new(&[
        (".gitattributes", b"*.md text eol=crlf\n"),
        ("a.md", b"one\r\n"),
    ]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\r\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\r\n"));
    assert!(matches!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(_)
    ));
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"both\r\n",
    );

    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Replayed
    );
    assert_eq!(
        ask(&scene.fixture.root, &["show", "HEAD:a.md"]),
        "both\n",
        "stored as git stores it"
    );
}

#[test]
fn a_file_merged_without_markers_by_its_attributes_is_the_persons() {
    let scene = Scene::new(&[(".gitattributes", b"a.md -merge\n"), ("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));

    assert!(matches!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(_)
    ));

    assert_eq!(
        resolve::conflicts(&scene.fixture.root).by_hand,
        vec!["a.md".to_string()]
    );
    let refused = resolve_continue(&scene.fixture, &["a.md"]);
    assert!(refused_with(&refused, "`a.md`"), "{refused:?}");
    assert!(refused_with(&refused, "terminal"), "{refused:?}");
}

// --------------------------------------------------------------------------------------- //
// a save commits a file only as the one name it has on disk                                //
// --------------------------------------------------------------------------------------- //

/// What the file outside the plane holds: nothing the secret guard calls a secret, so only
/// the one-name rule stands between it and a commit.
const OUTSIDE: &str = "a line from outside the plane: canary-5d1e9b";

impl Fixture {
    /// This plane in commit mode, with a workspace `w` whose local skill `s` is a folder at
    /// `skill` holding `notes.md`, a second name of a file outside the plane holding `text`.
    fn with_a_second_name(&self, skill: &str, text: &[u8]) {
        std::fs::write(
            self.root.join("charter.toml"),
            "[plane]\nname = \"fixture\"\nmode = \"commit\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(self.root.join("workspaces/w")).unwrap();
        std::fs::write(self.root.join("workspaces/w/workspace.md"), "# w\n").unwrap();
        run(&self.root, &["add", "-A"]);
        run(&self.root, &["commit", "-q", "-m", "commit mode"]);
        let local = self.root.join(skill);
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(
            local.join("SKILL.md"),
            "---\nname: s\ndescription: Keeps notes.\n---\n\nbody\n",
        )
        .unwrap();
        let outside = self.root.parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("notes.md"), text).unwrap();
        std::fs::hard_link(outside.join("notes.md"), local.join("notes.md")).unwrap();
    }

    fn head(&self) -> String {
        run(&self.root, &["rev-parse", "HEAD"]).trim().to_owned()
    }

    /// Whether any commit, on any ref, carries [`OUTSIDE`].
    fn carries_outside(&self) -> bool {
        ask(&self.root, &["log", "-p", "--all", "--text"]).contains("canary-5d1e9b")
    }

    fn staged(&self) -> String {
        ask(&self.root, &["diff", "--cached", "--name-only"])
    }

    /// Whether the plane's object store holds the bytes of the file outside it, in any form.
    fn stores_outside(&self) -> bool {
        let outside = self.root.parent().unwrap().join("outside/notes.md");
        let sha = run(&self.root, &["hash-object", outside.to_str().unwrap()]);
        crate::testgit::run(&self.root, &["cat-file", "-e", sha.trim()]).ok()
    }
}

fn skill_change(root: &Path, change: impl FnOnce(&mut crate::skills::verbs::Ctx<'_>)) -> String {
    let mut said = String::new();
    let mut say = |line: Say| {
        said.push_str(&line.to_string());
        said.push('\n');
    };
    change(&mut crate::skills::verbs::Ctx {
        plane: root,
        built_in: None,
        by: crate::skills::verbs::By::Command,
        say: &mut say,
        audit: None,
    });
    said
}

fn saved_paths(root: &Path, paths: &[&str]) -> (u8, String) {
    let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    let mut said = String::new();
    let code = save_paths(
        &Request {
            root,
            message: Some("named"),
            sign: false,
            no_push: true,
            cwd: root,
            provenance: None,
            for_a_chat: false,
        },
        Trigger::Skill(crate::skills::verbs::By::Command),
        &paths,
        &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        },
    );
    (code, said)
}

fn saved_as(root: &Path, trigger: Trigger) -> (u8, String) {
    let mut said = String::new();
    let code = save_as(
        &Request {
            root,
            message: None,
            sign: false,
            no_push: true,
            cwd: root,
            provenance: None,
            for_a_chat: false,
        },
        trigger,
        &mut |line: Say| {
            said.push_str(&line.to_string());
            said.push('\n');
        },
    );
    (code, said)
}

#[test]
fn a_save_refuses_a_file_with_a_second_name_as_the_readers_already_do() {
    for text in [OUTSIDE.as_bytes().to_vec(), {
        let mut binary = b"\0\x01\x02".to_vec();
        binary.extend_from_slice(OUTSIDE.as_bytes());
        binary
    }] {
        let fixture = Fixture::plane();
        fixture.with_a_second_name("workspaces/w/skills.local/s", &text);
        let before = fixture.head();
        let named = "workspaces/w/skills/s/notes.md has a second name (a hard link)";

        // The skill change that moves it into what the save commits.
        let said = skill_change(&fixture.root, |cx| {
            crate::skills::verbs::share(cx, &crate::skills::Whose::Workspace("w".into()), "s")
                .unwrap();
        });
        assert!(said.contains(named), "{said}");
        // Refused before anything is staged: the skill's other file is not staged either.
        assert!(said.contains("Nothing was staged or committed."), "{said}");
        assert_eq!(fixture.head(), before, "{said}");
        assert_eq!(fixture.staged(), "", "{said}");

        // A save of exactly its paths, and the whole plane's, by every trigger.
        let (code, said) = saved_paths(&fixture.root, &["workspaces/w/skills/s"]);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains(named), "{said}");
        for trigger in [Trigger::Cli, Trigger::Manual, Trigger::Quiet] {
            let (code, said) = saved_as(&fixture.root, trigger);
            assert_eq!(code, 1, "{said}");
            assert!(said.contains(named), "{said}");
            let line = journal(&fixture.root).pop().expect("a journal line");
            assert_eq!(line["outcome"], "blocked", "{line}");
        }

        assert_eq!(fixture.head(), before);
        assert!(!fixture.staged().contains("notes.md"));
        assert!(!fixture.carries_outside(), "a commit carries the file");
        assert!(!fixture.stores_outside(), "the object store holds the file");
    }
}

#[test]
fn a_file_staged_and_then_swapped_out_from_under_the_save_is_not_committed() {
    let fixture = Fixture::plane();
    fixture.with_a_second_name("workspaces/w/skills/s", OUTSIDE.as_bytes());
    let before = fixture.head();
    let local = "workspaces/w/skills/s/notes.md";
    // Staged while it had its second name, git told to look no further at it, and then a
    // file of one name in its place: the save's own `add` does not stage it again.
    run(&fixture.root, &["add", local]);
    run(
        &fixture.root,
        &["update-index", "--assume-unchanged", local],
    );
    std::fs::remove_file(fixture.root.join(local)).unwrap();
    std::fs::write(fixture.root.join(local), "one name\n").unwrap();
    assert!(fixture.stores_outside(), "the fixture's own add stored it");
    // A loose object nothing reaches that the save has nothing to do with.
    let unrelated = fixture.root.parent().unwrap().join("unrelated");
    std::fs::write(&unrelated, "not the save's\n").unwrap();
    let unrelated = run(
        &fixture.root,
        &["hash-object", "-w", unrelated.to_str().unwrap()],
    );

    let (code, said) = saved_as(&fixture.root, Trigger::Cli);

    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!(
            "{local} is marked for git not to look at it on disk"
        )),
        "{said}"
    );
    assert_eq!(fixture.head(), before);
    assert!(!fixture.staged().contains("notes.md"), "{said}");
    assert!(!fixture.carries_outside(), "a commit carries the file");
    assert!(!fixture.stores_outside(), "the object store still holds it");
    assert!(
        crate::testgit::run(&fixture.root, &["cat-file", "-e", unrelated.trim()]).ok(),
        "an unrelated loose object was removed"
    );
}

// --------------------------------------------------------------------------------------- //
// what a test does at a point inside a save or a Continue                                  //
// --------------------------------------------------------------------------------------- //

/// What a test does to a repository at one point inside a save or a Continue.
pub(super) type Then = Box<dyn Fn(&Path)>;

thread_local! {
    /// What a test does when the plane's save reaches its secret guard.
    static AT_THE_SECRET_GUARD: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does once the plane's save has staged, before it asks what it staged.
    pub(super) static AFTER_THE_ADD: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does once the plane's save, Continue or a checked add has looked at what it
    /// stages, before it stages it.
    pub(super) static BEFORE_THE_ADD: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does once a look knows what it changes in `held-files.json`, before it takes
    /// the lock to change it.
    static BEFORE_THE_HELD_LOCK: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does once Continue has the tree it commits, before it reads a file of it.
    pub(super) static BEFORE_THE_TREE_IS_READ: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
    /// What a test does once a followed resolve knows the newer merge, before it acts on it.
    pub(super) static ONCE_THE_FOLLOWED_MERGE_IS_KNOWN: std::cell::RefCell<Option<Then>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether a status of a repository fails, asked each time one is about to run.
type Fails = Box<dyn Fn(&Path) -> bool>;

thread_local! {
    static STATUS_FAILS: std::cell::RefCell<Option<Fails>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) fn status_fails(root: &Path) -> bool {
    STATUS_FAILS.with(|fails| fails.borrow().as_ref().is_some_and(|fails| fails(root)))
}

/// `run`, with each status failing where `fails` says so.
pub(super) fn with_status<T>(
    fails: impl Fn(&Path) -> bool + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            STATUS_FAILS.with(|fails| fails.borrow_mut().take());
        }
    }
    STATUS_FAILS.with(|held| *held.borrow_mut() = Some(Box::new(fails)));
    let _clear = Clear;
    run()
}

pub(super) type Point = std::thread::LocalKey<std::cell::RefCell<Option<Then>>>;

/// Runs what the test set at `point`, if it set anything.
fn reached(point: &'static Point, root: &Path) {
    point.with(|then| {
        if let Some(then) = then.borrow().as_ref() {
            then(root);
        }
    });
}

pub(super) fn at_the_secret_guard(root: &Path) {
    reached(&AT_THE_SECRET_GUARD, root);
}

pub(super) fn after_the_add(root: &Path) {
    reached(&AFTER_THE_ADD, root);
}

pub(super) fn before_the_add(root: &Path) {
    reached(&BEFORE_THE_ADD, root);
}

pub(super) fn before_the_held_lock(root: &Path) {
    reached(&BEFORE_THE_HELD_LOCK, root);
}

pub(super) fn before_the_tree_is_read(folder: &Path) {
    reached(&BEFORE_THE_TREE_IS_READ, folder);
}

pub(super) fn once_the_followed_merge_is_known(root: &Path) {
    reached(&ONCE_THE_FOLLOWED_MERGE_IS_KNOWN, root);
}

/// `run`, with `then` done at `point`.
pub(super) fn doing_at<T>(
    point: &'static Point,
    then: impl Fn(&Path) + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Clear(&'static Point);
    impl Drop for Clear {
        fn drop(&mut self) {
            self.0.with(|then| then.borrow_mut().take());
        }
    }
    point.with(|held| *held.borrow_mut() = Some(Box::new(then)));
    let _clear = Clear(point);
    run()
}

#[test]
fn a_held_back_row_is_out_of_the_object_store_before_the_secret_guard_reads_a_blob() {
    let fixture = Fixture::plane();
    fixture.with_a_second_name("workspaces/w/skills/s", OUTSIDE.as_bytes());
    let before = fixture.head();
    let local = "workspaces/w/skills/s/notes.md";
    // Staged before the save and unchanged since, so nothing the save's own add would stage
    // names it: the save finds its second name once staged, and holds the row back.
    run(&fixture.root, &["add", local]);
    assert!(fixture.stores_outside(), "the fixture's own add stored it");
    let outside = fixture.root.parent().unwrap().join("outside/notes.md");
    let sha = run(&fixture.root, &["hash-object", outside.to_str().unwrap()])
        .trim()
        .to_owned();

    let seen = std::rc::Rc::new(std::cell::Cell::new(false));
    let (code, said) = doing_at(
        &AT_THE_SECRET_GUARD,
        {
            let seen = seen.clone();
            move |root: &Path| {
                seen.set(true);
                assert!(
                    !crate::testgit::run(root, &["cat-file", "-e", &sha]).ok(),
                    "the held-back blob is still in the object store at the secret guard"
                );
            }
        },
        || saved_as(&fixture.root, Trigger::Cli),
    );

    assert!(
        seen.get(),
        "the save never reached its secret guard: {said}"
    );
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!("{local} has a second name (a hard link)")),
        "{said}"
    );
    assert_eq!(fixture.head(), before);
    assert!(!fixture.staged().contains("notes.md"), "{said}");
}

/// A file given a second name after the save looked and before it staged, as a whole-tree save
/// stages it: its descriptor shows the second name, so its bytes are never hashed.
#[cfg(unix)]
#[test]
fn a_second_name_made_as_a_whole_tree_save_stages_never_reaches_the_object_store() {
    let fixture = Fixture::plane();
    fixture.with_settings("[plane]\nname = \"fixture\"\nmode = \"commit\"\n");
    let before = fixture.head();
    let second = fixture.root.parent().unwrap().join("second-name");
    write(
        &fixture.root,
        "work.md",
        b"two names by now: canary-8c2f40\n",
    );

    let stored_once_staged = std::rc::Rc::new(std::cell::Cell::new(None));
    let (code, said) = doing_at(
        &BEFORE_THE_ADD,
        {
            let second = second.clone();
            move |root: &Path| std::fs::hard_link(root.join("work.md"), &second).unwrap()
        },
        || {
            doing_at(
                &AFTER_THE_ADD,
                {
                    let stored = stored_once_staged.clone();
                    let second = second.clone();
                    move |root: &Path| {
                        stored.set(Some(crate::testgit::stores_file(root, &second)));
                    }
                },
                || fixture.just_save(),
            )
        },
    );

    assert_eq!(
        stored_once_staged.get(),
        Some(false),
        "the file's bytes were hashed into the object store: {said}"
    );
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("work.md has a second name (a hard link)"),
        "{said}"
    );
    assert!(!crate::testgit::stores_file(&fixture.root, &second));
    assert_eq!(fixture.head(), before);
    assert!(!fixture.staged().contains("work.md"), "{said}");
}

#[test]
fn a_row_gone_after_the_add_is_out_of_the_object_store_before_the_secret_guard_reads_a_blob() {
    let fixture = Fixture::plane();
    let gone = "personas/steward/memory/gone.md";
    write(
        &fixture.root,
        gone,
        b"staged, then removed: canary-3e7a51\n",
    );
    let before = fixture.head();
    let sha = run(&fixture.root, &["hash-object", gone]).trim().to_owned();

    let seen = std::rc::Rc::new(std::cell::Cell::new(false));
    let (code, said) = doing_at(
        &AFTER_THE_ADD,
        move |root: &Path| std::fs::remove_file(root.join(gone)).unwrap(),
        || {
            doing_at(
                &AT_THE_SECRET_GUARD,
                {
                    let seen = seen.clone();
                    move |root: &Path| {
                        seen.set(true);
                        assert!(
                            !crate::testgit::run(root, &["cat-file", "-e", &sha]).ok(),
                            "the gone row's blob is still in the object store at the secret guard"
                        );
                    }
                },
                || saved_as(&fixture.root, Trigger::Cli),
            )
        },
    );

    assert!(
        seen.get(),
        "the save never reached its secret guard: {said}"
    );
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!("{gone} is no longer on disk as it was staged")),
        "{said}"
    );
    assert_eq!(fixture.head(), before);
    assert!(!fixture.staged().contains("gone.md"), "{said}");
}

/// A plane stopped on a conflict in `a.md`, settled on disk with no markers left.
fn a_settled_conflict() -> Scene {
    let scene = Scene::new(&[("a.md", b"one\n")]);
    scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
    scene.mine("mine", |dir| write(dir, "a.md", b"mine\n"));
    assert_eq!(
        resolve_start(&scene.fixture),
        resolve::Settled::Stopped(vec!["a.md".into()])
    );
    write(
        &resolvefolder::folder(&scene.fixture.root),
        "a.md",
        b"settled under two names\n",
    );
    scene
}

impl Scene {
    /// The resolve folder a Resolve cut (#5824 F7).
    fn settling(&self) -> PathBuf {
        resolvefolder::folder(&self.fixture.root)
    }

    /// Whether the project's object store holds the blob of what the folder's `a.md` holds now.
    fn stores_a(&self) -> bool {
        let file = self.settling().join("a.md");
        let sha = run(&self.fixture.root, &["hash-object", file.to_str().unwrap()]);
        crate::testgit::run(&self.fixture.root, &["cat-file", "-e", sha.trim()]).ok()
    }

    fn remote_main(&self) -> String {
        run(&self.theirs, &["ls-remote", "origin", "refs/heads/main"])
    }

    /// The resolve is as it was cut: `a.md` in conflict in its folder, nothing committed,
    /// nothing pushed, and the root never stopped.
    fn still_stopped(&self, head: &str, remote: &str) {
        let root = &self.fixture.root;
        assert!(
            resolvefolder::resolving(root).is_some(),
            "the resolve went on"
        );
        assert!(gitstate::stopped(root).is_none(), "the root stopped");
        assert_eq!(
            gitstate::unmerged(&self.settling()),
            vec!["a.md".to_string()]
        );
        assert_eq!(run(root, &["rev-parse", "HEAD"]), head, "a commit was made");
        assert_eq!(self.remote_main(), remote, "something was pushed");
    }
}

#[cfg(unix)]
#[test]
fn continue_refuses_a_settled_file_with_a_second_name_and_goes_on_once_it_has_one() {
    let scene = a_settled_conflict();
    let root = scene.fixture.root.clone();
    let second = root.parent().unwrap().join("second-name");
    std::fs::hard_link(scene.settling().join("a.md"), &second).unwrap();
    let head = run(&root, &["rev-parse", "HEAD"]);
    let remote = scene.remote_main();

    let refused = resolve_continue(&scene.fixture, &["a.md"]);

    assert!(refused_with(&refused, "has a second name"), "{refused:?}");
    assert!(refused_with(&refused, "Nothing was staged"), "{refused:?}");
    scene.still_stopped(&head, &remote);
    assert!(
        !scene.stores_a(),
        "the file's bytes reached the object store"
    );

    // With one name again, Continue carries on, and the push follows.
    std::fs::remove_file(&second).unwrap();
    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Replayed
    );
    let (pushed, _) = resolve::push_after(&root, &mut |_: Say| {});
    assert_eq!(pushed.map(|res| res.outcome), Some(Outcome::Pushed));
    assert_ne!(scene.remote_main(), remote, "nothing was pushed");
    assert_eq!(scene.at("a.md"), b"settled under two names\n");
}

#[cfg(unix)]
#[test]
fn a_second_name_made_as_continue_stages_puts_the_conflict_back_and_its_blob_out() {
    let scene = a_settled_conflict();
    let root = scene.fixture.root.clone();
    let second = root.parent().unwrap().join("second-name");
    let head = run(&root, &["rev-parse", "HEAD"]);
    let remote = scene.remote_main();

    let refused = doing_at(
        &BEFORE_THE_ADD,
        {
            let second = second.clone();
            move |root: &Path| std::fs::hard_link(root.join("a.md"), &second).unwrap()
        },
        || resolve_continue(&scene.fixture, &["a.md"]),
    );

    assert!(refused_with(&refused, "has a second name"), "{refused:?}");
    assert!(
        refused_with(&refused, "marked as conflicted again"),
        "{refused:?}"
    );
    scene.still_stopped(&head, &remote);
    assert!(
        !scene.stores_a(),
        "the file's bytes are in the object store"
    );

    std::fs::remove_file(&second).unwrap();
    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Replayed
    );
}

#[test]
fn a_file_changed_as_continue_stages_it_puts_the_conflict_back_and_its_blob_out() {
    let scene = a_settled_conflict();
    let root = scene.fixture.root.clone();
    let head = run(&root, &["rev-parse", "HEAD"]);
    let remote = scene.remote_main();

    let refused = doing_at(
        &BEFORE_THE_ADD,
        |root: &Path| write(root, "a.md", b"written after the check\n"),
        || resolve_continue(&scene.fixture, &["a.md"]),
    );

    assert!(
        refused_with(&refused, "changed while purlis was checking"),
        "{refused:?}"
    );
    scene.still_stopped(&head, &remote);
    assert!(
        !scene.stores_a(),
        "the unchecked bytes are in the object store"
    );

    assert_eq!(
        resolve_continue(&scene.fixture, &["a.md"]),
        resolve::Settled::Replayed
    );
    assert_eq!(scene.at("a.md"), b"written after the check\n");
}

#[test]
fn a_save_for_a_chat_leaves_a_remote_that_moved_on_the_remote() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("a chat's save"),
        sign: false,
        no_push: false,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: true,
    });

    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("remote moved"), "it rebased: {said}");
    assert!(said.contains(MOVED_FOR_A_CHAT), "{said}");
    assert_eq!(fixture.head_subject(), "a chat's save");
    assert_eq!(
        ask(&fixture.root, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
        "one"
    );
    assert!(
        !fixture.root.join("theirs.md").exists(),
        "the remote's commit came in"
    );
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "theirs"
    );
    assert_eq!(push_record(&fixture.root).unwrap()["outcome"], "failed");
}

#[test]
fn a_save_for_a_chat_pushes_unsigned_where_the_project_signs_every_push() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote();
    // A remote that takes signed pushes, so git asks the signer whenever a push is signed.
    run(&bare, &["config", "receive.certNonceSeed", "fixture"]);
    let ran = fixture.root.parent().unwrap().join("push-signer-ran");
    let signer = stand_in::program(
        fixture.root.parent().unwrap(),
        "gpg",
        &format!("#!/bin/sh\ntouch '{}'\nexit 1\n", ran.display()),
    );
    run(&fixture.root, &["config", "push.gpgSign", "true"]);
    run(
        &fixture.root,
        &["config", "gpg.program", &signer.display().to_string()],
    );
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("a chat's save"),
        sign: false,
        no_push: false,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: true,
    });

    assert_eq!(code, 0, "{said}");
    assert!(!ran.exists(), "the signer was run: {said}");
    assert_eq!(
        ask(&bare, &["log", "-1", "--format=%s", "main"]).trim(),
        "a chat's save",
        "{said}"
    );
}

#[test]
fn a_save_for_a_chat_in_a_project_that_saves_through_a_request_commits_and_pushes_nothing() {
    let fixture = Fixture::plane();
    let bare = fixture.with_a_remote_that_moved();
    fixture.with_settings("[plane]\nmode = \"pr\"\n");
    std::fs::write(fixture.root.join("mine.md"), "mine").unwrap();

    let (code, said) = fixture.save(Request {
        root: &fixture.root,
        message: Some("a chat's save"),
        sign: false,
        no_push: false,
        cwd: &fixture.root,
        provenance: None,
        for_a_chat: true,
    });

    assert_eq!(code, 0, "{said}");
    assert!(said.contains(REQUEST_FOR_A_CHAT), "{said}");
    assert_eq!(fixture.head_subject(), "a chat's save");
    assert!(
        !fixture.root.join("theirs.md").exists(),
        "the remote's commit came in"
    );
    let branches = ask(&bare, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(branches.trim(), "refs/heads/main", "{branches}");
}

#[cfg(unix)]
#[test]
fn a_save_refuses_a_project_whose_commit_message_file_is_a_link() {
    let fixture = Fixture::plane();
    let outside = fixture.root.parent().unwrap().join("outside");
    std::fs::write(&outside, "untouched\n").unwrap();
    let message = fixture.root.join(".git/COMMIT_EDITMSG");
    let _ = std::fs::remove_file(&message);
    std::os::unix::fs::symlink(&outside, &message).unwrap();
    std::fs::write(fixture.root.join("work.md"), "work").unwrap();

    let (code, said) = fixture.just_save();

    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&message.display().to_string()), "{said}");
    assert_eq!(fixture.head_subject(), "one");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched\n");
}

#[cfg(unix)]
#[test]
fn an_update_refuses_a_project_whose_orig_head_has_a_second_name() {
    let fixture = Fixture::plane();
    fixture.with_a_remote_that_moved();
    let outside = fixture.root.parent().unwrap().join("outside");
    std::fs::write(&outside, "untouched\n").unwrap();
    std::fs::hard_link(&outside, fixture.root.join(".git/ORIG_HEAD")).unwrap();

    let got = update(&fixture.root, &mut |_| {});

    let Updated::Left(Left::Linked(why)) = &got else {
        panic!("{got:?}");
    };
    assert!(why.contains("ORIG_HEAD"), "{why}");
    assert_eq!(fixture.head_subject(), "one");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched\n");
}

/// Whether the index of the repository at `root` carries git's untracked cache (its `UNTR`
/// extension).
fn holds_an_untracked_cache(root: &Path) -> bool {
    let index = std::fs::read(root.join(".git/index")).unwrap();
    index.windows(4).any(|four| four == b"UNTR")
}

#[test]
fn priming_a_plane_nothing_has_saved_leaves_gits_untracked_cache_in_its_index() {
    // #5486: a project committed by hand and never saved by purlis read its whole tree on
    // every look at its standing.
    let fixture = Fixture::plane();
    if !git::Tuning::here().untracked_cache {
        return;
    }
    assert!(
        !holds_an_untracked_cache(&fixture.root),
        "the fixture starts without one"
    );
    prime(&fixture.root);
    assert!(holds_an_untracked_cache(&fixture.root));
}

#[test]
fn priming_a_plane_something_is_saving_leaves_its_index_to_that_save() {
    let fixture = Fixture::plane();
    let _saving = Claim::of(&fixture.root).expect("the plane is free");
    prime(&fixture.root);
    assert!(!holds_an_untracked_cache(&fixture.root));
}

#[test]
fn an_artifact_file_is_scanned_whatever_its_size_or_bytes_and_through_its_encodings() {
    // #5954: an artifact's page is shown to the team, so a save reads every file of its folder:
    // one git calls binary, one over the scan limit, and a token behind an HTML reference.
    let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
    let tail = &token[1..];
    let mut binary = b"\x89PNG\0\0".to_vec();
    binary.extend_from_slice(token.as_bytes());
    let mut big = "x\n".repeat(SCAN_LIMIT / 2 + 1).into_bytes();
    big.extend_from_slice(token.as_bytes());
    for (path, bytes) in [
        ("workspaces/alpha/artifacts/board/logo.png", binary),
        ("workspaces/alpha/artifacts/board/export.txt", big),
        (
            "workspaces/alpha/artifacts/board/index.html",
            format!("<p>&#x67;{tail}</p>").into_bytes(),
        ),
    ] {
        let fixture = Fixture::plane();
        let (code, said) = fixture.save_with(path, &bytes);
        assert_eq!(code, 1, "{path}: {said}");
        assert!(said.contains(path), "{path}: {said}");
        assert!(!said.contains("Not scanned for secrets"), "{path}: {said}");
    }
}

#[test]
fn only_a_file_inside_a_workspaces_artifacts_folder_is_an_artifact_s() {
    for path in [
        "workspaces/alpha/artifacts/board/index.html",
        "workspaces/alpha/artifacts/pins.toml",
    ] {
        assert!(super::in_an_artifact(path), "{path}");
    }
    for path in [
        "workspaces/alpha/artifacts",
        "workspaces//artifacts/x",
        "workspaces/alpha/notes/artifacts/x",
        "docs/artifacts/x",
        "personas/steward/artifacts/x",
    ] {
        assert!(!super::in_an_artifact(path), "{path}");
    }
}

/// What the secret guard's readers start on their own threads counts in the scope that asked
/// (#7892): a gate built on the count cannot pass while the reads it holds to a ceiling escape.
#[test]
fn the_staged_blob_readers_count_what_they_start_where_the_save_does() {
    let f = Fixture::plane();
    let paths: Vec<String> = (0..4).map(|n| format!("f{n}.txt")).collect();
    for path in &paths {
        std::fs::write(f.root.join(path), "text\n").unwrap();
    }
    let added = crate::forklock::status(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&f.root)
            .arg("add")
            .args(&paths),
    )
    .unwrap();
    assert!(added.success());
    let asked: Vec<&String> = paths.iter().collect();

    let (blobs, tally) = crate::forklock::counting::counted(|| staged_blobs(&f.root, &asked));

    assert_eq!(blobs, vec![Some(b"text\n".to_vec()); paths.len()]);
    assert_eq!(tally.started, paths.len());
}

/// A new file too large to read, and what the person may do about it (ADR 0141, #10577).
mod large {
    use super::marking::{committing, told};
    use super::*;
    use crate::planegit::heldacts::{IgnoreAnswer, ignore, include, include_refused};

    const ELEVEN_MIB: u64 = 11 << 20;

    /// A file of `size` bytes, all zero, at `path`: its blocks are never written.
    fn large(fixture: &Fixture, path: &str, size: u64) {
        let file = fixture.root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::File::create(file).unwrap().set_len(size).unwrap();
    }

    fn acting(act: impl FnOnce(Sink) -> u8) -> (u8, String) {
        let mut said = String::new();
        let code = act(&mut |line: Say| said.push_str(&format!("{line}\n")));
        (code, said)
    }

    fn held(fixture: &Fixture) -> Vec<(String, HeldFor)> {
        standing(&fixture.root)
            .held
            .into_iter()
            .map(|one| (one.path, one.reason))
            .collect()
    }

    fn in_the_last_commit(fixture: &Fixture) -> String {
        ask(&fixture.root, &["show", "--name-only", "--format=", "HEAD"])
            .trim()
            .to_owned()
    }

    #[test]
    fn a_new_large_file_is_held_with_its_size_and_everything_else_is_saved() {
        let fixture = Fixture::plane();
        large(&fixture, "dump.bin", ELEVEN_MIB);
        let expected = vec![("dump.bin".to_owned(), HeldFor::Large(ELEVEN_MIB))];
        assert_eq!(held(&fixture), expected);

        let (code, said) = fixture.save_with("other.md", b"more\n");

        assert_eq!(code, 0, "{said}");
        assert!(said.contains("dump.bin  (it is new and 11.0 MB"), "{said}");
        assert_eq!(ask(&fixture.root, &["ls-files", "dump.bin"]), "");
        assert_eq!(ask(&fixture.root, &["show", "HEAD:other.md"]), "more\n");
        let last = journal(&fixture.root).pop().expect("journalled");
        assert_eq!(last["held"][0]["reason"], "large", "{last}");
        assert_eq!(last["held"][0]["size"], ELEVEN_MIB, "{last}");
        // Nothing else is left to save, so the next save makes no commit.
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
        fixture.just_save();
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(held(&fixture), expected);
    }

    #[test]
    fn one_staged_by_hand_is_taken_out_of_the_index() {
        let fixture = Fixture::plane();
        large(&fixture, "dump.bin", ELEVEN_MIB);
        run(&fixture.root, &["add", "dump.bin"]);

        let (_, said) = fixture.save_with("other.md", b"more\n");

        assert_eq!(ask(&fixture.root, &["ls-files", "dump.bin"]), "", "{said}");
        assert_eq!(in_the_last_commit(&fixture), "other.md", "{said}");
    }

    #[test]
    fn a_file_the_project_has_still_saves_when_it_grows_and_is_named() {
        let fixture = Fixture::plane();
        assert_eq!(fixture.save_with("log.txt", b"small\n").0, 0);
        large(&fixture, "log.txt", ELEVEN_MIB);
        assert_eq!(held(&fixture), Vec::new());

        let (code, said) = fixture.just_save();

        assert_eq!(code, 0, "{said}");
        assert!(said.contains("log.txt (over 10 MB)"), "{said}");
        assert_eq!(
            ask(&fixture.root, &["cat-file", "-s", "HEAD:log.txt"]).trim(),
            ELEVEN_MIB.to_string()
        );
    }

    #[test]
    fn include_saves_that_file_alone_and_it_is_a_file_the_project_has_from_then_on() {
        let fixture = committing();
        for name in ["in.bin", "other.bin"] {
            large(&fixture, name, ELEVEN_MIB);
        }
        std::fs::write(fixture.root.join("draft.md"), "a draft\n").unwrap();

        let (code, said) = acting(|say| include(&fixture.root, "in.bin", say));

        assert_eq!(code, 0, "{said}");
        assert_eq!(in_the_last_commit(&fixture), "in.bin");
        let other = vec![("other.bin".to_owned(), HeldFor::Large(ELEVEN_MIB))];
        assert_eq!(held(&fixture), other);
        large(&fixture, "in.bin", ELEVEN_MIB + 1);
        assert_eq!(held(&fixture), other, "it was included once");
    }

    /// Including one file looks at no other, so a held one made in the second git's untracked
    /// cache was written is still named after it.
    #[test]
    fn including_a_file_leaves_another_held_file_named() {
        let fixture = committing();
        twoclones::write(&fixture.root, "notes/kept.md", "kept\n");
        assert_eq!(fixture.just_save().0, 0);
        twoclones::made_in_the_indexs_second(
            &fixture.root,
            "notes/held.md",
            "password: hunter2is\n",
        );
        large(&fixture, "in.bin", ELEVEN_MIB);

        let (code, said) = acting(|say| include(&fixture.root, "in.bin", say));

        assert_eq!(code, 0, "{said}");
        let seen = standing(&fixture.root);
        assert_eq!(seen.held.len(), 1, "{seen:?}");
        assert_eq!(seen.held[0].path, "notes/held.md");
    }

    #[test]
    fn a_file_github_would_refuse_is_not_included_and_the_reason_is_said() {
        let fixture = committing();
        large(&fixture, "huge.bin", (100 << 20) + 1);
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
        run(
            &fixture.root,
            &["remote", "add", "origin", "git@github.com:acme/plane.git"],
        );

        let (code, said) = acting(|say| include(&fixture.root, "huge.bin", say));

        assert_eq!(code, 1, "{said}");
        // The window is told the same before it offers the act.
        let why = include_refused(&fixture.root, (100 << 20) + 1).expect("too large for GitHub");
        assert!(why.contains("GitHub takes no file over 100 MB"), "{why}");
        assert!(said.contains(&why) && said.contains("huge.bin"), "{said}");
        assert_eq!(include_refused(&fixture.root, 100 << 20), None);
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(ask(&fixture.root, &["ls-files", "huge.bin"]), "");

        run(
            &fixture.root,
            &[
                "remote",
                "set-url",
                "origin",
                "git@gitlab.com:acme/plane.git",
            ],
        );
        assert_eq!(include_refused(&fixture.root, 1 << 30), None, "not GitHub");
    }

    fn ignoring(fixture: &Fixture, path: &str) -> (IgnoreAnswer, String) {
        let mut said = String::new();
        let answer = ignore(&fixture.root, path, &mut |line: Say| {
            said.push_str(&format!("{line}\n"));
        });
        (answer, said)
    }

    /// Still being written as the person pressed: what is staged is what the push would carry.
    #[test]
    fn a_file_that_passes_githubs_limit_as_it_is_included_is_not_committed() {
        let fixture = committing();
        large(&fixture, "in.bin", ELEVEN_MIB);
        run(
            &fixture.root,
            &["remote", "add", "origin", "git@github.com:acme/plane.git"],
        );
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
        let grown = (100 << 20) + 1;

        let (code, said) = doing_at(
            &BEFORE_THE_ADD,
            move |root| {
                let file = std::fs::File::options()
                    .write(true)
                    .open(root.join("in.bin"));
                file.unwrap().set_len(grown).unwrap();
            },
            || acting(|say| include(&fixture.root, "in.bin", say)),
        );

        assert_eq!(code, 1, "{said}");
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(ask(&fixture.root, &["ls-files", "in.bin"]), "", "{said}");
        assert_eq!(
            held(&fixture),
            [("in.bin".to_owned(), HeldFor::Large(grown))]
        );
    }

    /// Something staged by hand would go into the commit with it.
    #[test]
    fn a_file_that_could_not_be_committed_alone_is_not_included() {
        let staged = committing();
        std::fs::write(staged.root.join("draft.md"), "a draft\n").unwrap();
        run(&staged.root, &["add", "draft.md"]);
        // The file itself, moved from a name the project has: the old one would go with it.
        let moved = committing();
        large(&moved, "old.bin", ELEVEN_MIB);
        run(&moved.root, &["add", "old.bin"]);
        run(&moved.root, &["commit", "-q", "-m", "by the person"]);
        run(&moved.root, &["mv", "old.bin", "in.bin"]);
        let off = committing();
        told(&off, "off");
        for (fixture, why) in [
            (staged, "staged"),
            (moved, "staged"),
            (off, "saving is off"),
        ] {
            large(&fixture, "in.bin", ELEVEN_MIB);
            let head = ask(&fixture.root, &["rev-parse", "HEAD"]);

            let (code, said) = acting(|say| include(&fixture.root, "in.bin", say));

            assert_eq!(code, 1, "{said}");
            assert!(said.contains(why), "{said}");
            assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        }
    }

    #[test]
    fn ignore_saves_its_line_at_once_and_nothing_else() {
        let fixture = committing();
        large(&fixture, "dump.bin", ELEVEN_MIB);
        std::fs::write(fixture.root.join("draft.md"), "a draft\n").unwrap();

        let (answer, said) = ignoring(&fixture, "dump.bin");

        assert_eq!(answer, IgnoreAnswer::Saved, "{said}");
        assert!(said.contains(".gitignore, and saved that."), "{said}");
        assert_eq!(in_the_last_commit(&fixture), ".gitignore");
        assert!(ask(&fixture.root, &["show", "HEAD:.gitignore"]).ends_with("/dump.bin\n"));
        assert_eq!(standing(&fixture.root).changed, ["draft.md"]);
        assert_eq!(held(&fixture), Vec::new());
    }

    /// The line and the commit's message would both hold the name.
    #[test]
    fn a_file_named_after_a_secret_is_not_ignored_and_the_name_is_not_repeated() {
        let fixture = committing();
        let name = format!("{}.bin", token());
        large(&fixture, &name, ELEVEN_MIB);
        run(&fixture.root, &["add", "-A"]);
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
        let list = std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap();

        let (answer, said) = ignoring(&fixture, &name);

        assert_eq!(answer, IgnoreAnswer::Refused);
        assert!(said.contains("the file's name holds what looks like a secret"));
        assert!(!said.contains(&token()), "the name is repeated");
        let now = std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap();
        assert!(now == list, "the list was written");
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        // Asked before the file was taken out of what is staged.
        assert!(ask(&fixture.root, &["diff", "--cached", "--name-only"]).trim() == name);
    }

    /// The last commit has a folder of the name, so the file is new to it.
    #[test]
    fn a_large_file_in_place_of_a_saved_folder_is_held_back() {
        let fixture = committing();
        std::fs::create_dir(fixture.root.join("data")).unwrap();
        std::fs::write(fixture.root.join("data/a.md"), "one\n").unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "a folder"]);
        std::fs::remove_dir_all(fixture.root.join("data")).unwrap();
        large(&fixture, "data", ELEVEN_MIB);

        assert_eq!(
            held(&fixture),
            [("data".to_owned(), HeldFor::Large(ELEVEN_MIB))]
        );
    }

    /// Each leaves the line written for the next save, commits nothing, and answers so.
    #[test]
    fn ignore_leaves_its_line_for_the_next_save_where_it_could_not_be_saved_alone() {
        let edited = committing();
        let list = std::fs::read_to_string(edited.root.join(".gitignore")).unwrap();
        std::fs::write(edited.root.join(".gitignore"), format!("{list}*.tmp\n")).unwrap();
        let staged = committing();
        std::fs::write(staged.root.join("draft.md"), "a draft\n").unwrap();
        run(&staged.root, &["add", "draft.md"]);
        let off = committing();
        told(&off, "off");
        for (fixture, why) in [
            (edited, "other changes that are not saved"),
            (staged, "staged"),
            (off, "saving is off"),
        ] {
            large(&fixture, "dump.bin", ELEVEN_MIB);
            let head = ask(&fixture.root, &["rev-parse", "HEAD"]);

            let (answer, said) = ignoring(&fixture, "dump.bin");

            assert_eq!(answer, IgnoreAnswer::Unsaved, "{said}");
            assert!(said.contains(why), "{said}");
            assert!(!said.contains("and saved that"), "{said}");
            assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
            let now = std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap();
            assert!(now.ends_with("/dump.bin\n"), "{now}");
            assert_eq!(held(&fixture), Vec::new());
        }
    }

    /// Each is asked before anything is written, so the list and what is committed are as they were.
    #[test]
    fn a_refused_ignore_writes_nothing() {
        // Written by a newer purlis: this one reads it and writes nothing in it.
        let newer = committing();
        let settings = newer.root.join("charter.toml");
        let text = std::fs::read_to_string(&settings).unwrap();
        let requires = "requires = [{ feature = \"of-a-newer-purlis\" }]\n";
        std::fs::write(&settings, format!("{requires}{text}")).unwrap();
        run(&newer.root, &["commit", "-q", "-am", "by a newer purlis"]);
        assert!(crate::compat::read_only(&newer.root).is_some());
        // A folder's own list has the last word on what is in the folder.
        let kept = committing();
        std::fs::create_dir(kept.root.join("data")).unwrap();
        std::fs::write(kept.root.join("data/.gitignore"), "!*.bin\n").unwrap();
        run(&kept.root, &["add", "-A"]);
        run(&kept.root, &["commit", "-q", "-m", "a folder's list"]);
        for (fixture, why) in [(newer, "nothing was written"), (kept, "data/.gitignore")] {
            large(&fixture, "data/dump.bin", ELEVEN_MIB);
            let head = ask(&fixture.root, &["rev-parse", "HEAD"]);
            let list = std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap();

            let (answer, said) = ignoring(&fixture, "data/dump.bin");

            assert_eq!(answer, IgnoreAnswer::Refused, "{said}");
            assert!(said.contains(why), "{said}");
            assert_eq!(
                std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap(),
                list
            );
            assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        }
    }

    /// Somebody edits the list, and stages that, once the press has looked at it.
    #[test]
    fn an_edit_of_the_list_made_as_a_file_is_ignored_is_in_no_commit() {
        let fixture = committing();
        large(&fixture, "dump.bin", ELEVEN_MIB);
        let list = std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap();

        let (answer, said) = doing_at(
            &BEFORE_THE_ADD,
            |root| {
                let file = root.join(".gitignore");
                let text = std::fs::read_to_string(&file).unwrap();
                std::fs::write(&file, format!("{text}*.tmp\n")).unwrap();
                run(root, &["add", ".gitignore"]);
            },
            || ignoring(&fixture, "dump.bin"),
        );

        assert_eq!(answer, IgnoreAnswer::Saved, "{said}");
        assert_eq!(
            ask(&fixture.root, &["show", "HEAD:.gitignore"]),
            format!("{list}/dump.bin\n")
        );
        // Kept, and still theirs to save.
        assert_eq!(
            std::fs::read_to_string(fixture.root.join(".gitignore")).unwrap(),
            format!("{list}*.tmp\n/dump.bin\n")
        );
        assert_eq!(standing(&fixture.root).changed, [".gitignore"]);
    }

    /// The commit the press makes is pushed as a save's is, and takes nothing of the tree along.
    #[test]
    fn ignoring_a_file_pushes_the_line_and_nothing_else() {
        let (fixture, bare) = published();
        told(&fixture, "push");
        large(&fixture, "dump.bin", ELEVEN_MIB);
        std::fs::write(fixture.root.join("draft.md"), "a draft\n").unwrap();

        let (answer, said) = ignoring(&fixture, "dump.bin");

        assert_eq!(answer, IgnoreAnswer::Saved, "{said}");
        assert_eq!(in_the_last_commit(&fixture), ".gitignore");
        assert_eq!(
            ask(&bare, &["rev-parse", "main"]),
            ask(&fixture.root, &["rev-parse", "HEAD"]),
            "{said}"
        );
        assert_eq!(standing(&fixture.root).changed, ["draft.md"]);
    }

    #[test]
    fn ignore_names_that_one_file_in_the_projects_list_and_says_so() {
        let fixture = committing();
        // A list whose last line has no end: the new line goes on one of its own.
        let list = fixture.root.join(".gitignore");
        let before = std::fs::read_to_string(&list).unwrap() + "*.tmp";
        std::fs::write(&list, &before).unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "a list"]);
        // Read as a pattern, the first name is the second's too.
        for name in ["data/out [1]*.bin", "data/out 1x.bin", "ends in a blank "] {
            large(&fixture, name, ELEVEN_MIB);
        }

        for name in ["data/out [1]*.bin", "ends in a blank "] {
            let (answer, said) = ignoring(&fixture, name);
            assert_eq!(answer, IgnoreAnswer::Saved, "{said}");
            assert!(said.contains(".gitignore"), "{said}");
            assert!(fixture.root.join(name).exists());
        }

        assert_eq!(
            held(&fixture),
            [("data/out 1x.bin".to_owned(), HeldFor::Large(ELEVEN_MIB))]
        );
        let after = std::fs::read_to_string(&list).unwrap();
        assert!(after.starts_with(&format!("{before}\n/data/")), "{after}");
        assert_eq!(standing(&fixture.root).changed, Vec::<String>::new());
    }

    #[test]
    fn include_and_ignore_take_no_file_but_one_held_for_its_size() {
        let fixture = committing();
        let secret = ["pass", "word: hunter", "2is\n"].concat();
        std::fs::write(fixture.root.join("held.md"), secret).unwrap();
        std::fs::write(fixture.root.join("other.md"), "more\n").unwrap();
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);

        for path in ["held.md", "other.md", "gone.md", "../outside.bin"] {
            let (code, said) = acting(|say| include(&fixture.root, path, say));
            assert_eq!(code, 1, "{path}: {said}");
            let (answer, said) = ignoring(&fixture, path);
            assert_eq!(answer, IgnoreAnswer::Refused, "{path}: {said}");
        }

        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            ask(&fixture.root, &["status", "--porcelain", ".gitignore"]),
            ""
        );
    }

    /// Growing past what purlis reads is no way out for a file held back for a value.
    #[test]
    fn a_file_held_for_a_value_is_not_included_once_it_is_too_large_to_read() {
        let fixture = committing();
        let secret = ["pass", "word: hunter", "2is\n"].concat();
        std::fs::write(fixture.root.join("held.md"), secret).unwrap();
        fixture.just_save();
        std::fs::File::options()
            .write(true)
            .open(fixture.root.join("held.md"))
            .unwrap()
            .set_len(ELEVEN_MIB)
            .unwrap();

        assert_eq!(
            held(&fixture),
            [("held.md".to_owned(), HeldFor::Unreadable)]
        );
        let (code, said) = acting(|say| include(&fixture.root, "held.md", say));
        assert_eq!(code, 1, "{said}");
    }
}

/// The person's own acts on the allowlist (ADR 0141, #10575).
mod marking {
    use super::*;
    use crate::planegit::heldacts::{marked_here, not_a_secret, remove_entry, take_back};

    const NAME: &str = crate::scanallow::NEW_FILE;

    /// `fixture`, told to save as `mode` says: an act that commits asks that first.
    pub(super) fn told(fixture: &Fixture, mode: &str) {
        let settings = format!("[plane]\nname = \"fixture\"\nmode = \"{mode}\"\n");
        std::fs::write(fixture.root.join("charter.toml"), settings).unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "how it saves"]);
    }

    pub(super) fn committing() -> Fixture {
        let fixture = Fixture::plane();
        told(&fixture, "commit");
        fixture
    }

    /// The mark of the only value in the file at `path`, as a window is given it.
    fn mark(fixture: &Fixture, path: &str) -> String {
        let found = super::super::secrets_on_disk(&fixture.root, path);
        blockedby::mark_of(path, &found[0])
    }

    /// The press's code, 1 where it added no entry, and what it said.
    fn press(fixture: &Fixture, path: &str, mark: &str) -> (u8, String) {
        let mut said = String::new();
        let code = not_a_secret(&fixture.root, path, mark, &mut |line| {
            said.push_str(&format!("{line}\n"));
        });
        (code.unwrap_or(1), said)
    }

    /// The press answers for the entry itself, whatever the file holds afterwards.
    #[test]
    fn a_press_on_a_value_that_changed_answers_that_it_added_nothing() {
        let fixture = committing();
        std::fs::write(fixture.root.join("a.md"), "password: hunter2is\n").unwrap();
        let shown = mark(&fixture, "a.md");
        std::fs::write(fixture.root.join("a.md"), "password: correcthorse9\n").unwrap();

        assert_eq!(
            not_a_secret(&fixture.root, "a.md", &shown, &mut |_| {}),
            None
        );
        assert_eq!(marked_here(&fixture.root), []);
    }

    /// The entry is committed before the file is: until the file is too, nobody else can read
    /// the value from it.
    #[test]
    fn a_marked_value_is_saved_only_once_a_commit_holds_it_in_that_file() {
        let fixture = committing();
        let both = "password: hunter2is\npassword: correcthorse9\n";
        std::fs::write(fixture.root.join("a.md"), both).unwrap();
        let found = super::super::secrets_on_disk(&fixture.root, "a.md");
        let [first, second] = [&found[0], &found[1]].map(|one| blockedby::mark_of("a.md", one));
        let saved = || -> Vec<bool> {
            marked_here(&fixture.root)
                .iter()
                .map(|one| one.saved)
                .collect()
        };

        press(&fixture, "a.md", &first);
        assert_eq!(saved(), [false]);

        press(&fixture, "a.md", &second);
        assert_eq!(saved(), [true, true]);

        // Taken out of the file later, and still in its history.
        std::fs::write(fixture.root.join("a.md"), "nothing now\n").unwrap();
        fixture.just_save();
        assert_eq!(saved(), [true, true]);
    }

    /// Two values, one marked: the file is still held, so the value can leave it uncommitted.
    fn one_of_two_marked(fixture: &Fixture) {
        let both = "password: hunter2is\npassword: correcthorse9\n";
        std::fs::write(fixture.root.join("a.md"), both).unwrap();
        let found = super::super::secrets_on_disk(&fixture.root, "a.md");
        press(fixture, "a.md", &blockedby::mark_of("a.md", &found[0]));
    }

    #[test]
    fn a_marked_value_that_left_the_file_before_any_commit_is_said_to_be_gone() {
        let fixture = committing();
        one_of_two_marked(&fixture);
        let now = || {
            let one = &marked_here(&fixture.root)[0];
            (one.saved, one.gone)
        };
        assert_eq!(now(), (false, false));

        std::fs::write(fixture.root.join("a.md"), "nothing now\n").unwrap();

        assert_eq!(now(), (false, true));
    }

    /// A look writes only under the project's claim: while something holds it, nothing is kept.
    #[test]
    fn a_look_keeps_what_it_saw_only_while_nothing_else_holds_the_project() {
        let fixture = committing();
        one_of_two_marked(&fixture);
        run(&fixture.root, &["add", "a.md"]);
        run(&fixture.root, &["commit", "-q", "-m", "by hand"]);
        let file = crate::plane::state_dir(&fixture.root).join("not-a-secret.json");
        let kept = || std::fs::read_to_string(&file).unwrap();
        let claim = crate::planegit::Claim::of(&fixture.root).unwrap();

        assert!(marked_here(&fixture.root)[0].saved);
        assert!(kept().contains("\"saved\":false"), "{}", kept());

        drop(claim);
        assert!(marked_here(&fixture.root)[0].saved);
        assert!(kept().contains("\"saved\":true"), "{}", kept());
    }

    /// Saving off is "purlis commits nothing here": neither act commits the allowlist.
    #[test]
    fn with_saving_off_neither_not_a_secret_nor_remove_the_entry_commits() {
        let fixture = committing();
        std::fs::write(fixture.root.join("a.md"), "password: hunter2is\n").unwrap();
        press(&fixture, "a.md", &mark(&fixture, "a.md"));
        let id = marked_here(&fixture.root)[0].id.clone();
        told(&fixture, "off");
        std::fs::write(fixture.root.join("b.md"), "password: hunter2is\n").unwrap();
        let head = ask(&fixture.root, &["rev-parse", "HEAD"]);

        let (code, said) = press(&fixture, "b.md", &mark(&fixture, "b.md"));
        assert_eq!(code, 1);
        assert!(said.contains("saving is off"), "{said}");

        let mut said = String::new();
        let code = take_back(&fixture.root, &id, &mut |line| {
            said.push_str(&line.to_string());
        });
        assert_eq!(code, 1);
        assert!(said.contains("saving is off"), "{said}");

        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            ask(&fixture.root, &["status", "--porcelain", "--", NAME]),
            ""
        );
    }

    fn at_head(fixture: &Fixture, path: &str) -> String {
        ask(&fixture.root, &["show", &format!("HEAD:{path}")])
    }

    #[test]
    fn a_press_commits_one_entry_and_saves_the_file_with_nothing_else_of_the_tree() {
        let (fixture, bare) = published();
        told(&fixture, "push");
        let path = "notes [x].md";
        std::fs::write(fixture.root.join(path), "password: hunter2is\n").unwrap();
        std::fs::write(fixture.root.join("other.md"), "a draft\n").unwrap();

        let (code, said) = press(&fixture, path, &mark(&fixture, path));

        assert_eq!(code, 0, "{said}");
        let text = at_head(&fixture, NAME);
        assert_eq!(text.matches("[[allow]]").count(), 1, "{text}");
        assert!(text.contains("sha256:"), "{text}");
        assert!(at_head(&fixture, path).contains("hunter2is"));
        assert_eq!(
            ask(&bare, &["rev-parse", "main"]),
            ask(&fixture.root, &["rev-parse", "HEAD"]),
            "{said}"
        );
        assert_eq!(standing(&fixture.root).changed, ["other.md"]);
        assert!(!said.contains("hunter2is"), "{said}");
    }

    /// An entry somebody wrote into the working copy is never carried by a press on another.
    #[test]
    fn a_press_never_commits_what_the_working_copy_of_the_allowlist_holds() {
        let fixture = committing();
        let theirs =
            crate::scanallow::with_entry(None, "x.md", &crate::scanallow::fingerprint("x"));
        std::fs::write(fixture.root.join(NAME), &theirs).unwrap();
        run(&fixture.root, &["add", NAME]);
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();

        let (_, said) = press(&fixture, "notes.md", &mark(&fixture, "notes.md"));

        let text = at_head(&fixture, NAME);
        assert_eq!(text.matches("[[allow]]").count(), 1, "{text}");
        assert!(
            text.contains("notes.md") && !text.contains("x.md"),
            "{text}"
        );
        assert_eq!(
            std::fs::read_to_string(fixture.root.join(NAME)).unwrap(),
            theirs,
            "the working copy is left as it was"
        );
        assert!(said.contains("still not saved"), "{said}");
        let held = standing(&fixture.root).held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert_eq!(
            (held[0].path.as_str(), held[0].reason),
            (NAME, HeldFor::Allowlist)
        );
    }

    /// Continue may wait on the very file, so the press works while a resolve is open, and the
    /// entry and the file are still there once Continue has landed.
    #[test]
    fn a_press_while_a_resolve_is_open_is_committed_and_continue_keeps_it() {
        let (fixture, _bare) = a_plane_that_conflicts_with_its_remote();
        told(&fixture, "push");
        assert!(matches!(
            resolve_start(&fixture),
            resolve::Settled::Stopped(_)
        ));
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();

        let (_, said) = press(&fixture, "notes.md", &mark(&fixture, "notes.md"));

        assert!(at_head(&fixture, NAME).contains("notes.md"), "{said}");
        assert!(at_head(&fixture, "notes.md").contains("hunter2is"));
        let after = standing(&fixture.root);
        assert!(after.held.is_empty(), "{said}");
        assert!(
            after.blocked.is_some(),
            "nothing was pushed, and the window reads that here: {said}"
        );
        std::fs::write(folder(&fixture).join("theirs.md"), "both").unwrap();
        assert_eq!(
            resolve_continue(&fixture, &["theirs.md"]),
            resolve::Settled::Replayed
        );
        assert!(at_head(&fixture, NAME).contains("notes.md"));
        assert!(at_head(&fixture, "notes.md").contains("hunter2is"));
    }

    /// The window's words say the value goes out with the pull request: it is on the branch the
    /// request is made from, whether or not a forge answers.
    #[test]
    fn a_press_in_a_project_that_saves_through_pull_requests_commits_the_entry_and_the_file() {
        let fixture = Fixture::plane();
        told(&fixture, "pr");
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();

        let (_, said) = press(&fixture, "notes.md", &mark(&fixture, "notes.md"));

        assert!(at_head(&fixture, NAME).contains("notes.md"), "{said}");
        assert!(at_head(&fixture, "notes.md").contains("hunter2is"));
        assert_eq!(marked_here(&fixture.root).len(), 1);
    }

    #[test]
    fn a_mark_for_a_value_that_changed_since_lets_nothing_through() {
        let fixture = committing();
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();
        let drawn = mark(&fixture, "notes.md");
        std::fs::write(fixture.root.join("notes.md"), "password: another1\n").unwrap();
        let before = ask(&fixture.root, &["rev-parse", "HEAD"]);

        let (code, said) = press(&fixture, "notes.md", &drawn);

        assert_eq!(code, 1, "{said}");
        assert!(said.contains("Look again"), "{said}");
        assert_eq!(ask(&fixture.root, &["rev-parse", "HEAD"]), before);
        assert!(!fixture.root.join(NAME).exists());
    }

    #[test]
    fn an_entry_taken_back_is_gone_from_the_commit_and_flags_the_value_again() {
        let fixture = committing();
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();
        press(&fixture, "notes.md", &mark(&fixture, "notes.md"));
        let marked = crate::scanallow::marked(&fixture.root);
        assert_eq!(marked.len(), 1);
        assert_eq!(marked[0].path, "notes.md");

        let mut said = String::new();
        let code = remove_entry(
            &fixture.root,
            &marked[0].path,
            &marked[0].fingerprint,
            &mut |line| said.push_str(&format!("{line}\n")),
        );

        assert_eq!(code, 0, "{said}");
        assert!(crate::scanallow::marked(&fixture.root).is_empty());
        assert!(!at_head(&fixture, NAME).contains("sha256:"));
        std::fs::write(
            fixture.root.join("notes.md"),
            "password: hunter2is\n\nmore\n",
        )
        .unwrap();
        let (code, said) = fixture.just_save();
        assert_eq!(code, 1, "{said}");
    }

    #[test]
    fn a_press_is_remembered_here_until_it_is_taken_back_and_a_teammates_never_is() {
        let fixture = committing();
        std::fs::write(fixture.root.join("notes.md"), "password: hunter2is\n").unwrap();
        press(&fixture, "notes.md", &mark(&fixture, "notes.md"));
        // An entry that came in from another machine: committed, and pressed nowhere here.
        let mine = at_head(&fixture, NAME);
        let both = crate::scanallow::with_entry(
            Some(&mine),
            "theirs.md",
            &crate::scanallow::fingerprint("theirs"),
        );
        std::fs::write(fixture.root.join(NAME), both).unwrap();
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "a teammate's"]);

        let here = marked_here(&fixture.root);
        assert_eq!(here.len(), 1, "{here:?}");
        assert_eq!(here[0].path, "notes.md");

        let mut said = String::new();
        let code = take_back(&fixture.root, &here[0].id, &mut |line| {
            said.push_str(&format!("{line}\n"));
        });

        assert_eq!(code, 0, "{said}");
        assert!(marked_here(&fixture.root).is_empty());
        assert_eq!(crate::scanallow::marked(&fixture.root).len(), 1);
    }

    #[test]
    fn a_file_is_held_since_the_first_of_the_saves_in_a_row_that_held_it() {
        let fixture = committing();
        let line = |at: u32, held: serde_json::Value| {
            super::super::journal_append(
                &fixture.root,
                &serde_json::json!({ "at": at, "held": held }),
            );
        };
        let held = |paths: &[&str]| {
            serde_json::Value::Array(
                paths
                    .iter()
                    .map(|path| serde_json::json!({ "path": path }))
                    .collect(),
            )
        };
        line(10, held(&["a.md"]));
        line(20, held(&[]));
        line(30, held(&["a.md"]));
        line(35, serde_json::Value::Null);
        line(40, held(&["a.md", "b.md"]));

        let since = super::super::held_since(&fixture.root);

        assert_eq!(since.get("a.md"), Some(&30.0));
        assert_eq!(since.get("b.md"), Some(&40.0));
        line(50, held(&[]));
        assert!(super::super::held_since(&fixture.root).is_empty());
    }

    /// Moved, moved and changed, or removed: each is a change to it, under both of its names.
    #[test]
    fn a_move_of_the_allowlist_and_its_removal_are_saved_by_no_save() {
        let entry = crate::scanallow::with_entry(None, "a.md", &crate::scanallow::fingerprint("a"));
        let old = crate::scanallow::FILE;
        for (moved, changed) in [(true, false), (true, true), (false, false)] {
            let fixture = Fixture::plane();
            std::fs::write(fixture.root.join(old), &entry).unwrap();
            run(&fixture.root, &["add", "-A"]);
            run(&fixture.root, &["commit", "-q", "-m", "by the person"]);
            std::fs::remove_file(fixture.root.join(old)).unwrap();
            if moved {
                let text = if changed { "" } else { entry.as_str() };
                std::fs::write(fixture.root.join(NAME), text).unwrap();
            }

            let (code, said) = saved_as(&fixture.root, Trigger::Manual);

            assert_eq!(code, 1, "{moved} {changed}: {said}");
            assert!(said.contains(old), "{moved} {changed}: {said}");
            let names = ask(&fixture.root, &["ls-tree", "--name-only", "HEAD"]);
            assert!(!names.contains(NAME), "{names}");
            assert!(names.contains(old), "{names}");
        }
    }
}

/// #10578 (ADR 0141): a save that brings the remote in commits first, then brings in, then
/// pushes, in one run.
mod one_run {
    use super::*;

    const SECRET: &str = "# the deploy\n\npassword: hunter2is\n";

    fn request(root: &Path) -> Request<'_> {
        Request {
            root,
            message: Some("mine"),
            sign: false,
            no_push: false,
            cwd: root,
            provenance: None,
            for_a_chat: false,
        }
    }

    /// `purlis save --pull`, and what it said.
    fn pulling(scene: &Scene) -> (u8, String) {
        let mut said = String::new();
        let code = super::super::save_and_pull(&request(&scene.fixture.root), &mut |line| {
            said.push_str(&format!("{line}\n"));
        });
        (code, said)
    }

    /// The window's Save button, and what it said.
    fn button(scene: &Scene) -> (u8, String) {
        let mut said = String::new();
        let code = super::super::save_as(
            &request(&scene.fixture.root),
            Trigger::Manual,
            &mut |line| said.push_str(&format!("{line}\n")),
        );
        (code, said)
    }

    fn on_the_remote(scene: &Scene) -> String {
        run(&scene.theirs, &["fetch", "-q", "origin"]);
        ask(
            &scene.theirs,
            &["ls-tree", "-r", "--name-only", "origin/main"],
        )
    }

    #[test]
    fn unsaved_work_and_incoming_commits_both_end_on_the_remote() {
        for save in [pulling, button] {
            let scene = Scene::new(&[("a.md", b"one\n")]);
            scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
            write(&scene.fixture.root, "mine.md", b"mine\n");

            let (code, said) = save(&scene);

            assert_eq!(code, 0, "{said}");
            assert!(said.contains("Brought in 1 incoming commit."), "{said}");
            let there = on_the_remote(&scene);
            assert!(
                there.contains("mine.md") && there.contains("theirs.md"),
                "{there}\n{said}"
            );
            assert_eq!(scene.at("theirs.md"), b"theirs\n");
            assert_eq!(ask(&scene.fixture.root, &["status", "--porcelain"]), "");
            let last = journal(&scene.fixture.root).pop().expect("a line");
            assert_eq!(last["outcome"], "saved", "{last}");
        }
    }

    #[test]
    fn on_a_conflict_the_commit_stays_the_folder_is_untouched_and_resolve_is_offered() {
        for save in [pulling, button] {
            let scene = Scene::new(&[("a.md", b"one\n")]);
            scene.theirs("theirs", |dir| write(dir, "a.md", b"theirs\n"));
            write(&scene.fixture.root, "a.md", b"mine\n");

            let (code, said) = save(&scene);

            assert_eq!(code, 0, "{said}");
            assert!(said.contains("Resolve"), "{said}");
            assert_eq!(scene.at("a.md"), b"mine\n");
            assert_eq!(scene.fixture.head_subject(), "mine");
            assert_eq!(ask(&scene.fixture.root, &["status", "--porcelain"]), "");
            assert!(gitstate::stopped(&scene.fixture.root).is_none());
            assert_eq!(standing(&scene.fixture.root).conflicts, ["a.md"], "{said}");
        }
    }

    #[test]
    fn incoming_commits_that_change_a_held_file_wait_and_name_it() {
        for save in [pulling, button] {
            // With work of its own to save, and with none.
            for own in [true, false] {
                let scene = Scene::new(&[("held.md", b"before\n")]);
                scene.theirs("theirs", |dir| {
                    write(dir, "held.md", b"theirs\n");
                    write(dir, "theirs.md", b"theirs\n");
                });
                write(&scene.fixture.root, "held.md", SECRET.as_bytes());
                if own {
                    write(&scene.fixture.root, "mine.md", b"mine\n");
                }

                let (code, said) = save(&scene);

                // Saved here with work of its own to save, and nothing saved with none.
                assert_eq!(code, u8::from(!own), "own {own}: {said}");
                assert!(
                    said.contains("the remote's commits change `held.md`"),
                    "own {own}: {said}"
                );
                let now = standing(&scene.fixture.root);
                assert_eq!(now.stage, Stage::Blocked, "own {own}: {said}");
                assert_eq!(now.waits_on, ["held.md"]);
                let why = now.blocked.expect("why");
                assert!(why.contains("`held.md`") && why.contains("push"), "{why}");
                assert_eq!(scene.at("held.md"), SECRET.as_bytes(), "own {own}: {said}");
                assert!(!scene.fixture.root.join("theirs.md").exists(), "{said}");
                assert_eq!(scene.fixture.head_subject() == "mine", own, "{said}");
            }
        }
    }

    /// Three commits of theirs, the middle one changing the file held back here.
    fn held_in_the_middle() -> Scene {
        let scene = Scene::new(&[("held.md", b"before\n")]);
        for name in ["first.md", "held.md", "last.md"] {
            scene.theirs(name, |dir| write(dir, name, b"theirs\n"));
        }
        write(&scene.fixture.root, "held.md", SECRET.as_bytes());
        scene
    }

    fn only_the_first_came_in(scene: &Scene, said: &str) {
        assert_eq!(scene.at("first.md"), b"theirs\n", "{said}");
        assert!(!scene.fixture.root.join("last.md").exists(), "{said}");
        assert_eq!(scene.at("held.md"), SECRET.as_bytes(), "{said}");
    }

    #[test]
    fn the_commits_before_the_first_that_changes_a_held_file_come_in_and_the_rest_wait() {
        for save in [pulling, button] {
            let scene = held_in_the_middle();
            write(&scene.fixture.root, "mine.md", b"mine\n");

            let (code, said) = save(&scene);

            assert_eq!(code, 0, "{said}");
            only_the_first_came_in(&scene, &said);
            assert!(said.contains("Brought in 1 incoming commit."), "{said}");
            assert!(said.contains("2 incoming commits not brought in"), "{said}");
            assert_eq!(scene.fixture.head_subject(), "mine", "saved here: {said}");
            assert!(!on_the_remote(&scene).contains("mine.md"), "{said}");
            let last = journal(&scene.fixture.root).pop().expect("a line");
            assert_eq!(last["outcome"], "blocked", "{last}");

            // Settled, the block is gone at once, and one save finishes both sides.
            run(&scene.fixture.root, &["checkout", "-q", "--", "held.md"]);
            assert_eq!(standing(&scene.fixture.root).blocked, None);
            let (code, said) = save(&scene);
            assert_eq!(code, 0, "{said}");
            assert_eq!(scene.at("last.md"), b"theirs\n", "{said}");
            assert!(on_the_remote(&scene).contains("mine.md"), "{said}");
        }
    }

    #[test]
    fn the_regular_fetch_brings_in_the_same_commits_where_every_changed_file_is_held() {
        let scene = held_in_the_middle();

        let came = super::super::fetch(&scene.fixture.root, true).expect("fetched");

        assert_eq!((came.behind, came.brought, came.moved), (3, 1, true));
        let waits_for = super::super::WaitsFor {
            files: vec!["held.md".to_owned()],
            beside: false,
        };
        assert_eq!(came.held, Some(Held::HeldBack(waits_for)));
        only_the_first_came_in(&scene, "the fetch");
        assert_eq!(standing(&scene.fixture.root).stage, Stage::Blocked);

        // Again: nothing more comes in, and nothing is written.
        let again = super::super::fetch(&scene.fixture.root, true).expect("fetched");
        assert_eq!((again.behind, again.brought, again.moved), (2, 0, false));

        // A file that is not held still holds a fetch up, as a pull never moves unsaved work.
        write(&scene.fixture.root, "mine.md", b"mine\n");
        let unsaved = super::super::fetch(&scene.fixture.root, true).expect("fetched");
        assert_eq!(unsaved.held, Some(Held::Unsaved));
    }

    /// A held file made in the second git's untracked cache was written is still named once a
    /// fetch has brought commits in beside it.
    #[test]
    fn a_held_file_made_in_the_second_the_index_was_written_is_named_after_a_fetch() {
        let scene = Scene::new(&[("notes/kept.md", b"kept\n")]);
        scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
        twoclones::made_in_the_indexs_second(&scene.fixture.root, "notes/held.md", SECRET);

        let came = super::super::fetch(&scene.fixture.root, true).expect("fetched");

        assert_eq!((came.brought, came.moved), (1, true));
        let seen = standing(&scene.fixture.root);
        assert_eq!(seen.held.len(), 1, "{seen:?}");
        assert_eq!(seen.held[0].path, "notes/held.md");
    }

    /// Auto-save goes on committing while pushes wait, and has nothing to do once it has.
    #[test]
    fn auto_save_still_commits_while_pushes_wait_on_a_held_file_and_does_not_loop() {
        let scene = held_in_the_middle();
        super::super::fetch(&scene.fixture.root, true).expect("fetched");
        write(&scene.fixture.root, "mine.md", b"mine\n");
        let before = standing(&scene.fixture.root);
        assert!(before.saves_by_itself() && crate::autosave::worth_saving(&before));

        let mut said = String::new();
        super::super::save_as(&request(&scene.fixture.root), Trigger::Quiet, &mut |line| {
            said.push_str(&format!("{line}\n"));
        });

        assert_eq!(scene.fixture.head_subject(), "mine", "{said}");
        only_the_first_came_in(&scene, &said);
        let after = standing(&scene.fixture.root);
        assert_eq!(after.stage, Stage::Blocked);
        assert!(!crate::autosave::worth_saving(&after), "{after:?}");
    }

    #[test]
    fn incoming_commits_that_touch_no_held_file_come_in_beside_it() {
        for save in [pulling, button] {
            let scene = Scene::new(&[("held.md", b"before\n")]);
            scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
            write(&scene.fixture.root, "held.md", SECRET.as_bytes());

            let (code, said) = save(&scene);

            assert_eq!(code, 1, "every changed file is held: {said}");
            assert_eq!(scene.at("theirs.md"), b"theirs\n", "{said}");
            assert_eq!(scene.at("held.md"), SECRET.as_bytes(), "{said}");
        }
    }

    /// Only what waits with a held file changed: that file is named, and no other held one is.
    #[test]
    fn a_memorys_index_waits_for_the_memories_it_lists_and_for_no_other_held_file() {
        use super::super::{WaitsFor, held_now_among, said_waits_on};
        let fixture = Fixture::plane();
        let index = "workspaces/alpha/memory/MEMORY.md".to_owned();
        let note = "workspaces/alpha/memory/note.md";
        write(&fixture.root, &index, b"# Memory\n");
        run(&fixture.root, &["add", "-A"]);
        run(&fixture.root, &["commit", "-q", "-m", "an index"]);
        write(
            &fixture.root,
            &index,
            b"# Memory\n- [Note](note.md) \xe2\x80\x94 a note\n",
        );
        write(&fixture.root, note, SECRET.as_bytes());
        write(&fixture.root, "other.md", SECRET.as_bytes());
        let seen = standing(&fixture.root);
        assert_eq!(seen.held.len(), 2, "the premise: {:?}", seen.held);
        assert_eq!(seen.waiting, [index.as_str()], "the premise");

        let waits_for = held_now_among(&fixture.root, std::slice::from_ref(&index));
        let expected = WaitsFor {
            files: vec![note.to_owned()],
            beside: true,
        };
        assert_eq!(waits_for, expected);
        let said = said_waits_on(&waits_for);
        assert!(said.contains("change a file that waits with"), "{said}");

        let itself = held_now_among(&fixture.root, &[index, "other.md".to_owned()]);
        assert_eq!(
            (itself.files, itself.beside),
            (vec!["other.md".to_owned()], false)
        );
        assert!(held_now_among(&fixture.root, &["calm.md".to_owned()]).is_empty());
    }

    /// git takes no commit over an ignored file, so ignoring it would leave every push waiting with
    /// nothing held back to settle.
    #[test]
    fn a_large_file_an_incoming_commit_changes_too_is_not_ignored_until_none_does() {
        use crate::planegit::heldacts::{IgnoreAnswer, ignore};
        let scene = Scene::new(&[("a.md", b"one\n")]);
        scene.theirs("theirs", |dir| write(dir, "dump.bin", b"theirs\n"));
        let root = &scene.fixture.root;
        let file = std::fs::File::create(root.join("dump.bin")).unwrap();
        file.set_len(11 << 20).unwrap();
        super::super::fetch(root, true).expect("fetched");
        assert_eq!(standing(root).waits_on, ["dump.bin"], "the premise");
        let press = || {
            let mut said = String::new();
            let answer = ignore(root, "dump.bin", &mut |line: Say| {
                said.push_str(&format!("{line}\n"));
            });
            (answer, said)
        };
        let list = || std::fs::read(root.join(".gitignore")).ok();
        let before = (list(), ask(root, &["rev-parse", "HEAD"]));

        let (answer, said) = press();

        assert_eq!(answer, IgnoreAnswer::Refused, "{said}");
        assert!(said.contains("an incoming commit changes it too"), "{said}");
        assert_eq!(
            (list(), ask(root, &["rev-parse", "HEAD"])),
            before,
            "{said}"
        );
        assert_eq!(standing(root).waits_on, ["dump.bin"], "{said}");

        // As a fetch leaves it once no commit there changes the file.
        run(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let (answer, said) = press();
        assert_eq!(answer, IgnoreAnswer::Saved, "{said}");
        assert!(standing(root).held.is_empty(), "{said}");
    }

    #[test]
    fn a_file_the_incoming_commits_add_is_never_written_over_one_git_ignores_here() {
        let scene = Scene::new(&[("sub/.gitignore", b"local.md\n")]);
        scene.theirs("theirs", |dir| {
            write(dir, "sub/local.md", b"theirs\n");
            run(dir, &["add", "-f", "sub/local.md"]);
        });
        write(&scene.fixture.root, "sub/local.md", b"mine alone\n");
        write(&scene.fixture.root, "mine.md", b"mine\n");

        let (_, said) = pulling(&scene);

        assert!(said.contains("`sub/local.md`"), "{said}");
        assert_eq!(scene.at("sub/local.md"), b"mine alone\n");
        assert_eq!(scene.fixture.head_subject(), "mine");
        // Not held back, so nothing blocks: the push that did not land says why.
        let now = standing(&scene.fixture.root);
        assert_eq!(now.blocked, None, "{said}");
        let why = now.push_failed.expect("the push is recorded");
        assert!(why.contains("`sub/local.md`"), "{why}");
    }

    /// Whether the save under test has made its commit, `mine`: from then on, status fails.
    fn once_committed(root: &Path) -> bool {
        ask(root, &["log", "-1", "--format=%s"]).trim() == "mine"
    }

    /// By the save that brings the remote in first, and by the push's own retry in one that does
    /// not.
    #[test]
    fn where_git_cannot_say_what_is_unsaved_a_save_commits_and_brings_nothing_in() {
        fn plain(scene: &Scene) -> (u8, String) {
            let mut said = String::new();
            let code = super::super::save(&request(&scene.fixture.root), &mut |line| {
                said.push_str(&format!("{line}\n"));
            });
            (code, said)
        }
        type Save = fn(&Scene) -> (u8, String);
        let saves: [(Save, bool); 3] = [(pulling, true), (button, true), (plain, false)];
        for (save, first) in saves {
            let scene = Scene::new(&[("a.md", b"one\n")]);
            scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
            write(&scene.fixture.root, "mine.md", b"mine\n");

            let (_, said) = with_status(once_committed, || save(&scene));

            assert_eq!(scene.fixture.head_subject(), "mine", "{said}");
            assert_eq!(
                said.contains("1 incoming commit not brought in: git could not say"),
                first,
                "{said}"
            );
            assert!(
                said.contains("the remote's commits were not brought in: git could not say"),
                "the push's retry stops too: {said}"
            );
            assert!(!scene.fixture.root.join("theirs.md").exists(), "{said}");
            assert!(!on_the_remote(&scene).contains("mine.md"), "{said}");
            let why = standing(&scene.fixture.root).push_failed.expect("recorded");
            assert!(why.contains("git could not say"), "{why}");
        }
    }

    #[test]
    fn where_git_cannot_say_what_is_unsaved_a_fetch_moves_nothing() {
        let scene = Scene::new(&[("a.md", b"one\n")]);
        scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));

        let came = with_status(
            |_| true,
            || super::super::fetch(&scene.fixture.root, true).expect("fetched"),
        );

        assert_eq!((came.behind, came.brought, came.moved), (1, 0, false));
        assert!(matches!(came.held, Some(Held::Unread(_))), "{came:?}");
        assert!(!scene.fixture.root.join("theirs.md").exists());
    }

    #[test]
    fn a_failed_move_puts_nothing_back_over_a_file_that_was_not_saved() {
        let scene = Scene::new(&[("held.md", b"before\n")]);
        scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
        // A commit of this machine's own touched the file, so the two sides differ in it.
        scene.mine("mine", |dir| write(dir, "held.md", b"mine\n"));
        let theirs = scene.theirs.display().to_string();
        let as_origin = "+refs/heads/main:refs/remotes/origin/main";
        run(&scene.fixture.root, &["fetch", "-q", &theirs, as_origin]);
        write(&scene.fixture.root, "held.md", SECRET.as_bytes());
        let head = ask(&scene.fixture.root, &["rev-parse", "HEAD"]);

        let put = super::super::update::put_back(
            &scene.fixture.root,
            head.trim(),
            "refs/remotes/origin/main",
            &["held.md".to_owned()],
        );

        assert!(put.is_ok(), "{put:?}");
        assert_eq!(scene.at("held.md"), SECRET.as_bytes());
    }

    #[test]
    fn a_project_whose_mode_is_off_commits_nothing_and_still_takes_what_came_in() {
        let settings: &[u8] = b"[plane]\nname = \"fixture\"\nmode = \"off\"\n";
        let scene = Scene::new(&[("charter.toml", settings)]);
        scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));

        let (code, said) = pulling(&scene);

        assert_eq!(code, 0, "{said}");
        assert_eq!(scene.at("theirs.md"), b"theirs\n", "{said}");
        assert_eq!(scene.fixture.head_subject(), "theirs");

        // With work in the tree it waits, and the work is left alone.
        scene.theirs("more", |dir| write(dir, "more.md", b"more\n"));
        write(&scene.fixture.root, "mine.md", b"mine\n");
        let (_, said) = pulling(&scene);
        assert!(!scene.fixture.root.join("more.md").exists(), "{said}");
        assert_eq!(scene.fixture.head_subject(), "theirs");
    }

    #[test]
    fn a_save_for_a_chat_brings_nothing_in() {
        let scene = Scene::new(&[("a.md", b"one\n")]);
        scene.theirs("theirs", |dir| write(dir, "theirs.md", b"theirs\n"));
        write(&scene.fixture.root, "mine.md", b"mine\n");
        let mut said = String::new();
        super::super::save_as(
            &Request {
                for_a_chat: true,
                ..request(&scene.fixture.root)
            },
            Trigger::Manual,
            &mut |line| said.push_str(&format!("{line}\n")),
        );
        assert!(!scene.fixture.root.join("theirs.md").exists(), "{said}");
        assert_eq!(scene.fixture.head_subject(), "mine", "{said}");
    }
}
