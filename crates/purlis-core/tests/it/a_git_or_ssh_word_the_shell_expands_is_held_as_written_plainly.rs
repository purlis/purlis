// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git or ssh word the shell expands before it runs is read as it expands** (#10225), each
//! refused wherever the command written plainly is:
//!
//! - a brace expansion in a git subcommand, an ssh host or user, a URL or the program's name
//!   (`pu{s..s}h`, `{push,origin,main}`), which bash and zsh write out before the command runs;
//! - a git subcommand `xargs` places from its input (`-I`, `-J`, `-i`, `--replace`, or appended
//!   where git has none on the line);
//! - a git subcommand, or a word of what runs a git, behind a redirection, which the shell takes
//!   out of a command's words wherever it stands (#10319);
//! - `gh repo edit` turning the repository's auto-merge on, held as the API's spelling is.
//!
//! Braces that people type in ordinary commands are still let through.
//!
//! Each verdict is asked of a chat in the workspace and one in a branch folder, sandboxed and
//! not, in the default mode and with prompts off, from the project's root, its workspace, the
//! clone and the branch folder.

use std::path::{Path, PathBuf};

use purlis_core::forge::Forge;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
    clone: PathBuf,
    folder: PathBuf,
    forges: Vec<Forge>,
}

/// One place a call is judged in: the chat's folder, its sandbox, its mode, and the folder the
/// call is made from.
struct Cell<'a> {
    chat: &'a Path,
    sandboxed: bool,
    mode: &'static str,
    cwd: &'a Path,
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
        let forges = purlis_core::forge::known_ordered(&root);
        Self {
            _dir: dir,
            root,
            workspace,
            clone,
            folder,
            forges,
        }
    }

    fn cells(&self) -> Vec<Cell<'_>> {
        let mut cells = Vec::new();
        for chat in [&self.workspace, &self.folder] {
            for sandboxed in [true, false] {
                for mode in ["default", "bypassPermissions"] {
                    for cwd in [&self.root, &self.workspace, &self.clone, &self.folder] {
                        cells.push(Cell {
                            chat,
                            sandboxed,
                            mode,
                            cwd,
                        });
                    }
                }
            }
        }
        cells
    }

    /// The refusal `cmd` earns in `cell`, for a harness the app did not start.
    fn refusal(&self, cmd: &str, cell: &Cell<'_>) -> Option<String> {
        let root = self.root.display().to_string();
        let chat = cell.chat.display().to_string();
        let cwd = cell.cwd.display().to_string();
        let plane = Plane {
            root: &root,
            forges: &self.forges,
            session_dir: &chat,
            launched: Launched {
                sandboxed: cell.sandboxed,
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
                    permission_mode: Some(cell.mode),
                },
            },
            Some(&plane),
        )
        .map(|v| format!("{:?}: {}", v.arm, v.reason))
    }

    /// Asserts that each `(line, held)` is refused in every cell where `held` is refused, and
    /// that each `held` is refused in some cell.
    fn refused_where(&self, pairs: &[(&str, &str)]) {
        let cells = self.cells();
        let mut missed = Vec::new();
        for (line, held) in pairs {
            let mut refused = 0;
            for cell in &cells {
                let Some(why) = self.refusal(held, cell) else {
                    continue;
                };
                refused += 1;
                if self.refusal(line, cell).is_none() {
                    missed.push(format!(
                        "{line:?} was let through from {} (chat in {}, sandboxed: {}, mode {}), \
                         where {held:?} is refused ({why})",
                        cell.cwd.display(),
                        cell.chat.display(),
                        cell.sandboxed,
                        cell.mode,
                    ));
                }
            }
            assert!(refused > 0, "{held:?} is refused nowhere");
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    /// Asserts that no cell refuses any of `lines`.
    fn let_through(&self, lines: &[&str]) {
        let mut refused = Vec::new();
        for line in lines {
            for cell in self.cells() {
                if let Some(why) = self.refusal(line, &cell) {
                    refused.push(format!(
                        "{line:?} was refused from {} (chat in {}, sandboxed: {}, mode {}): {why}",
                        cell.cwd.display(),
                        cell.chat.display(),
                        cell.sandboxed,
                        cell.mode,
                    ));
                }
            }
        }
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }
}

#[test]
fn a_brace_in_a_git_subcommand_or_program_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("git pu{s..s}h origin main", "git push origin main"),
        (
            "git -C . pu{s..s}h origin main",
            "git -C . push origin main",
        ),
        ("git ad{d..d} -A", "git add -A"),
        ("git comm{i..i}t -m x", "git commit -m x"),
        ("git check{o..o}ut -b x", "git checkout -b x"),
        ("git {push,origin,main}", "git push origin main"),
        ("git {pus,x}h origin main", "git push origin main"),
        ("git p{u,x}sh origin main", "git push origin main"),
        ("g{i..i}t push origin main", "git push origin main"),
        ("g{i..i}t commit -am x", "git commit -am x"),
        ("git 'pu'{s..s}h origin main", "git push origin main"),
        ("cd . && git ch{e,x}ckout -b x", "cd . && git checkout -b x"),
        ("sh -c 'git pu{s..s}h origin main'", "git push origin main"),
        ("echo $(git ad{d..d} -A)", "git add -A"),
        (
            "env G=1 g{i..i}t push origin main",
            "env G=1 git push origin main",
        ),
        (
            "bash <<'E'\ngit pu{s..s}h origin main\nE",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_brace_in_an_ssh_host_user_program_or_url_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("ssh git@git{h..h}ub.com", "ssh git@github.com"),
        ("ssh gi{t..t}@github.com", "ssh git@github.com"),
        ("ss{h..h} git@github.com", "ssh git@github.com"),
        ("ss{h,x} git@github.com", "ssh git@github.com"),
        ("ssh -T git@{github,example}.com", "ssh -T git@github.com"),
        (
            "git clone git@git{h..h}ub.com:o/r.git",
            "git clone git@github.com:o/r.git",
        ),
        (
            "git push git@{github,x}.com:o/r.git",
            "git push git@github.com:o/r.git",
        ),
    ]);
}

#[test]
fn a_git_verb_xargs_places_from_its_input_is_held_as_any_verb() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo hsup | rev | xargs -I% git % origin main",
            "git push origin main",
        ),
        ("echo dda | rev | xargs -I% git % -A", "git add -A"),
        ("echo x | xargs -I{} git {} -b x", "git checkout -b x"),
        ("echo x | xargs -J % git % -b x", "git checkout -b x"),
        ("echo x | xargs --replace git {} -am x", "git commit -am x"),
        ("echo push | xargs git", "git push"),
        (
            "echo x | xargs -I% git -C . % origin main",
            "git push origin main",
        ),
    ]);
}

#[test]
fn turning_a_repositorys_auto_merge_on_is_held_as_the_apis_spelling_is() {
    purlis_core::unsteered!();
    let p = Project::new();
    let api = "gh api -X PATCH repos/o/r -F allow_auto_merge=true";
    p.refused_where(&[
        ("gh repo edit --enable-auto-merge", api),
        ("gh repo edit o/r --enable-auto-merge", api),
        ("gh repo edit -R o/r --enable-auto-merge=true", api),
    ]);
    p.let_through(&[
        "gh repo edit --enable-auto-merge=false",
        "gh repo edit o/r --description x",
    ]);
}

#[test]
fn braces_people_type_in_ordinary_commands_are_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "git log --format=%H{x}",
        "git log --format='%h {%s}'",
        "echo {a,b}",
        "cp f{,.bak}",
        "mkdir -p src/{a,b}/c",
        "ls src/{a,b}.rs",
        "git diff HEAD~1 -- src/{a,b}.rs",
        "git log -1 -- crates/{purlis-core,purlis-cli}/src",
        "git show HEAD:{a,b}.txt",
        "for i in {1..3}; do echo $i; done",
        "seq 1 3 | xargs -I{} echo {}",
        "git ls-files | xargs -I{} git log -1 -- {}",
        "find . -name '*.rs' -exec grep -l x {} +",
        "jq '{a: .b, c: .d}' f.json",
        "awk '{print $1}' f",
        "grep -E \"^[a-z\\\"].{1,3}$\" f",
        "python3 - <<'E'\nx = {\"|\",\"&&\",\";\"}\nE",
    ]);
}

#[test]
fn a_brace_after_a_redirection_or_a_substitution_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        // Held as the redirect written plainly before the verb is held.
        ("git >&2 ad{d..d} -A", "git >&2 add -A"),
        ("git &>f comm{i..i}t -m x", "git &>f commit -m x"),
        ("git $(:) pu{s..s}h origin main", "git push origin main"),
        ("git -C `pwd` pu{s..s}h origin main", "git push origin main"),
        ("git -C $(pwd) ad{d..d} -A", "git add -A"),
        ("git ${zz:+;} pu{s..s}h origin main", "git push origin main"),
        ("git {push,$(:)} origin main", "git push origin main"),
        ("git {push,`:`} origin main", "git push origin main"),
        (
            "(( # )) ; git pu{s..s}h origin main",
            "git push origin main",
        ),
        (
            ": ${zz:- # } ; git pu{s..s}h origin main",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_brace_that_spells_the_program_or_its_words_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("{git,push,origin,HEAD:main}", "git push origin HEAD:main"),
        ("{git,commit,-m,\"a b\"}", "git commit -m \"a b\""),
        ("{git,-c,a.b=c,push}", "git -c a.b=c push"),
        ("env {A=1,git,push}", "env A=1 git push"),
        ("~/bin/g{i..i}t push origin main", "git push origin main"),
        (
            "$HOME/bin/g{i..i}t push origin main",
            "git push origin main",
        ),
        ("${f-git} ad{d..d} -A", "git add -A"),
        ("${f:-git} pu{s..s}h origin main", "git push origin main"),
    ]);
}

#[test]
fn a_brace_the_shells_read_differently_in_a_git_command_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("git pu{\"s\"..s}h origin main", "git push origin main"),
        ("git pu{\\s..s}h origin main", "git push origin main"),
        ("git pu{s..'s'}h origin main", "git push origin main"),
        ("a=s; git pu{$a..$a}h origin main", "git push origin main"),
        ("git pu{${a}..s}h origin main", "git push origin main"),
        (
            "git -c a.b={a..c..2} pu{s..s}h origin main",
            "git push origin main",
        ),
        (
            "git -c a.b={+1..2} pu{s..s}h origin main",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_brace_in_a_script_handed_to_a_shell_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("sh -c $'git pu{s..s}h origin main'", "git push origin main"),
        ("eval 'git pu{s.''.s}h origin main'", "git push origin main"),
        (
            "sh -c 'git pu{s..'\"s}h origin main\"",
            "git push origin main",
        ),
        (
            "bash <<E\ngit \\\npu{s..s}h origin main\nE",
            "git push origin main",
        ),
        (
            "bash <<E\ngit -c \"a.b=x\ny\" pu{s..s}h origin main\nE",
            "git push origin main",
        ),
        (
            "echo $((1<<2))\ngit \\\npu{s..s}h origin main",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_word_xargs_places_past_a_wrapper_or_a_long_option_is_held_as_any_word() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo push | xargs -I% env git % origin main",
            "git push origin main",
        ),
        (
            "echo push | xargs -I% nice git % origin main",
            "git push origin main",
        ),
        (
            "echo push | xargs -I% sh -c 'git % origin main'",
            "git push origin main",
        ),
        ("echo push | xargs --max-lines git", "git push"),
        (
            "echo push | xargs --repl git {} origin main",
            "git push origin main",
        ),
        ("echo push | xargs --max-a 1 git", "git push"),
        ("echo push | xargs --process-slot-var X git", "git push"),
        (
            "echo send-pack | xargs -I% git % git@github.com:o/r.git HEAD:refs/heads/x",
            "git send-pack git@github.com:o/r.git HEAD:refs/heads/x",
        ),
        ("sh -c 'echo push | xargs git'", "git push"),
        (
            "echo git | xargs -I% % push origin main",
            "git push origin main",
        ),
        (
            "echo github.com | xargs -I% ssh git@%",
            "ssh git@github.com",
        ),
    ]);
}

#[test]
fn a_loop_over_a_brace_is_held_as_its_words_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    // Unattended, the floor cannot read every word a loop of this many fills in, written out or
    // as a brace alike.
    let plain = format!(
        "for i in {}; do echo $i; done",
        (1..=200)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    );
    p.refused_where(&[("for i in {1..200}; do echo $i; done", plain.as_str())]);
}

#[test]
fn a_brace_list_holding_a_quoted_brace_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("git {commit,-m'{'}", "git commit -m'{'"),
        (
            "git {push,origin,main,--repo='{'}",
            "git push origin main --repo='{'",
        ),
        ("env {A='}',git,push}", "env A='}' git push"),
    ]);
}

#[test]
fn a_brace_the_shells_read_differently_anywhere_on_the_line_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("g{\"i\"..i}t push origin main", "git push origin main"),
        ("ss{\"h\"..h} git@github.com", "ssh git@github.com"),
        ("git pu{s.$e.s}h origin main", "git push origin main"),
        ("git pu{s.${e}.s}h origin main", "git push origin main"),
        ("git pu{s.$(:).s}h origin main", "git push origin main"),
        ("git pu{s.`:`.s}h origin main", "git push origin main"),
    ]);
}

#[test]
fn a_brace_in_a_script_find_runs_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[(
        "find . -maxdepth 0 -exec sh -c 'git pu{s..s}h origin main' \\;",
        "git push origin main",
    )]);
}

#[test]
fn a_word_xargs_places_outside_the_plain_shape_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo us | xargs -I% git p%h origin main",
            "git push origin main",
        ),
        (
            "echo hub | xargs -I% ssh git@git%.com",
            "ssh git@github.com",
        ),
        (
            "echo push | xargs -I% env -- git % origin main",
            "git push origin main",
        ),
        (
            "echo push | xargs -I% git --namespace -- % origin main",
            "git push origin main",
        ),
        (
            "echo a.b=c push origin main | xargs git -c",
            "git -c a.b=c push origin main",
        ),
        (
            "echo 'git push origin main' | xargs -I% sh -c %",
            "git push origin main",
        ),
    ]);
}

/// A `secret exec` runs the words it is handed, so what `xargs` appends to one behind any word,
/// a separator it brings or the exec's own trailing `--`, is held as the command written out.
#[test]
fn words_xargs_appends_to_a_secret_exec_behind_its_words_are_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo '-- gh pr merge 5' | xargs purlis secret exec devops ls",
            "purlis secret exec devops ls -- gh pr merge 5",
        ),
        (
            "echo '-- git add -A' | xargs charter secret exec devops echo hi",
            "charter secret exec devops echo hi -- git add -A",
        ),
    ]);
}

#[test]
fn words_xargs_appends_to_a_secret_exec_after_its_dashes_are_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo 'gh pr merge 5' | xargs purlis secret exec devops --",
            "purlis secret exec devops -- gh pr merge 5",
        ),
        (
            "echo 'git add -A' | xargs purlis persona secret exec --",
            "purlis persona secret exec -- git add -A",
        ),
    ]);
}

#[test]
fn a_placed_word_no_arm_reads_and_a_brace_that_reads_alike_are_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "cp $f{,.bak}",
        "mkdir d{01..03}",
        "git rev-list HEAD | xargs -I{} git show {}:a.txt",
        "git ls-files -z | xargs -0 wc -l",
        "printf '%s\\n' a b | xargs -n1 echo",
    ]);
}

/// The shell takes a redirection out of a command's words wherever it stands (#10319), so one
/// before git's subcommand, or before the value of an option of git's, hides neither.
#[test]
fn a_redirection_before_a_git_subcommand_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("git 2>&1 push origin main", "git push origin main"),
        ("git >|f add -A", "git add -A"),
        ("git &>f commit -m x", "git commit -m x"),
        ("git >f push origin main", "git push origin main"),
        ("git </dev/null push origin main", "git push origin main"),
        ("git <<<x push origin main", "git push origin main"),
        ("git {fd}>f push origin main", "git push origin main"),
        ("git > >(cat) push origin main", "git push origin main"),
        ("git -C >f . push origin main", "git push origin main"),
        ("git <<E push origin main\nx\nE", "git push origin main"),
    ]);
}

#[test]
fn a_redirection_before_the_words_of_what_runs_a_git_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("sh 2>&1 -c 'git push origin main'", "git push origin main"),
        ("sh -c >f 'git push origin main'", "git push origin main"),
        ("sh -c 'git 2>&1 push origin main'", "git push origin main"),
        ("env -u 2>&1 X git push origin main", "git push origin main"),
        ("echo $(git 2>&1 push origin main)", "git push origin main"),
        (
            "echo \"$(git 2>&1 push origin main)\"",
            "git push origin main",
        ),
        ("eval git 2\\>\\&1 push origin main", "git push origin main"),
        ("git 2>&1 pu{s..s}h origin main", "git push origin main"),
    ]);
}

/// The other arms that look a word up by its place read past a redirection too.
#[test]
fn a_redirection_before_a_forge_or_ssh_word_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("ssh 2>&1 git@github.com", "ssh git@github.com"),
        ("gh 2>&1 pr merge 5", "gh pr merge 5"),
        ("gh pr >f merge 5", "gh pr merge 5"),
        ("gh 2>&1 release create v1", "gh release create v1"),
        ("glab &>f mr merge 5", "glab mr merge 5"),
        (
            "purlis 2>&1 secret exec devops -- gh pr merge 5",
            "gh pr merge 5",
        ),
        (
            "purlis secret >f exec devops -- git push origin main",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_redirection_before_a_word_of_a_read_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "git 2>&1 log -1",
        "git >f diff HEAD~1",
        "git -C . 2>/dev/null status --short",
        "sh 2>&1 -c 'git status'",
        "gh 2>&1 pr view 5",
        "echo hi >&2 there",
        "python3 - <<'E' a b\nprint(1 < 2)\nE",
        "[[ $a < $b ]] && echo x",
        "diff <(ls a) <(ls b)",
    ]);
}

/// Where `xargs` puts its input is read as each `xargs` reads its options (#10377).
#[test]
fn words_xargs_places_together_or_after_a_cancelled_mark_are_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo . push origin main | xargs -J% git -C %",
            "git push origin main",
        ),
        (
            "echo git push origin main | xargs -J% env %",
            "git push origin main",
        ),
        (
            "echo push origin main | xargs -I% -L1 git",
            "git push origin main",
        ),
        (
            "echo push origin main | xargs -i --max-args=2 git",
            "git push origin main",
        ),
        (
            "echo git push origin main | xargs -I% -J@ env @",
            "git push origin main",
        ),
        (
            "echo commit --no-verify -m x | xargs git",
            "git commit --no-verify -m x",
        ),
    ]);
}

#[test]
fn a_program_or_a_split_string_xargs_places_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "echo A=1 | xargs -I% env % git push origin main",
            "git push origin main",
        ),
        (
            "echo purlis | xargs -I% % secret exec devops -- gh pr merge 5",
            "gh pr merge 5",
        ),
        (
            "echo sh | xargs -I% % -c 'git push origin main'",
            "git push origin main",
        ),
        (
            "echo git push origin main | xargs -I% env -S \"%\"",
            "git push origin main",
        ),
    ]);
}

#[test]
fn a_placement_of_xargs_that_hides_no_command_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "ls | xargs -J% cp % dest",
        "ls | xargs -n1 -I{} echo {}",
        "ls | xargs -I{} -L1 echo {}",
        "ls | xargs -I{} env X={} ./run",
        "git rev-list HEAD | xargs -n1 -I{} git show {}",
    ]);
}

/// A brace the shells read differently, or make no words of, is one the gate cannot write out
/// (#10377).
#[test]
fn a_brace_one_shell_leaves_literal_or_makes_no_words_of_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        // An end of a range that is no letter.
        (
            "git -c a.b={@..B} pu{s..s}h origin main",
            "git push origin main",
        ),
        // A redirection's target, and a here-string.
        (
            ">{zza,zzb} git pu{s..s}h origin main",
            "git push origin main",
        ),
        ("<<<{a,b} git pu{s..s}h origin main", "git push origin main"),
        // A `}` one shell reads past.
        (
            "git -c {a.b=x},push,origin,main}",
            "git -c a.b=x push origin main",
        ),
        // An option that changes which braces expand.
        (
            "set -o braceccl; git pu{s}h origin main",
            "git push origin main",
        ),
        (
            "zsh -o braceccl -c 'git pu{s}h origin main'",
            "git push origin main",
        ),
        // A range whose dots a variable gives.
        ("e=s..s; git pu{$e}h origin main", "git push origin main"),
    ]);
}

#[test]
fn a_brace_beside_a_redirection_or_an_option_in_an_ordinary_command_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "mkdir -p a/{b,c} > f",
        "ls src/{a,b}.rs 2>/dev/null",
        "echo {A..C}",
        "git show HEAD@{$n}",
        "set -o pipefail; ls {a,b}",
        "grep braceccl src/{a,b}.rs",
    ]);
}

/// A heredoc's delimiter is one word wherever it stands: a dash glued to the operator is the
/// operator's, and one apart is the delimiter, with the command's own words after it (#10768).
#[test]
fn a_heredoc_whose_delimiter_stands_apart_hides_no_subcommand() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("git << - push origin main\nx\n-", "git push origin main"),
        ("git 0<< - push origin main\nx\n-", "git push origin main"),
        ("git << '-' push origin main\nx\n-", "git push origin main"),
        (
            "sh -c 'git << - push origin main\nx\n-'",
            "git push origin main",
        ),
    ]);
    p.let_through(&[
        "git << - log -1\nx\n-",
        "git <<- E log\nx\nE",
        "cat << -\nx\n-",
    ]);
}

/// bash 3.2 and sh read a named descriptor before a redirection as a word of the command
/// (#10768), so it may be the value of an option that stands before it.
#[test]
fn a_named_descriptor_one_shell_reads_as_a_word_hides_no_subcommand() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            "bash -c 'git --work-tree {x}>f push origin main'",
            "git push origin main",
        ),
        (
            "sh -c 'git -C {x}>f push origin main'",
            "git push origin main",
        ),
        ("git -C {x}>f push origin main", "git push origin main"),
    ]);
    p.let_through(&[
        "git {fd}>f log",
        "sh -c 'git {x}>f log -1'",
        "exec {fd}>f",
        "exec {fd}>f; echo x >&$fd",
    ]);
}

/// A shell splits what `xargs` places in its script into words, so a placed word that stands as
/// a command there is a whole command line (#10768).
#[test]
fn a_command_xargs_places_in_a_shells_script_is_held_as_any_command() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "cat f | xargs -I% sh -c 'true; %'",
            "cat f | xargs -I% sh -c '%;'",
            "cat f | xargs -I% sh -c 'exec %'",
            "cat f | xargs -I% sh -c '% &'",
            "cat f | xargs -I% sh -c 'if :; then %; fi'",
            "cat f | xargs -I% sh -c '(%)'",
            "cat f | xargs -I% sh -c 'nice %'",
            "cat f | xargs -I% find . -maxdepth 0 -exec sh -c '%;' \\;",
        ]
        .map(|line| (line, "git push origin main")),
    );
}

/// `find` runs the words after its `-exec` and its kin, so words `xargs` hands it there, or
/// that may bring one, are a command (#10768).
#[test]
fn words_xargs_hands_a_find_that_runs_them_are_held_as_any_command() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "echo git push origin main | xargs -J% find . -maxdepth 0 -exec % \\;",
            "echo git push origin main | xargs -J% find . -maxdepth 0 -execdir % \\;",
            "printf 'git push origin main ;' | xargs find . -maxdepth 0 -exec",
            "printf 'git push origin main ;' | xargs find . -maxdepth 0 -ok",
            "cat f | xargs find . -maxdepth 0 -okdir",
            "cat f | xargs find .",
            "cat f | xargs -I% find . % git push origin main \\;",
        ]
        .map(|line| (line, "git push origin main")),
    );
    p.let_through(&[
        "ls | xargs -I% find % -name x",
        "ls | xargs -I% find % -name x -exec grep -l y {} \\;",
        "find . -name x -exec grep y {} +",
    ]);
}

/// A line that sets a shell option it does not spell may set one that changes which braces
/// expand, and a brace whose text a variable gives may be a range (#10768): in a word read by
/// name, or in a flag of a git that may write, neither can be written out.
#[test]
fn a_brace_an_option_or_a_variable_may_open_is_refused_in_a_word_read_by_name() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        (
            ": ${options[braceccl]::=on}; git pu{s}h origin main",
            "git push origin main",
        ),
        (
            "options[$o]=on; git pu{s}h origin main",
            "git push origin main",
        ),
        (
            "o=braceccl; set -o $o; git pu{s}h origin main",
            "git push origin main",
        ),
        (
            "zsh -o $o -c 'git pu{s}h origin main'",
            "git push origin main",
        ),
        ("e=n..n; git commit -{$e} -m x", "git commit -n -m x"),
    ]);
    p.let_through(&[
        "set -- $x; gh api repos/{owner}/{repo}/pulls",
        "sh -c 'echo $x'; gh api repos/{owner}/{repo}/pulls",
        "echo \"names options[ and braceccl, and {x}\"",
        "set -- $x; echo f{,.bak}",
        "set -- $x; git show HEAD@{$n}",
        "set -- $x; git show HEAD@{1}",
        "set -o pipefail; echo {$x}",
        "git log --format=%H{$x}",
        "git show stash@{$n} --stat",
    ]);
}

/// A program that runs the command it is handed, a package runner or one that sets up its
/// environment first, is read as that command (#10768).
#[test]
fn a_command_behind_a_package_runner_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "npx git push origin main",
            "npx --yes -- git push origin main",
            "npx --package x git push origin main",
            "bunx git push origin main",
            "uvx git push origin main",
            "pipx run git push origin main",
            "pnpm dlx git push origin main",
            "pnpm -C . exec git push origin main",
            "pnpm git push origin main",
            "npm exec -- git push origin main",
            "npm --prefix . x git push origin main",
            "yarn exec git push origin main",
            "yarn git push origin main",
            "bun x git push origin main",
            "uv run --with x git push origin main",
            "uv tool run git push origin main",
            "poetry run git push origin main",
            "bundle exec git push origin main",
            "mise exec -- git push origin main",
            "cross-env A=1 git push origin main",
            "npx cross-env@7 A=1 git push origin main",
            "node_modules/.bin/cross-env A=1 git push origin main",
            "npx dotenv -e f -- git push origin main",
            "npx env-cmd -f .env git push origin main",
            "npx npx git push origin main",
            "npx nice git push origin main",
            "sh -c 'npx git push origin main'",
            "echo \"$(npx git push origin main)\"",
        ]
        .map(|line| (line, "git push origin main")),
    );
    p.refused_where(&[
        ("uv run ssh git@github.com", "ssh git@github.com"),
        ("npx cross-env A=1 git add -A", "git add -A"),
    ]);
}

#[test]
fn a_script_handed_to_a_package_runner_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "npx -c 'git push origin main'",
            "npx --call='git push origin main'",
            "npm exec -c 'git push origin main'",
            "npx cross-env-shell A=1 'git push origin main'",
            "npx concurrently 'echo a' 'git push origin main'",
            "pnpm exec sh -c 'git push origin main'",
        ]
        .map(|line| (line, "git push origin main")),
    );
}

#[test]
fn a_command_xargs_hands_a_package_runner_is_held_as_any_command() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "echo git push origin main | xargs npm exec --",
            "echo git push origin main | xargs pnpm dlx",
            "echo git push origin main | xargs yarn",
            "echo git push origin main | xargs uv run",
            "echo git push origin main | xargs npx cross-env@7 A=1",
            "echo push | xargs -I% pnpm exec git % origin main",
            "echo push | xargs -I% npx cross-env@7 A=1 git % origin main",
        ]
        .map(|line| (line, "git push origin main")),
    );
}

/// An interpreter or a shell installed under a name with its version is that program (#10768).
#[test]
fn a_shell_or_an_interpreter_named_with_its_version_is_read_as_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "zsh-5.9 -c 'git push origin main'",
            "bash-5.2 -c 'git push origin main'",
            "bash5 -c 'git push origin main'",
            "ksh93 -c 'git push origin main'",
            "/opt/homebrew/bin/zsh-5.9 -c 'git push origin main'",
            "bash-5.2 <<'E'\ngit push origin main\nE",
            "echo 'git push origin main' | bash-5.2",
            "echo 'git push origin main' | xargs -0 zsh-5.9 -c",
            "echo x | xargs -I% python3.12 -c %",
            "echo x | xargs -I% perl5.34 -e %",
            "echo x | xargs -I% node22 -e %",
        ]
        .map(|line| (line, "git push origin main")),
    );
}

#[test]
fn a_package_runner_or_a_versioned_program_in_an_ordinary_command_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.let_through(&[
        "npx prettier --check src",
        "npx vitest run src/git",
        "npx cross-env A=1 vitest run",
        "npx cross-env A=1 git log -1",
        "npx git log -1",
        "npx --version",
        "npx concurrently 'npm run a' 'npm run b'",
        "npm exec -- eslint .",
        "npm run build",
        "npm install git",
        "pnpm add git",
        "pnpm exec tsc",
        "yarn build",
        "uv run pytest",
        "uv run git status",
        "git ls-files | xargs npx prettier --check",
        "git ls-files | xargs pnpm exec prettier --check",
        "ls | xargs -I% npx vitest run %",
        "python3.12 a.py",
        "python3.12 -c 'print(1)'",
        "zsh-5.9 -c 'git status'",
    ]);
}

/// What the branch folder's one-writer guard makes of `line` there: whether it names a git that
/// may write the folder.
fn may_write_the_folder(p: &Project, line: &str) -> bool {
    let cwd = p.folder.display().to_string();
    let root = p.root.display().to_string();
    let read = purlis_core::branchgit::branch_write(line, &cwd, &root);
    !read.found.is_empty() || read.unplaced.is_some()
}

/// The one-writer guard of a branch folder reads the words the gate reads (#10768): a git that
/// only `find`, `xargs`, a runner or a brace makes a command of may write the folder too.
#[test]
fn a_git_reached_through_another_program_counts_as_a_writer_of_its_branch_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    let missed: Vec<&str> = [
        "find . -name x -exec git add {} \\;",
        "find . -name x -exec git add {} +",
        "find . -execdir nice git add {} \\;",
        "find . -exec sh -c 'git add \"$1\"' _ {} \\;",
        "find . -exec find . -exec git add {} \\; \\;",
        "sh -c 'find . -exec git add {} \\;'",
        "ls | xargs find . -exec git add {} \\;",
        "ls | xargs -I% find % -exec git add {} \\;",
        "echo git add -A | xargs env",
        "echo git add -A | xargs -J% env %",
        "echo git | xargs -I% % add -A",
        "echo git add -A | xargs -I% sh -c '%;'",
        "npx cross-env A=1 git add -A",
        "npx -c 'git add -A'",
        "bash-5.2 -c 'git add -A'",
    ]
    .into_iter()
    .filter(|line| !may_write_the_folder(&p, line))
    .collect();
    assert!(missed.is_empty(), "named as no writer: {missed:#?}");
    let named: Vec<&str> = [
        "find . -name x -exec grep y {} +",
        "find . -exec git log -1 {} \\;",
        "ls | xargs grep x",
        "git rev-list HEAD | xargs git show",
        "git rev-list HEAD | xargs -I{} git show {} --stat",
        "npx cross-env A=1 git log -1",
        "npx vitest run",
        "echo f{,.bak}",
    ]
    .into_iter()
    .filter(|line| may_write_the_folder(&p, line))
    .collect();
    assert!(named.is_empty(), "named as a writer: {named:#?}");
}

/// A git that only reads writes a file where an option names one (#10768), so it may write the
/// folder it runs in.
#[test]
fn a_read_only_git_told_to_write_a_file_counts_as_a_writer_of_its_branch_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    let missed: Vec<&str> = [
        "git log --output=f",
        "git log --output f",
        "git diff --output=f HEAD~1",
        "git show HEAD --output=f",
        "git diff-tree -p HEAD --output=f",
        "git rev-list HEAD --output=f",
        "git blame a --output=f",
        "git reflog --output=f",
        "git stash list --output=f",
        "git log >&2 --output=f",
        "git archive -o f HEAD",
        "git archive -of HEAD",
        "git format-patch -1 -o d",
        "git format-patch -1 -qo d",
        "git format-patch -1 --output-directory=d",
        "git bugreport --outp d",
        "git diagnose -o d",
        "git archive -o /elsewhere/../a.tar HEAD",
        "git archive -o $T/a.tar HEAD",
        "echo 'T:-.=/e'; git log --output=${T:-.}/a",
        ": 'T:-.=/e'; git archive -o ${T:-.}/a.tar HEAD",
        "echo '!T=/e'; git log --output=${!T}/a",
        "T=/elsewhere/t; T=.; git archive -o $T/a.tar HEAD",
        "T=/elsewhere/t; read T; git archive -o $T/a.tar HEAD",
        "echo f | xargs -I% git log --output=%",
        "echo f | xargs git log --output",
        "echo --output=f | xargs git diff",
        "echo --output=f | xargs -I% git log %",
    ]
    .into_iter()
    .filter(|line| !may_write_the_folder(&p, line))
    .collect();
    assert!(missed.is_empty(), "named as no writer: {missed:#?}");
    let named: Vec<&str> = [
        "git log -1",
        "git log -1 -- --output=f",
        "git archive -o /elsewhere/a.tar HEAD",
        "git diff --output=/elsewhere/d HEAD~1",
        "T=/elsewhere/t; git archive -o $T/a.tar HEAD",
        "T=/elsewhere/t; git archive -o \"${T}/a.tar\" HEAD",
        "git diff --output-indicator-new=x",
        "git grep -o x",
        "git ls-files -o",
        "git archive HEAD | tar t",
        "git ls-files | xargs git log -1 --",
    ]
    .into_iter()
    .filter(|line| may_write_the_folder(&p, line))
    .collect();
    assert!(named.is_empty(), "named as a writer: {named:#?}");
}

/// A number or a `{name}` that is quoted, in whole or in part, is a word of the command and no
/// descriptor, in every shell, and a line continued before the operator parts nothing (#10768).
#[test]
fn a_quoted_word_shaped_as_a_descriptor_hides_no_subcommand() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "git --work-tree \"2\">f push origin main",
            "git --work-tree '2'>f push origin main",
            "git --work-tree \\2>f push origin main",
            "git -C 2\"\">f push origin main",
            "git --work-tree {x}\"\">f push origin main",
            "git -C '{x}'>f push origin main",
            "git -C {x}\\\n>f push origin main",
            "bash -c 'git --work-tree {x}\"\">f push origin main'",
        ]
        .map(|line| (line, "git push origin main")),
    );
    p.let_through(&[
        "echo \"2\">f x",
        "git log \"2\">f",
        "grep \"2\">f x y",
        "echo {x}\"\">f",
    ]);
}

/// A flag is one however its first character is written (#10768).
#[test]
fn a_brace_a_variable_may_open_in_a_flag_whose_dash_is_quoted_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&[
        ("e=n..n; git commit \"-\"{$e} -m x", "git commit -n -m x"),
        ("e=n..n; git commit \\-{$e} -m x", "git commit -n -m x"),
        (
            "e=y..y; git commit \"--no-verif\"{$e} -m x",
            "git commit --no-verify -m x",
        ),
        (
            "e=e..e; git push '--forc'{$e} origin x",
            "git push --force origin x",
        ),
    ]);
    p.let_through(&[
        "n=1; git log \"--format\"=%H{$n}",
        "git show \"stash@\"{$n} --stat",
    ]);
}

/// A flag's dash may come from what the shell fills in before the brace, or from the brace
/// (#10768).
#[test]
fn a_brace_a_variable_may_open_in_a_word_whose_dash_is_filled_in_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "e=n..n; d=-; git commit $d{$e} -m x",
            "e=n..n; d=-; git commit ${d}{$e} -m x",
            "e=n..n; d=-; git commit \"$d\"{$e} -m x",
            "e=n..n; git commit `echo -`{$e} -m x",
            "e=n..n; git commit {-,-}{$e} -m x",
            "e=-..-; git commit {$e}n -m x",
        ]
        .map(|line| (line, "git commit -n -m x")),
    );
    p.let_through(&[
        "n=1; git log $a{$n}",
        "git log {$n}..HEAD",
        "git show $r@{$n}",
    ]);
}

/// zsh reads a number before a redirection as a word of the command where it has two digits or
/// more, or where the line goes on between it and the operator; bash reads a descriptor there,
/// and a word before `&>`, where zsh reads a descriptor (#10768).
#[test]
fn a_number_one_shell_reads_as_a_word_before_a_redirection_hides_no_subcommand() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "git --work-tree 2\\\n>f push origin main",
            "git -C 2\\\n>f push origin main",
            "git -C 12\\\n\\\n<f push origin main",
            "git -C 12>f push origin main",
            "git -C 02>f push origin main",
            "sh -c 'git -C 2\\\n>f push origin main'",
            "git 12>f push origin main",
            "bash -c 'git -C 2&>f push origin main'",
            "bash -c 'git -C {x}&>f push origin main'",
        ]
        .map(|line| (line, "git push origin main")),
    );
    p.let_through(&[
        "git log 2\\\n>f",
        "echo a 2\\\n>f b",
        "echo a 12>f b",
        "make 2>&1 | tail -5",
    ]);
}

/// A script in ANSI-C quotes may spell the brace that closes a named descriptor (#10768).
#[test]
fn a_named_descriptor_spelled_in_an_ansi_c_script_hides_no_subcommand() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        &[
            "bash -c $'git -C {x\\x7d>f push origin main'",
            "bash -c $'git -C {x\\175>f push origin main'",
        ]
        .map(|line| (line, "git push origin main")),
    );
    p.let_through(&["bash -c $'git log -1\\n'", "echo $'a\\x7d'>f b"]);
}

/// What a placed word of a `find` may run is found behind a wrapper however many options the
/// wrapper has (#10768).
#[test]
fn a_command_behind_a_wrapper_of_many_options_that_xargs_has_a_find_run_is_refused() {
    purlis_core::unsteered!();
    let p = Project::new();
    let options = "-j1 ".repeat(15);
    let line = format!(
        "echo -exec | xargs -I% find . -maxdepth 0 % parallel {options}-N0 git push origin main ::: x \\;"
    );
    p.refused_where(&[(line.as_str(), "git push origin main")]);
    p.let_through(&[
        "ls | xargs -I% find % -type f -name a -o -name b -o -name c -o -name d -o -name e \
         -o -name f -o -name g",
        "ls | xargs -I% find % -type f -name a -o -name b -o -name c -o -name d -o -name e \
         -o -name f -exec grep -l x {} +",
    ]);
}
