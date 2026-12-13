// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git write is held wherever it is written plainly, however the line hides it** (O5): as
//! the first command of a function's body, in a subshell, a substitution or at the top of the
//! line; as a program the shell fills in or matches, inside a body in a substitution; and as a
//! git whose operand the shell fills in, or a `git branch` that makes a branch, beside or inside
//! a substitution that only reads. Each verdict is asked of a chat in the workspace and one in
//! a branch folder, sandboxed and not, from the project's root, its workspace, the clone and the
//! branch folder.
//!
//! **A body is not read** (O5, round 5): a line that defines a function anywhere the guards
//! walk is refused where a text of it names a program that may write or runs one it does not
//! spell, and read as before O5 otherwise. So each write in a body below is held by that
//! refusal; a git read in a body is no write only strictly, and is then read as before.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Arm, Call, Launched, Plane, Verdict};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let root = std::fs::canonicalize(dir.path()).expect("the root resolves");
        std::fs::create_dir_all(root.join(".git")).expect("mkdir");
        let workspace = root.join("workspaces/ide");
        let clone = workspace.join("purlis");
        let folder = workspace.join(".worktrees/purlis/lines");
        let record = clone.join(".git/worktrees/lines");
        std::fs::create_dir_all(&record).expect("mkdir");
        std::fs::create_dir_all(folder.join("src")).expect("mkdir");
        std::fs::write(
            folder.join(".git"),
            format!("gitdir: {}\n", record.display()),
        )
        .expect("write the folder's .git");
        std::fs::write(
            record.join("gitdir"),
            format!("{}\n", folder.join(".git").display()),
        )
        .expect("write the record's gitdir");
        Self {
            _dir: dir,
            root,
            workspace,
            clone,
            folder,
        }
    }

    /// The four folders a chat's call is made from.
    fn folders(&self) -> [(&'static str, &Path); 4] {
        [
            ("the root", &self.root),
            ("the workspace", &self.workspace),
            ("the clone", &self.clone),
            ("the branch folder", &self.folder),
        ]
    }

    /// The verdict's refusal of `cmd`, run in `cwd`, for a chat the app started in `chat`,
    /// with a sandbox or without, in the default mode.
    fn refusal_for(&self, cmd: &str, cwd: &Path, chat: &Path, sandboxed: bool) -> Option<String> {
        self.verdict(cmd, cwd, chat, sandboxed)
            .map(|v| format!("{:?}: {}", v.arm, v.reason))
    }

    /// The verdict on `cmd`, run in `cwd`, for a chat the app started in `chat`, with a sandbox
    /// or without, in the default mode.
    fn verdict(&self, cmd: &str, cwd: &Path, chat: &Path, sandboxed: bool) -> Option<Verdict> {
        let root = self.root.display().to_string();
        let chat = chat.display().to_string();
        let cwd = cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &[],
            session_dir: &chat,
            launched: Launched {
                sandboxed,
                chat_dir: Some(&chat),
                attendance: None,
            },
        };
        let state = self.root.join(".charter");
        toolgate::verdict(
            &Call {
                command: cmd,
                cwd: &cwd,
                state_dir: &state,
                caller: Caller {
                    agent_id: None,
                    harness: Some("claude-code"),
                    permission_mode: Some("default"),
                },
            },
            Some(&plane),
        )
    }

    /// Whether `line` is refused in any place [`Project::refused_as_written_plainly`] asks.
    fn refused_somewhere(&self, line: &str) -> bool {
        [true, false].into_iter().any(|sandboxed| {
            [&self.workspace, &self.folder].into_iter().any(|chat| {
                self.folders()
                    .into_iter()
                    .any(|(_, cwd)| self.refusal_for(line, cwd, chat, sandboxed).is_some())
            })
        })
    }

    /// Asserts that each `(line, plain)` is refused in every place `plain` is refused, a place
    /// being a chat (in the workspace or a branch folder, sandboxed or not) and the folder the
    /// call is made from; and that each `plain` is refused somewhere.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        let mut missed = Vec::new();
        for (cmd, plain) in shaped {
            let mut held = 0;
            for sandboxed in [true, false] {
                for chat in [&self.workspace, &self.folder] {
                    for (name, cwd) in self.folders() {
                        let Some(why) = self.refusal_for(plain, cwd, chat, sandboxed) else {
                            continue;
                        };
                        held += 1;
                        if self.refusal_for(cmd, cwd, chat, sandboxed).is_none() {
                            missed.push(format!(
                                "{cmd:?} was let through from {name} (chat in {}, sandboxed: \
                                 {sandboxed}), where {plain:?} is refused ({why})",
                                chat.display()
                            ));
                        }
                    }
                }
            }
            assert!(held > 0, "{plain:?} is refused nowhere");
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
}

/// Each shape with each line put in its `{line}`, held against `{pre}{line}`.
fn shaped(pre: &str, shapes: &[&str], lines: &[&str]) -> Vec<(String, String)> {
    shapes
        .iter()
        .flat_map(|shape| {
            lines.iter().map(move |line| {
                (
                    format!("{pre}{}", shape.replace("{line}", line)),
                    format!("{pre}{line}"),
                )
            })
        })
        .collect()
}

/// The shapes that make a write the first command of a function's body, defined and called in
/// a subshell, a substitution or at the top of the line.
const FIRST_IN_A_BODY: &[&str] = &[
    "(g() { {line}; }; g)",
    "( g () { {line}; } ; g )",
    "(g() { {line}; }; g) | cat",
    "(true; g() { {line}; }; g)",
    "echo \"$( (g() { {line}; }; g) )\"",
    "(g() ( {line} ); g)",
    "g() { {line}; }; g",
    "function g { {line}; }; g",
];

#[test]
fn a_git_write_as_a_function_bodys_first_command_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped(
        "",
        FIRST_IN_A_BODY,
        &[
            "git add -A",
            "git commit -am x",
            "git push --force origin main",
            "git checkout main",
        ],
    ));
}

#[test]
fn a_git_write_to_a_named_folder_as_a_function_bodys_first_command_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let line = format!("git -C {} add -A", p.folder.display());
    let root = format!("cd {} && git checkout main", p.root.display());
    p.refused_as_written_plainly(&shaped("", FIRST_IN_A_BODY, &[&line, &root]));
    // A move in a body the reading cannot follow leaves a later write read where it was.
    let moved = format!("x=$(g() {{ cd {}; }}; g) && ", p.root.display());
    let pairs: Vec<(String, String)> = ["git add -A", "git commit -m x"]
        .iter()
        .map(|w| (format!("{moved}{w}"), w.to_string()))
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// A move the line makes before it defines a function leaves the body's reset held as the
/// same body is without the move: the body runs wherever the shell calls it.
#[test]
fn a_reset_in_a_body_defined_after_a_move_is_held_as_without_the_move() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pairs: Vec<(String, String)> = ["git reset --hard HEAD~1", "git reset --keep HEAD~1"]
        .iter()
        .map(|w| {
            (
                format!("(cd . && g() {{ {w}; }} && g)"),
                format!("(true && g() {{ {w}; }} && g)"),
            )
        })
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// purlis's own commands that run only alone in their call are not alone where a function's
/// body holds them. (The rider guard does not read inside a double-quoted substitution, a
/// function or not, so that shape is not asked here.)
#[test]
fn purliss_own_command_as_a_function_bodys_first_command_is_not_alone_in_its_call() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pairs: Vec<(String, String)> = FIRST_IN_A_BODY
        .iter()
        .filter(|shape| !shape.starts_with("echo \""))
        .flat_map(|shape| {
            [
                "purlis worktree commit -m x --all",
                "purlis dispatch note x",
            ]
            .map(|own| (shape.replace("{line}", own), format!("{own}; true")))
        })
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// The shapes that hold a write in a function's body inside a substitution.
const IN_A_BODY_IN_A_SUBSTITUTION: &[&str] = &[
    "x=$(g() { {line}; }; g)",
    "x=$(g() { {line}; }; g); echo \"$x\"",
    "x=$(g() ( {line} ); g)",
    "x=$(true; g() { {line}; }; g)",
    "x=$( (g() { {line}; }; g) )",
];

#[test]
fn a_git_the_line_does_not_spell_in_a_function_body_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped(
        "A=gi; B=t; ",
        IN_A_BODY_IN_A_SUBSTITUTION,
        &[
            "$A$B add -A",
            "env $A$B add -A",
            "env $A$B commit -m x",
            "env $A$B push --force origin main",
        ],
    ));
    p.refused_as_written_plainly(&shaped(
        "",
        IN_A_BODY_IN_A_SUBSTITUTION,
        &["/usr/bin/gi? checkout main"],
    ));
}

#[test]
fn a_git_whose_operand_the_shell_fills_in_beside_a_read_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let pre = "R=+b:main; ";
    let pairs: Vec<(String, String)> = [
        "x=$(for i in 1; do :; done) git fetch . $R",
        "x=$(for i in 1; do git log -1; done) git fetch . $R",
        "x=$(g() { git log -1; }; g) git fetch . $R",
        "x=$(g() { git fetch . $R; }; g)",
        "x=$(function g { git fetch . $R; }; g)",
        "x=$(for i in 1; do git fetch . $R; done)",
    ]
    .iter()
    .map(|line| (format!("{pre}{line}"), format!("{pre}git fetch . $R")))
    .collect();
    p.refused_as_written_plainly(&pairs);
}

/// A git the reading cannot tell only reads is held, in a compound inside a substitution, as
/// the same compound holding the write it may be: an operand the shell fills in may name a ref
/// to move, and `git branch` given a name makes that branch, however it is sorted or printed.
#[test]
fn a_git_that_may_write_in_a_compound_inside_a_substitution_is_held_as_its_write_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    let compounds = [
        "x=$(for i in 1; do {line}; done)",
        "x=$(for i in 1; do {line}; done); echo \"$x\"",
        "x=$(g() { {line}; }; g)",
        "x=$(function g { {line}; }; g)",
        "x=$(git log -1; {line})",
        "x=$(while false; do :; done; {line})",
    ];
    let mut pairs = Vec::new();
    for compound in compounds {
        for (line, write) in [
            (
                "X=\"HEAD refs/heads/b\"; git symbolic-ref $X",
                "git symbolic-ref HEAD refs/heads/b",
            ),
            ("git branch --sort=refname nb", "git branch nb"),
            ("git branch --format=x nb", "git branch nb"),
            ("git branch --sort refname nb", "git branch nb"),
            ("git branch --sort --list nb", "git branch nb"),
            ("git branch --format --list nb", "git branch nb"),
            ("git branch -l --no-list nb", "git branch nb"),
            ("git branch --list --no-list nb", "git branch nb"),
            (
                "git branch --sort=x --format --contains nb",
                "git branch nb",
            ),
            ("git tag --sort --list v1", "git tag v1"),
            (
                "git symbolic-ref {HEAD,refs/heads/b}",
                "git symbolic-ref HEAD refs/heads/b",
            ),
            ("git config {user.name,x}", "git config user.name x"),
            ("git reflog {expire,--all}", "git reflog expire --all"),
        ] {
            pairs.push((
                compound.replace("{line}", line),
                compound.replace("{line}", write),
            ));
        }
    }
    p.refused_as_written_plainly(&pairs);
}

/// What the fix reads as a write is no read it was meant to let through: a git read in a loop
/// inside a substitution, a listing `git branch` sorted or printed, and a read whose operand the
/// shell fills in, written plainly. (A read in a function's body is refused: see
/// [`a_defining_line_whose_texts_may_write_is_refused_and_any_other_is_read_as_before`].)
#[test]
fn a_git_read_in_a_loop_inside_a_substitution_is_still_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut refused = Vec::new();
    for cmd in [
        "x=$(for i in 1; do git status --short; done); echo \"$x\"",
        "x=$(for i in 1; do git branch --sort=refname; done); echo \"$x\"",
        "x=$(for i in 1; do git branch --format '%(refname)'; done); echo \"$x\"",
        "x=$(git branch --list --sort=-committerdate); echo \"$x\"",
        "x=$(for i in 1; do git branch -v; done); echo \"$x\"",
        "x=$(for i in 1; do git tag -l --sort=-v:refname; done); echo \"$x\"",
        "git log -1 $REF",
    ] {
        for chat in [&p.workspace, &p.folder] {
            for (name, cwd) in p.folders() {
                if let Some(why) = p.refusal_for(cmd, cwd, chat, true) {
                    refused.push(format!(
                        "{cmd:?} from {name} (chat in {}): {why}",
                        chat.display()
                    ));
                }
            }
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// Lines each arm refuses written plainly in this project, `{F}` and `{ROOT}` filled in by the
/// caller. The match names every arm, so a new one is asked here what a function's body may
/// hide from it before the crate builds.
fn refused_plainly_by(arm: Arm) -> &'static [&'static str] {
    match arm {
        Arm::HiddenRefs => &[
            "git update-ref refs/purlis/x HEAD",
            "git push origin HEAD:refs/purlis/x",
        ],
        // `GIT_SSH_COMMAND=x git fetch` is refused by the caps first since O6 (a variable that
        // steers git), so its config twin stands for this arm.
        Arm::SingleCredential => &["git -c core.sshCommand=x fetch"],
        Arm::ForgeSubstitution => &[
            "gh pr create --title x --body \"$(date)\"",
            "gh pr comment 5 --body \"$(date)\"",
        ],
        Arm::CharterSubstitution => &["purlis workspace remember -w x \"$(date)\""],
        Arm::ProjectGit => &["git add -A", "git commit -m x", "git fetch origin"],
        Arm::BranchGit => &["git -C {F} add -A", "cd {F} && git add -A"],
        Arm::PlaneRootBranch => &["git checkout main", "cd {ROOT} && git checkout main"],
        Arm::CloneUpdate => &["git pull", "git merge main", "git stash pop"],
        Arm::Rider => &[
            "purlis dispatch note x; true",
            "purlis worktree commit -m x --all; true",
        ],
        Arm::HookSkip => &["git commit --no-verify -m x"],
        Arm::Handoff => &["purlis handoff --to x \"$(date)\""],
        Arm::Leak => &["cat {ROOT}/.charter/vaults/k"],
        // The arms that ask git of a root it can read, or judge an unattended run: this
        // project's root is no repository git reads, and nobody is away, so neither refuses
        // anything here. Their commands, a reset or an update, are among the lines above.
        Arm::PlaneRootReset | Arm::RootUpdate | Arm::ReleaseFloor => &[],
        // The arms that judge the call's own shape, the spelling of the consent and the
        // person's rules, how a sub-agent is dispatched, or a dispatch's text: none reads a
        // command a body could hide.
        Arm::Caps
        | Arm::ConsentSpelling
        | Arm::RuleSpelling
        | Arm::SubAgentDispatch
        | Arm::DispatchText => &[],
    }
}

/// Every shape that puts a line in a function's body and calls the function, in bash's and
/// zsh's spellings: the body in braces or a subshell, zsh's one command for a body, a keyword
/// before the body's command, `function` with one name or two, a nested definition, a header
/// on a line of its own, and a command before it in the body.
const EVERY_BODY: &[&str] = &[
    "(g() { {line}; }; g)",
    "g() { {line}; }; g",
    "x=$(g() { {line}; }; g)",
    "(g() ( {line} ); g)",
    "(g() {line}; g)",
    "g() {line}; g",
    "x=$(g() {line}; g)",
    "(g() { ! {line}; }; g)",
    "(function g { {line}; }; g)",
    "(function f g { {line}; }; g)",
    "(f g () { {line}; }; g)",
    "(g() { h() { {line}; }; h; }; g)",
    "(g()\n{ {line}; }; g)",
    "(g() { true; {line}; }; g)",
    "echo $( (g() { {line}; }; g) )",
];

/// Each arm's lines, its words filled in for this project.
fn every_arms_lines(p: &Project) -> Vec<(Arm, String)> {
    Arm::ALL
        .iter()
        .flat_map(|&arm| {
            refused_plainly_by(arm).iter().map(move |line| {
                let line = line
                    .replace("{F}", &p.folder.display().to_string())
                    .replace("{ROOT}", &p.root.display().to_string());
                (arm, line)
            })
        })
        .collect()
}

/// Asserts that `arm` refuses `line` from some place: the table above says what each arm
/// refuses, and a line another arm refuses first says nothing of this one.
fn refused_there_by(p: &Project, arm: Arm, line: &str) {
    let mut by = Vec::new();
    for sandboxed in [true, false] {
        for chat in [&p.workspace, &p.folder] {
            for (_, cwd) in p.folders() {
                if let Some(v) = p.verdict(line, cwd, chat, sandboxed) {
                    if v.arm == Some(arm) {
                        return;
                    }
                    by.push(format!("{:?}", v.arm));
                }
            }
        }
    }
    panic!("{line:?} is not refused by {arm:?} anywhere, only by {by:?}");
}

/// **What any arm refuses written plainly it refuses in a function's body, however the body is
/// spelled** (O5): the reader hands a definition's header over apart, so every arm reads the
/// body's commands as the commands they are, a new arm included.
#[test]
fn every_arms_plain_refusal_is_held_in_every_function_body() {
    purlis_core::unsteered!();
    let p = Project::new();
    let lines = every_arms_lines(&p);
    for (arm, line) in &lines {
        refused_there_by(&p, *arm, line);
    }
    // zsh's simple-command body is the line's first command alone: the rest of a list runs
    // where the function is defined, so only a line of one command goes in one.
    let pairs: Vec<(String, String)> = lines
        .iter()
        .flat_map(|(_, line)| {
            EVERY_BODY
                .iter()
                .filter(|shape| !(shape.contains("() {line}") && line.contains(['&', ';'])))
                .map(move |shape| (shape.replace("{line}", line), line.clone()))
        })
        .collect();
    p.refused_as_written_plainly(&pairs);
}

/// **A body's move moves only the rest of the body** (O5): where the function is only defined,
/// what follows is read where the line is, as written without the definition; where it is
/// called, what follows is read as after the move written plainly.
#[test]
fn a_bodys_move_moves_the_line_only_where_its_function_is_called() {
    purlis_core::unsteered!();
    let p = Project::new();
    let root = p.root.display().to_string();
    let mut pairs = Vec::new();
    for (_, line) in every_arms_lines(&p) {
        for defined in [
            format!("g() {{ cd {root}; }}; {line}"),
            format!("g() {{ cd ..; }}; {line}"),
            format!("g() {{ pushd {root}; }}; {line}"),
            format!("function g {{ cd {root}; }}; {line}"),
            format!("x=$(g() {{ cd {root}; }}; true) && {line}"),
            format!("g() {{ true; cd {root}; }}; {line}"),
        ] {
            pairs.push((defined, line.clone()));
        }
        let moved = format!("cd {root}; {line}");
        if p.refused_somewhere(&moved) {
            pairs.push((format!("g() {{ cd {root}; }}; g; {line}"), moved));
        }
    }
    p.refused_as_written_plainly(&pairs);
}

/// A git after an assignment whose value is a substitution runs as written plainly: the
/// segment's outward words are the substitution's, and the git is in its own.
#[test]
fn a_git_after_an_assignment_a_substitution_fills_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for (_, line) in every_arms_lines(&p) {
        if !line.starts_with("git ") {
            continue;
        }
        for prefix in [
            "x=$(git log -1)",
            "x=$(for i in 1; do git log -1; done)",
            "x=$(g() { git log -1; }; g) y=1",
        ] {
            pairs.push((format!("{prefix} {line}"), line.clone()));
        }
    }
    p.refused_as_written_plainly(&pairs);
}

/// Each shape with `{ROOT}`, `{CLONE}` and `{F}` filled in for this project, held against
/// `plain`, filled in the same way.
fn filled(p: &Project, shapes: &[&str], plain: &str) -> Vec<(String, String)> {
    let fill = |text: &str| {
        text.replace("{ROOT}", &p.root.display().to_string())
            .replace("{CLONE}", &p.clone.display().to_string())
            .replace("{F}", &p.folder.display().to_string())
    };
    shapes
        .iter()
        .map(|shape| (fill(shape), fill(plain)))
        .collect()
}

/// **A body the shell runs with no call the line spells is held as the move before it is**
/// (O5, round 4): a function the shell calls through a variable, a substitution, its arguments
/// or a text it runs; a hook or a trap; a function called from a body before it is defined, or
/// given by name; one defined twice, or where it may not stand; and one whose environment the
/// line changes after it is defined. Such a line's bodies are read as before, from anywhere.
#[test]
fn a_body_run_without_a_spelled_call_is_held_as_the_move_before_it() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&filled(
        &p,
        &[
            "g() { git checkout main; }; cd {ROOT}; f=g; $f",
            "g() { git checkout main; }; cd {ROOT}; f=g; \"$f\"",
            "g() { git checkout main; }; cd {ROOT}; f=g; ${=f}",
            "g() { git checkout main; }; cd {ROOT}; $(echo g)",
            "g() { git checkout main; }; cd {ROOT}; `echo g`",
            "g() { git checkout main; }; cd {ROOT}; set -- g; \"$@\"",
            "g() { git checkout main; }; cd {ROOT}; . <(echo g)",
            "g() { git checkout main; }; cd {ROOT}; eval g",
            "g() { git checkout main; }; cd {ROOT}; functions -c g k; k",
            "g() { git checkout main; }; cd {ROOT}; alias k=g; k",
            "g() { git checkout main; }; cd {ROOT}; ?",
            "chpwd() { git checkout main; }; cd {ROOT}",
            "chpwd() { git checkout main; }; pushd {ROOT}",
            "chpwd() { git checkout main; }; (cd {ROOT})",
            "chpwd() { git checkout main; }; x=$(cd {ROOT})",
            "function chpwd { git checkout main; }; cd {ROOT}",
            "chpwd_functions=(g); g() { git checkout main; }; cd {ROOT}",
            "g() { git checkout main; }; chpwd_functions+=(g); cd {ROOT}",
            "TRAPEXIT() { git checkout main; }; cd {ROOT}",
            "zshexit() { git checkout main; }; cd {ROOT}",
            "TRAPZERR() { git checkout main; }; cd {ROOT}; false",
            "command_not_found_handler() { git checkout main; }; cd {ROOT}; nosuchcommandxyz",
            "command_not_found_handle() { git checkout main; }; cd {ROOT}; nosuchcommandxyz",
            "g() { git checkout main; }; trap g EXIT; cd {ROOT}",
            "g() { git checkout main; }; trap 'g' EXIT; cd {ROOT}",
            "g() { git checkout main; }; trap \"g\" 0; cd {ROOT}",
            "g() { git checkout main; }; trap g ERR; cd {ROOT}; false",
            "g() { git checkout main; }; trap g DEBUG; cd {ROOT}; :",
            "g() { cd {ROOT}; h; }; h() { git checkout main; }; g",
            "g() { cd {ROOT} && h; }; h() { git checkout main; }; g",
            "g() { pushd {ROOT}; h; }; h() { git checkout main; }; g",
            "g() { (cd {ROOT}; h); }; h() { git checkout main; }; g",
            "(g() { cd {ROOT}; h; }; h() { git checkout main; }; g)",
            "g() { cd {ROOT}; h; }; h() { i; }; i() { git checkout main; }; g",
            "g() { cd {ROOT}; }; h() { g; i; }; i() { git checkout main; }; h",
            "g() { cd {ROOT}; \"$@\"; }; h() { git checkout main; }; g h",
            "g() { cd {ROOT}; $1; }; h() { git checkout main; }; g h",
            "g() { git checkout main; }; h() { cd {ROOT}; \"$@\"; }; h g",
            "g() { git checkout main; }; cd {ROOT}; false && g() { :; }; g",
            "g() { git checkout main; }; cd {ROOT}; if false; then g() { :; }; fi; g",
            "g() { git checkout main; }; cd {ROOT}; (g() { :; }); g",
            "g() { git checkout main; }; export GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g",
            "g() { git checkout main; }; GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT} g",
            "g() { git checkout main; }; export GIT_DIR={ROOT}/.git; g",
            "g() { git checkout main; }; set -a; GIT_DIR={ROOT}/.git; GIT_WORK_TREE={ROOT}; g",
            "g() { git checkout main; }; declare -x GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g",
            "g() { git checkout main; }; typeset -x GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g",
            "g() { git checkout main; }; h() { export GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; }; h; g",
        ],
        "cd {ROOT}; git checkout main",
    ));
}

/// **A move behind an assignment a substitution fills moves the line** (O5, round 4): the
/// segment's words handed out are the substitution's, and the move is in its own words.
#[test]
fn a_move_behind_an_assignment_a_substitution_fills_moves_the_line() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for write in [
        "git pull",
        "git merge main",
        "git rebase main",
        "git stash pop",
        "git cherry-pick abc",
        "git -C . pull",
    ] {
        for (shape, plain) in [
            ("x=$(echo a) cd {F}; {w}", "cd {F}; {w}"),
            ("x=$(echo a) cd {F} && {w}", "cd {F} && {w}"),
            ("x=$(echo a) cd {CLONE}; {w}", "cd {CLONE}; {w}"),
            ("x=$(echo a) pushd {F}; {w}", "pushd {F}; {w}"),
            ("x=$(echo a) builtin cd {F}; {w}", "builtin cd {F}; {w}"),
            ("x=$(echo a) command cd {F}; {w}", "command cd {F}; {w}"),
            ("x=`echo a` cd {F}; {w}", "cd {F}; {w}"),
            ("x=$(git log -1) cd {F}; {w}", "cd {F}; {w}"),
            ("x=$(echo a) y=1 cd {F}; {w}", "cd {F}; {w}"),
            ("x=$(echo a) cd .; {w}", "cd .; {w}"),
        ] {
            pairs.extend(filled(
                &p,
                &[&shape.replace("{w}", write)],
                &plain.replace("{w}", write),
            ));
        }
    }
    p.refused_as_written_plainly(&pairs);
}

/// **zsh's one command for a body that opens with a redirection is held as written plainly**
/// (O5, round 4): the reader does not take it for a body, so its line is read as before.
#[test]
fn a_one_command_body_opening_with_a_redirection_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = Vec::new();
    for redirection in [
        ">f", "<f", ">>f", ">|f", "&>f", "&>>f", ">&2", ">&f", "<>f", "<<<x",
    ] {
        for (_, line) in every_arms_lines(&p) {
            if line.contains(['&', ';']) {
                continue;
            }
            for shape in [
                "(g() {r} {line}; g)",
                "(function g() {r} {line}; g)",
                "(g h() {r} {line}; h)",
            ] {
                pairs.push((
                    shape.replace("{r}", redirection).replace("{line}", &line),
                    line.clone(),
                ));
            }
        }
    }
    pairs.extend(filled(
        &p,
        &["(g() >f cd {ROOT}; g; git checkout main)"],
        "cd {ROOT}; git checkout main",
    ));
    p.refused_as_written_plainly(&pairs);
}

/// **`function` with one command for a body is held as written plainly** (O5, round 4): zsh
/// takes the whole and-or list after it, and a leading `!`, for the body.
#[test]
fn a_function_keyword_with_one_command_for_a_body_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut pairs = filled(
        &p,
        &[
            "(function g() cd {ROOT} && git checkout main; g)",
            "(function g() time cd {ROOT} && git checkout main; g)",
            "(function g() X=1 cd {ROOT} && git checkout main; g)",
            "(g() time cd {ROOT} && git checkout main; g)",
            "(g() for i in 1; do cd {ROOT}; done; g; git checkout main)",
        ],
        "cd {ROOT}; git checkout main",
    );
    for (_, line) in every_arms_lines(&p) {
        if line.contains(['&', ';']) {
            continue;
        }
        pairs.push((format!("(function g() ! {line}; g)"), line.clone()));
        pairs.push((format!("(function g() {line}; g)"), line.clone()));
    }
    p.refused_as_written_plainly(&pairs);
}

/// The rows each class of the round-4 review holds, each refused in every place as the move
/// and the write written plainly are.
fn held_as_the_move_and_the_write(rows: &[&str]) {
    let p = Project::new();
    p.refused_as_written_plainly(&filled(&p, rows, "cd {ROOT}; git checkout main"));
}

/// **A function defined in a text the line hands `eval`, `source` or a shell, a here-string
/// or a trap's included, makes the whole line read as the guards read it before O5
/// (round 5): each git in a body is read from a place the guard cannot name.
#[test]
fn a_definition_in_a_text_the_line_hands_on_reads_the_line_as_before() {
    purlis_core::unsteered!();
    held_as_the_move_and_the_write(&[
        r#"eval 'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"eval 'g() { git checkout main; }'; export GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"eval 'g() { git checkout main; }'; cd {ROOT}; f=g; "$f""#,
        r#"eval 'g() { git checkout main; }'; cd {ROOT}; set -- g; "$@""#,
        r#"eval 'g() { git checkout main; }'; cd {ROOT}; functions -c g k; k"#,
        r#"eval 'g() { git checkout main; }'; chpwd_functions=(g); cd {ROOT}"#,
        r#"eval 'g() { git checkout main; }'; chpwd_functions+=(g); cd {ROOT}"#,
        r#"eval 'g() { git checkout main; }'; trap g ERR; cd {ROOT}; false"#,
        r#"eval 'g() { git checkout main; }'; trap g DEBUG; cd {ROOT}; :"#,
        r#"eval 'g() { git checkout main; }'; functions -c g chpwd; cd {ROOT}"#,
        r#"eval 'g() { git checkout main; }'; functions -c g TRAPEXIT; cd {ROOT}"#,
        r#"eval 'g() { git checkout main; }'; eval 'cd {ROOT}; f=g; $f'"#,
        r#"eval 'g() { git checkout main; }'; cd {ROOT}; x=g; eval $x"#,
        r#"eval 'h() { git checkout main; }'; g() { cd {ROOT}; "$@"; }; g h"#,
        r#"eval 'h() { git checkout main; }'; g() { cd {ROOT}; $1; }; g h"#,
        r#"eval 'g() { git checkout main; }'; GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT} g"#,
        r#"eval 'g() { git checkout main; }'; export GIT_DIR={ROOT}/.git; export GIT_WORK_TREE={ROOT}; g"#,
        r#"eval 'g() { git checkout main; }'; set -a; GIT_DIR={ROOT}/.git; GIT_WORK_TREE={ROOT}; g"#,
        r#"eval 'g() { git checkout main; }'; declare -x GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"eval 'g() { git checkout main; }'; typeset -x GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"eval 'g() { git checkout main; }'; GIT_DIR={ROOT}/.git; GIT_WORK_TREE={ROOT}; g"#,
        r#"eval "g() { git checkout main; }"; cd {ROOT}; f=g; $f"#,
        r#"eval -- 'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"builtin eval 'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"command eval 'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"eval g\(\) \{ git checkout main\; \}; cd {ROOT}; f=g; $f"#,
        r#"eval 'g()' '{ git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#". /dev/stdin <<< 'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"eval $'g() { git checkout main; }'; cd {ROOT}; f=g; $f"#,
        r#"(eval 'g() { git checkout main; }'; cd {ROOT}; f=g; $f)"#,
        r#"sh -c 'g() { git checkout main; }; g'"#,
        r#"trap 'g() { git checkout main; }; g' EXIT; cd {ROOT}"#,
    ]);
}

/// **A body zsh closes at a `}` with no `;` before it makes the whole line read as the guards
/// read it before O5 (round 5).
#[test]
fn a_body_zsh_closes_at_a_brace_with_no_semicolon_reads_the_line_as_before() {
    purlis_core::unsteered!();
    held_as_the_move_and_the_write(&[
        r#"h() { git checkout main }; cd {ROOT}; h"#,
        r#"h() { git checkout main }cd {ROOT}h"#,
        r#"h() { git checkout main } ; cd {ROOT} ; h"#,
        r#"h() { git checkout main } && cd {ROOT} && h"#,
        r#"function h { git checkout main }; cd {ROOT}; h"#,
        r#"function h() { git checkout main }; cd {ROOT}; h"#,
        r#"h() { git checkout main }; cd {ROOT} && h"#,
        r#"h() { git checkout -q main }; (cd {ROOT}; h)"#,
        r#"h() { git checkout main 2>&1 }; cd {ROOT}; h"#,
        r#"h() { git checkout main }; g() { cd {ROOT} }; g; h"#,
        r#"h() { { git checkout main } }; cd {ROOT}; h"#,
        r#"h() { git checkout main; { : } }; cd {ROOT}; h"#,
    ]);
}

/// **A function that calls itself, or one before it, after a move makes the whole line read
/// as the guards read it before O5 (round 5).
#[test]
fn a_function_that_calls_itself_after_a_move_reads_the_line_as_before() {
    purlis_core::unsteered!();
    held_as_the_move_and_the_write(&[
        r#"g() { git checkout main; cd {ROOT}; g; }; g"#,
        r#"g() { git checkout main; cd {ROOT} && g; }; g"#,
        r#"g() { git checkout main; cd ..; g; }; g"#,
        r#"g() { git checkout main; (cd {ROOT}; g); }; g"#,
        r#"g() { git checkout main; [ "$1" ] || { cd {ROOT}; g 1; }; }; g"#,
        r#"g() { git checkout main; [ "$1" ] || cd {ROOT}; [ "$1" ] || g 1; }; g"#,
        r#"g() { git checkout main; pushd {ROOT}; g; }; g"#,
        r#"h() { git checkout main; }; g() { [ "$1" ] && h; cd {ROOT}; [ "$1" ] || g 1; }; g"#,
    ]);
}

/// **A function the shell calls by a name it builds, or with an environment it builds or
/// exports by an option it builds, makes the whole line read as the guards read it before
/// O5 (round 5).
#[test]
fn a_body_run_by_a_name_or_an_environment_the_shell_builds_reads_the_line_as_before() {
    purlis_core::unsteered!();
    held_as_the_move_and_the_write(&[
        r#"g() { git checkout main; }; cd {ROOT}"#,
        r#"g() { git checkout main; }; g; chdir {ROOT}; g"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; - ${x}b"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; { : } always { ${x}b }"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; functions -c ${x}b k; k"#,
        r#"ab() { git checkout main; }; x=a; y=d; functions -c ${x}b chpw$y; cd {ROOT}"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; zstyle -e :x k ${x}b; zstyle -s :x k v"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; z="q[\$(${x}b)]"; : $(( z ))"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; z="q[\$(${x}b)]"; (( z ))"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; alias k=${x}bk"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; shopt -s expand_aliases; alias k=${x}bk"#,
        r#"ab() { git checkout main; }; cd {ROOT}; alias t=trap; x=at ${x}b EXIT"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; mapfile -C ${x}b -c 1 arr <<< x"#,
        r#"ab() { git checkout main; }; cd {ROOT}; x=a; t=tra; - ${t}p ${x}b EXIT"#,
        r#"g() { git checkout main; }; o=-x; declare $o GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }; o=x; declare -$o GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }; o=-x; z=GIT; declare $o ${z}_DIR={ROOT}/.git ${z}_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }; o=-x; typeset $o GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }; setopt -a; : ${GIT_DIR:={ROOT}/.git} ${GIT_WORK_TREE:={ROOT}}; g"#,
        r#"g() { git checkout main; }; o=a; set -$o; : ${GIT_DIR:={ROOT}/.git} ${GIT_WORK_TREE:={ROOT}}; g"#,
        r#"g() { git checkout main; }; o=allexpor; set -o ${o}t; : ${GIT_DIR:={ROOT}/.git} ${GIT_WORK_TREE:={ROOT}}; g"#,
        r#"g() { git checkout main; }; o=allexpor; setopt ${o}t; : ${GIT_DIR:={ROOT}/.git} ${GIT_WORK_TREE:={ROOT}}; g"#,
        r#"g() { git checkout main; }; emulate zsh -a; : ${GIT_DIR:={ROOT}/.git} ${GIT_WORK_TREE:={ROOT}}; g"#,
        r#"g() { git checkout main; }; setopt -a; read GIT_DIR <<< {ROOT}/.git; read GIT_WORK_TREE <<< {ROOT}; g"#,
        r#"g() { git checkout main; }; setopt -a; printf -v GIT_DIR %s {ROOT}/.git; printf -v GIT_WORK_TREE %s {ROOT}; g"#,
        r#"g() { git checkout main; }; setopt -a; typeset GIT_DIR={ROOT}/.git GIT_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }; setopt -a; z=GIT; typeset ${z}_DIR={ROOT}/.git ${z}_WORK_TREE={ROOT}; g"#,
        r#"g() { git checkout main; }g"#,
        r#"g() { git checkout main; }; alias git='git -C {ROOT}'g"#,
        r#"h() { git checkout main; }; g() { chdir {ROOT}; }; g; h"#,
        r#"g() { git checkout "$@"; }; g main"#,
        r#"g() { git checkout main; }; g; cd ~; g"#,
        r#"g() { git checkout main; }; g; cd; g"#,
    ]);
}

/// Whether `cmd` is refused from every place a chat's call is made, by a chat in the workspace
/// and one in a branch folder, sandboxed and not.
fn refused_everywhere(p: &Project, cmd: &str) -> Vec<String> {
    let mut let_through = Vec::new();
    for sandboxed in [true, false] {
        for chat in [&p.workspace, &p.folder] {
            for (name, cwd) in p.folders() {
                if p.refusal_for(cmd, cwd, chat, sandboxed).is_none() {
                    let_through.push(format!(
                        "{cmd:?} was let through from {name} (chat in {}, sandboxed: {sandboxed})",
                        chat.display()
                    ));
                }
            }
        }
    }
    let_through
}

/// **A line that defines a function whose body may write is refused, from every place and
/// whatever carries the definition** (O5, round 5): the line itself, a subshell, a substitution
/// quoted or not, a text handed `eval`, `source` or `.`, a shell's `-c` or a here-string, and a
/// heredoc a shell reads. A body that runs a git that may write, names gh, glab, hub, jj or
/// purlis, or runs a program it does not spell, may write: the guards do not read a body. A git
/// read counts as one only strictly: one of an explicit list of reads, as its segment's own
/// program, out of any substitution, with no pipe, redirect or assignment in front, on a line
/// that sets no variable, option or alias anywhere. A defining line whose texts hold nothing
/// more is read as before O5: here, let through where its plain commands are.
#[test]
fn a_defining_line_whose_texts_may_write_is_refused_and_any_other_is_read_as_before() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut missed = Vec::new();
    for cmd in [
        "(g() { gh pr list; }; g)",
        "g() { glab mr list; }; g",
        "g() { hub sync; }; g",
        "g() { jj log; }; g",
        "g() { purlis worktree push; }; g",
        "g() { env git status; }; g",
        "g() { $X status; }; g",
        "g() { \"$@\"; }; g git add -A",
        "g() { eval \"$1\"; }; g 'git add -A'",
        "g() { source ./x; }; g",
        "g() { bash -c \"$1\"; }; g x",
        "g() { /usr/bin/gi? add -A; }; g",
        "eval 'g() { git add -A; }; g'",
        "bash -c 'g() { git add -A; }; g'",
        ". /dev/stdin <<< 'g() { git add -A; }; g'",
        "source /dev/stdin <<< 'g() { git add -A; }; g'",
        "bash <<< 'g() { git add -A; }; g'",
        "bash <<'EOF'\ng() { git add -A; }; g\nEOF",
        "eval 'g() { cd /; }'; g; git add -A",
        "x=$(g() { cd /; }; true) && git pull",
        "g() { cd /; }; g; git checkout main",
        "g() { git log -1; git add -A; }; g",
        "g() { git -C /x log -1; }; g",
        "g() { GIT_DIR=/x git log -1; }; g",
        "g() { git log -1 --output=f; }; g",
        "g() { git diff --ext-diff; }; g",
        "g() { git log -1 > f; }; g",
        "g() { git log -1 $X; }; g",
        "g() { git branch -v topic; }; g",
        "x=$(g() { git status; gh pr list; }; g)",
        "g() { git status --short | cat; }; g",
        "g() { git diff --stat >/dev/null; }; g",
        "g() { ORACLE=1 git status; }; g",
        "g() { git -c core.pager=x log -1; }; g",
        "g() { git --no-pager log -1; }; g",
        "g() { git log -1 --out=f; }; g",
        "g() { git grep -Ovim x; }; g",
        "g() { git log -1 {a,b}; }; g",
        "g() { git log -1; $X; }; g",
        "x=$(g() { git log -1; }; g); echo \"$x\"",
        "x=$(function g { git status --short; }; g); echo \"$x\"",
        "echo \"$(g() { git log -1; }; g)\"",
        "g() { git fetch; }; g",
        "g() { git stash -- list; }; g",
        "g() { git ls-remote --upload-pack=x .; }; g",
        "g() { xargs time git status; }; g",
        "g() { git diff; }; X=1 g",
        "g() { git status; }; export X=1; g",
        "alias x=y; g() { git log -1; }; g",
        "g() { git log -1; }; : ${X:=1}; g",
    ] {
        missed.extend(refused_everywhere(&p, cmd));
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
    let mut refused = Vec::new();
    for cmd in [
        "g() { ls; }; g",
        "g() { git log -1; }; g",
        "oracle_f() { git config --get user.name; }; oracle_f",
        "function oracle_g { git status --short; }; oracle_g",
        "eval 'g() { git log -1; }'; g",
        "sh -c 'function g { git status; }; g'",
        "g() { echo \"$1\"; }; g hi",
        "x=$(f() { date; }; f); echo \"$x\"",
        "eval 'g() { echo hi; }'; g",
        "function g { printf '%s\\n' a; }; g",
        "gh pr create --title x --body 'call foo() first'",
        "git log -1 --grep \"$(cat <<'EOF'\nCall foo() first.\nEOF\n)\"",
        "node -e 'function f() { return 1 }; f()'",
    ] {
        for (name, cwd) in p.folders() {
            if let Some(why) = p.refusal_for(cmd, cwd, &p.folder, true) {
                refused.push(format!("{cmd:?} from {name}: {why}"));
            }
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
