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
