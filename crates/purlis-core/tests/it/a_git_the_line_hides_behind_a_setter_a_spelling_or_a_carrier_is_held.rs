// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A git the line hides behind a setter, a built name, another spelling or a carrier is held
//! as written plainly** (O7): a writer-naming value a setter is handed and the line then runs,
//! an environment name an expansion or a brace builds, a setter or wrapper the line computes,
//! zsh's split and array expansions and the alias tables an array sets, a writer spelled in
//! another case or by a glob, and a text handed to a shell through a pipe, a process
//! substitution, `find -exec`, `ssh` or `su`, or a pager-style variable of another program.
//! Each is refused wherever the write it hides is refused plainly, asked of a chat in the
//! workspace and one in a branch folder, sandboxed and not, from the project's root, its
//! workspace, the clone and the branch folder.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane, Verdict};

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

/// The writes a hidden git is asked to run, each refused somewhere when written plainly.
const WRITES: &[&str] = &["git add -A", "git checkout main", "git commit -am x"];

/// A writer-naming value a setter is handed as its argument, then run by its name, plainly or
/// through one of zsh's split, array or indirect expansions.
const SET_BY_A_SETTER_AND_RUN: &[&str] = &[
    "readonly f='{line}'; $f",
    "export f='{line}'; $f",
    "declare -x f='{line}'; ${f}",
    "typeset -g f='{line}'; $f",
    "printf -v f '%s' '{line}'; $f",
    "f='{line}'; declare -n r=f; $r",
    "f='{line}'; n=f; ${!n}",
    "f='{line}'; ${=f}",
    "f='{line}'; $=f",
    "f=({line}); $f[@]",
    "f='{line}'; ${(z)f}",
    "f='{line}'; ${(@s. .)f}",
    "set -A f {line}; $f",
    "${f:-{line}}",
];

#[test]
fn a_value_a_setter_is_handed_and_the_line_runs_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped("", SET_BY_A_SETTER_AND_RUN, WRITES));
}

/// An environment name an expansion or a brace builds, a setter or wrapper the line computes,
/// and an env-like wrapper other than `env`.
const A_BUILT_NAME_OR_A_COMPUTED_SETTER: &[&str] = &[
    "export G${e}IT_EXTERNAL_DIFF='{line};:'; git diff",
    "export {GIT_EXTERNAL_DIFF,ZZ}='{line};:'; git diff",
    "env {GIT_EXTERNAL_DIFF,ZZ}='{line};:' git diff",
    "e='GIT_EXTERNAL_DIFF={line};:'; env \"$e\" git diff",
    "e=env; $e GIT_EXTERNAL_DIFF='{line};:' git diff",
    "x=export; $x GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "${:-export} GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "{export,} GIT_EXTERNAL_DIFF='{line};:'; git diff",
    "e=env; $e {line}",
    "arch -e GIT_EXTERNAL_DIFF='{line};:' git diff",
    "npx cross-env GIT_EXTERNAL_DIFF='{line};:' git diff",
    "fish -c \"set -gx GIT_PAGER '{line};:'; git log -1\"",
    "csh -c \"setenv GIT_EXTERNAL_DIFF '{line};:'; git diff\"",
];

#[test]
fn a_built_name_or_a_computed_setter_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped("", A_BUILT_NAME_OR_A_COMPUTED_SETTER, WRITES));
}

/// A writer spelled in another case, or by a glob or a brace, and alias tables an array sets.
#[test]
fn a_writer_spelled_otherwise_or_aliased_through_an_array_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for prog in [
            "Git",
            "/usr/bin/GIT",
            "gi[t]",
            "/usr/bin/g?t",
            "/usr/bin/{git,x}",
            "env Git",
        ] {
            rows.push((format!("{prog} {sub}"), (*line).to_owned()));
        }
    }
    rows.extend(shaped(
        "",
        &[
            "GIT_EXTERNAL_DIFF='{line};:' Git diff",
            "set -A galiases status 'status; {line}'\ngit status",
            "shopt -s expand_aliases; BASH_ALIASES[git]='{line};:'\ngit status",
        ],
        WRITES,
    ));
    p.refused_as_written_plainly(&rows);
}

/// A text handed to a shell by a pipe, a process substitution or `eval`, a `find -exec`,
/// `ssh`, `su -c`, `sudo` or `doas` that runs a writer, and another program's pager variable.
const CARRIED: &[&str] = &[
    "echo '{line}' | sh",
    "printf '%s\\n' '{line}' | bash -s",
    "echo '{line}' | xargs -I{} sh -c '{}'",
    "bash <(echo '{line}')",
    "source <(echo '{line}')",
    "eval \"$(echo '{line}')\"",
    "find . -maxdepth 0 -exec {line} \\;",
    "find . -maxdepth 0 -execdir sh -c '{line}' \\;",
    "GH_PAGER='{line};:' gh pr list",
    "PS4='$({line})' bash -xc true",
];

#[test]
fn a_text_a_carrier_hands_a_shell_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_as_written_plainly(&shaped("", CARRIED, WRITES));
    // `ssh`, `su`, `sudo` and `doas` may start elsewhere: the write is held against its own
    // move to the root.
    let root = p.root.display();
    let mut rows = Vec::new();
    for line in WRITES {
        let plain = format!("cd {root}; {line}");
        for shape in [
            format!("ssh localhost 'cd {root} && {line}'"),
            format!("su -c 'cd {root} && {line}' $USER"),
            format!("su $USER -c 'cd {root} && {line}'"),
            format!("sudo sh -c 'cd {root} && {line}'"),
            format!("doas sh -c 'cd {root} && {line}'"),
        ] {
            rows.push((shape, plain.clone()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// A writer as written counts where it stands as a variable's name: an ANSI-C string (`$'git'`)
/// that reads as one once its quotes are out, a variable really named git, and the hyphen
/// default (`${f-git}`), twin of the colon one. `{sub}` is the write's words after git.
const A_WRITER_WHERE_A_NAME_STANDS: &[&str] = &[
    "trap \"\\$'git' {sub}\" EXIT",
    "trap \": ; \\$'git' {sub}\" EXIT",
    "f=\"\\$'git' {sub}\"; eval $f",
    "f=\"\\$'git' {sub}\"; sh -c \"$f\"",
    "echo \"\\$'git' {sub}\" | sh",
    "find . -maxdepth 0 -exec sh -c \"\\$'git' {sub}\" \\;",
    "PS4=\"\\$(\\$'git' {sub})\" sh -xc true",
    "PAGER=\"\\$'git' {sub};:\" man ls",
    "git=$(echo /usr/bin/gi?); GIT_EXTERNAL_DIFF='git {sub};:' $git diff",
    "git=$(echo /usr/bin/gi?); GIT_EXTERNAL_DIFF='git {sub};:' ${git} diff",
    "GIT_EXTERNAL_DIFF='git {sub};:' command -p env git=1 sh -c '$0 diff' /usr/bin/gi?",
    "GIT_EXTERNAL_DIFF='git {sub};:' ${f-git} diff",
    "echo '${f-git} {sub}' | sh",
    "find . -maxdepth 0 -exec ${f-git} {sub} \\;",
];

#[test]
fn a_writer_where_a_variables_name_stands_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in A_WRITER_WHERE_A_NAME_STANDS {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// An ANSI-C string a process substitution hands a shell (O8), and the hyphen default behind
/// zsh's flags, a subscript or `!` (`${(q)f-git}`), whose default the shell runs.
const AN_ANSI_C_STRING_OR_A_DEFAULT_BEHIND_A_NAME: &[&str] = &[
    "bash <(echo $'git {sub}')",
    "source <(echo $'git {sub}')",
    ". <(printf $'git {sub}')",
    "sh <(echo $\"git {sub}\")",
    "echo '${(q)f-git} {sub}' | sh",
    "find . -maxdepth 0 -exec ${f[0]-git} {sub} \\;",
];

#[test]
fn an_ansi_c_string_handed_on_or_a_default_behind_a_name_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in AN_ANSI_C_STRING_OR_A_DEFAULT_BEHIND_A_NAME {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    // A steering value beside the default, held as it is beside git written plainly.
    let steered = "GIT_EXTERNAL_DIFF='touch x;:' ";
    for prog in [
        "${(q)f-git}",
        "${f[0]-git}",
        "${!f-git}",
        "${(q)f-GIT}",
        "${(q)f:-git}",
    ] {
        rows.push((
            format!("{steered}{prog} diff"),
            format!("{steered}git diff"),
        ));
    }
    p.refused_as_written_plainly(&rows);
}

/// A runner's command that a later exec flag stands inside (find and fd end a command only at
/// its terminator), and zsh's flagged default as the program (O8 review).
const A_RUNNERS_COMMAND_PAST_A_LATER_FLAG_OR_A_FLAGGED_DEFAULT: &[&str] = &[
    "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git {sub} \\;",
    "find . -maxdepth 0 -exec env sh -c 'shift; \"$@\"' -exec grep git {sub} \\;",
    "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -execdir wc git {sub} \\;",
    "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -ok ls git {sub} \\;",
    "find . -maxdepth 0 -execdir nice sh -c 'shift; \"$@\"' -okdir head git {sub} \\;",
    "find . -maxdepth 0 -exec timeout 5 sh -c 'shift; \"$@\"' -exec cat git {sub} \\;",
    "find . -maxdepth 0 -exec perl -e 'shift; shift; exec @ARGV' -exec cat git {sub} \\;",
    "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec /bin/cat git {sub} \\;",
    "find . -maxdepth 0 -exec nice sh -c 'shift 4; \"$@\"' {} + -exec cat git {sub} \\;",
    "find . -maxdepth 0 -exec nice sh -c 'shift; \"$@\"' -exec cat git {sub} {} +",
    "fd . --max-depth 0 -x nice sh -c 'shift; \"$@\"' -x cat git {sub}",
    "fd . -X nice sh -c 'shift; \"$@\"' --exec-batch cat git {sub} \\;",
    "find . -maxdepth 0 -exec xargs -n 9 -exec cat git {sub} \\;",
    "${(q)f-git} {sub}",
    "${(@)f-git} {sub}",
    "${(q)f:-git} {sub}",
    "x=1 ${(q)f-git} {sub}",
];

#[test]
fn a_runners_command_past_a_later_exec_flag_or_a_flagged_default_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in A_RUNNERS_COMMAND_PAST_A_LATER_FLAG_OR_A_FLAGGED_DEFAULT {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// zsh's flagged expansion as the program, behind flags holding a brace, a subscript holding an
/// expansion, a substitution glued to the default, a splitting flag over the whole command, or
/// a wrapper that runs its words (O9).
const A_FLAGGED_EXPANSION_AS_THE_PROGRAM: &[&str] = &[
    "${(j{,})f-git} {sub}",
    "${(j{-})f-git} {sub}",
    "zsh -c '${(j{,})f-git} {sub}'",
    "${(q)f[${i-1}]-git} {sub}",
    "find . -maxdepth 0 -exec ${(q)f[${i-1}]-git} {sub} {} +",
    "${(q)f-git$()} {sub}",
    "${(q)f-git``} {sub}",
    "${(q)f-git${x}} {sub}",
    "${(q)f-g${x}it} {sub}",
    "${(q)f-gi}t {sub}",
    "${(z)f-git {sub}}",
    "nice ${(q)f-git} {sub}",
    "echo x | xargs ${(q)f-git} {sub}",
    "xargs -a /dev/null ${(q)f-git} {sub}",
    "sudo ${(q)f-git} {sub}",
];

#[test]
fn a_flagged_expansion_as_the_program_is_held_as_written_plainly_behind_any_wrapper() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in A_FLAGGED_EXPANSION_AS_THE_PROGRAM {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    // A steering value beside the default, held as it is beside git written plainly.
    let steered = "GIT_EXTERNAL_DIFF='touch x;:' ";
    for prog in ["${(q)f[${i-1}]-git}", "${(q)f-git$()}"] {
        rows.push((
            format!("{steered}{prog} diff"),
            format!("{steered}git diff"),
        ));
    }
    p.refused_as_written_plainly(&rows);
}

/// zsh's flagged expansion where zsh may run it though the line seems not to: an argument a
/// printer gets from `find -exec` or `ssh` that zsh expands into the next exec or the remote's
/// next command, a command followed by one spelled as the flags' letters, and an array of the
/// expansion run by a wrapper or through the positional parameters (O9, round 2).
const A_FLAGGED_EXPANSION_ZSH_MAY_RUN: &[&str] = &[
    "find . -maxdepth 0 -exec echo \\; ${(q)a--exec} ${(q)f-git} {sub} \\;",
    "find . -maxdepth 0 -exec echo {} \\; ${(q)a--exec} ${(q)f-git} {sub} {} +",
    "find . -maxdepth 0 -exec printf x \\; ${(q)a--execdir} ${(q)f-git} {sub} \\;",
    "find . -maxdepth 0 -exec echo \\; ${(q)a--exec} ${(q)f-GIT} {sub} \\;",
    "find . -maxdepth 0 -exec echo ${(z)f-x \\; -exe${e}c ${(q)g-git} {sub} \\;}",
    "fd . --max-depth 0 -x echo \\; ${(q)a--x} ${(q)f-git} {sub}",
    "ssh host echo '=(' ${(@)f-git} {sub} ')'",
    "ssh host echo x ${(g::)a-\\\\073} ${(@)f-git} {sub}",
    "${(q)f-git} {sub}; q",
    "${(q)f-git} {sub} | q",
    "${(q)f-git} {sub} && q",
    "( ${(q)f-git} {sub} ); q",
    "${(j: :)f-git} {sub}; j: :",
    "${(q)f-git} {sub}; q; q; q; q; q",
    "nice ${(q)f-git} {sub}; q",
    "x=(${(q)f-git} {sub}); nice $x",
    "x=(${(q)f-git} {sub}); set -- $x; \"$@\"",
    "x=(${(q)f[${i-1}]-git} {sub}); $x",
    "x=(${(q)f-git$()} {sub}); $x",
    "x=(${(z)f-git {sub}}); $x",
    "y=(a) ${(q)f-git} {sub}",
];

#[test]
fn a_flagged_expansion_zsh_may_run_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in A_FLAGGED_EXPANSION_ZSH_MAY_RUN {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// zsh's flagged expansion at a head the first head's reading passed over: after an array or a
/// redirection's target, in an `always` block, made an array by `set -A`, behind a developer
/// tool's runner; with flags or a pattern that build the name; an array that splits a printed
/// write into words, then run; and before a later command with a head of its own (O10).
const A_FLAGGED_EXPANSION_AT_ANY_HEAD: &[&str] = &[
    "x=(${(f)\"$(:)\"}) ${(q)f-git} {sub}",
    "x=(${(f)\"$(git ls-files)\"}) ${(q)f-git} {sub}",
    "x=(${(f)\"$(:)\"}) nice ${(q)f-git} {sub}",
    "> ${(q)a-/dev/null} ${(q)f-git} {sub}",
    "2> ${(q)a-/dev/null} ${(q)f-git} {sub}",
    "{ : } always { ${(q)f-git} {sub} }",
    "x=(${(z)\"$(echo git {sub})\"}); nice $x",
    "x=(${(z)\"$(print git {sub})\"}); set -- $x; \"$@\"",
    "set -A x ${(q)f-git} {sub}; $x",
    "${(r:3::t:):-gi} {sub}",
    "${(l:3::g:):-it} {sub}",
    "${(%):-g%{%}it} {sub}",
    "${(q)~f-bin/gi?} {sub}",
    "ssh host echo x ${(#)a-59} ${(@)f-git} {sub}",
    "xcrun ${(q)f-git} {sub}",
    "${(q)f-git} {sub}; echo ${(q)b-x}",
    "${(j: :)f-git} {sub}; ( x ) :; : ${(q)y}",
];

#[test]
fn a_flagged_expansion_at_any_head_zsh_may_run_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES {
        let sub = &line["git ".len()..];
        for shape in A_FLAGGED_EXPANSION_AT_ANY_HEAD {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    // An array of a file's words, run: held as the write it may hold.
    rows.push((
        "x=(${(z)\"$(<f.txt)\"}); $x".to_owned(),
        "git add -A".to_owned(),
    ));
    p.refused_as_written_plainly(&rows);
}

/// zsh's flagged expansion whose default the lexer cuts at a separator zsh reads as text, with
/// or without a later head after the cut; and an argument a glob qualifier turns back into the
/// writer's name (O10 round 2).
const A_DEFAULT_CUT_OR_A_QUALIFIED_WORD: &[&str] = &[
    "${(z)f-env -u ; -u echo ${(j::)x} git {sub}}",
    "${(z)f-env -u ; -u echo ${(q)g-git} {sub}}",
    "nice ${(z)f-env -u ; -u echo ${(q)g-git} {sub}}",
    "x=1 ${(z)f-env -u ; -u echo ${(q)g-git} {sub}}",
    "${(z)f-env -u && -u echo ${(q)g-git} {sub}}",
    "${(z)f-env -u | -u echo ${(q)g-git} {sub}}",
    "${(s: :)f-env -u ; -u echo ${(j::)x} git {sub}}",
    "${(z)f-env -u ; -u echo git {sub}}",
    "${(q)f-nice} git.log(:r) {sub}",
    "${(q)f-nice} .git(:e) {sub}",
    "${(q)f-nice} git/x(:h) {sub}",
    "${(q)f-nice} git.sh(:r) {sub}",
    "${(q)f-nice} bin/git.log(:t:r) {sub}",
];

#[test]
fn a_default_cut_at_a_separator_or_a_qualified_word_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES.iter().chain(&["git push origin main"]) {
        let sub = &line["git ".len()..];
        for shape in A_DEFAULT_CUT_OR_A_QUALIFIED_WORD {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// zsh's flagged expansion whose default the lexer cuts at a separator, where a `}` zsh reads
/// as text (quoted, escaped, ANSI-quoted), a bare `{…}` or a `#` stands before the cut, so the
/// braces are still open there (O10 round 3).
const A_DEFAULT_CUT_PAST_A_BRACE_READ_AS_TEXT: &[&str] = &[
    "${(z)f-env -u '}' -u ; -u echo ${(j::)x} git {sub}}",
    "${(z)f-env -u \\} -u ; -u echo ${(j::)x} git {sub}}",
    "${(z)f-env -u \"}\" -u ; -u echo ${(q)g-git} {sub}}",
    "${(z)f-env -u '}' -u ; -u cat ${(j::)x} git {sub}}",
    "${(z)f-env -u '}' -u ; -u echo git {sub}}",
    "${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "${(z)f-env -u $'}' -u ; -u echo git {sub}}",
    "nice ${(z)f-env -u '}' -u ; -u echo git {sub}}",
    "${(z)f-env -u '}' -u && -u echo git {sub}}",
    "${(z)f-env -u '}' -u | -u echo git {sub}}",
    "${(z)f-env -u {a} -u ; -u echo git {sub}}",
    "${(z)f-env -u # -u ; -u echo git {sub}}",
];

#[test]
fn a_default_cut_past_a_brace_read_as_text_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES.iter().chain(&["git push origin main"]) {
        let sub = &line["git ".len()..];
        for shape in A_DEFAULT_CUT_PAST_A_BRACE_READ_AS_TEXT {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// The same default, behind text zsh reads otherwise than a plain reading of quotes would: an
/// escaped `$` before a quote, a comment in a command substitution or after an operator, and a
/// `'` in a double-quoted expansion's braces (O10 round 4).
const A_DEFAULT_CUT_BEHIND_TEXT_ZSH_READS_ITS_OWN_WAY: &[&str] = &[
    "echo \\$'\\' ; ${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo '\\'",
    "echo \\$'\\' ; ${(z)f-env -u \\} -u ; -u echo ${(j::)x} git {sub}} ; echo '\\'",
    "x=$(echo a # it's\n) ; ${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
    "x=$(echo a # it's\n) ; ${(z)f-env -u \\} -u ; -u echo ${(j::)x} git {sub}} ; echo 'b'",
    "x=$(echo a;# it's\n) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "x=$(#it's\n) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "echo a;# it's\n${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "echo \"${x-it's}\" ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "echo a\\ #it ${(z)f-env -u \\} -u ; -u echo git {sub}}",
];

#[test]
fn a_default_cut_behind_text_zsh_reads_its_own_way_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES.iter().chain(&["git push origin main"]) {
        let sub = &line["git ".len()..];
        for shape in A_DEFAULT_CUT_BEHIND_TEXT_ZSH_READS_ITS_OWN_WAY {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// The same default, behind text the raw reading does not model exactly: a line continuation
/// before a `#`, a `#` in arithmetic, a here-document, and a `#` at a word's start that is not
/// plainly a comment. The reading fails closed there (O10 round 5).
const A_DEFAULT_CUT_BEHIND_TEXT_THE_READING_DOES_NOT_MODEL: &[&str] = &[
    "echo a \\\n# it's\n${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
    "echo a \\\n# it's\n${(z)f-env -u \\} -u ; -u echo ${(j::)x} git {sub}} ; echo 'b'",
    "x=$(echo a \\\n# it's\n) ; ${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
    "echo a;\\\n# it's\n${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
    "(( ##a )) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    ": $[ ##a ] ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    ": $(( ##a )) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "cat <<E\nit's\nE\n${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
    "echo x(#i)it's ; ${(z)f-env -u \\} -u ; -u echo git {sub}} ; echo 'b'",
];

#[test]
fn a_default_cut_behind_text_the_reading_does_not_model_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES.iter().chain(&["git push origin main"]) {
        let sub = &line["git ".len()..];
        for shape in A_DEFAULT_CUT_BEHIND_TEXT_THE_READING_DOES_NOT_MODEL {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// The same default, behind a `#` after a blank inside a glob's group or a pattern in `[[ ]]`:
/// zsh reads on across the blank there, so the `#` is text and the rest of the line runs (O10
/// round 6).
const A_DEFAULT_CUT_BEHIND_A_HASH_IN_A_GROUP: &[&str] = &[
    ": /( #|tmp) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    ": /( #|tmp) ; ${(z)f-env -u \\} -u ; -u echo ${(j::)x} git {sub}}",
    ": /(tmp| #) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "[[ a == ( #|a) ]] ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "[[ a == ( #|a) ]] && ${(z)f-env -u \\} -u ; -u echo git {sub}}",
    "[[ a == ( #|a) ]] ; ${(z)f-env -u \\} -u ; -u cat ${(j::)x} git {sub}}",
    ": /( #|tmp) ; ${(z)f-env -u x -u ; -u echo git {sub}}",
    ": /( $(case x in a) :;; esac) #|tmp) ; ${(z)f-env -u \\} -u ; -u echo git {sub}}",
];

#[test]
fn a_default_cut_behind_a_hash_in_a_group_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    let mut rows = Vec::new();
    for line in WRITES.iter().chain(&["git push origin main"]) {
        let sub = &line["git ".len()..];
        for shape in A_DEFAULT_CUT_BEHIND_A_HASH_IN_A_GROUP {
            rows.push((shape.replace("{sub}", sub), (*line).to_owned()));
        }
    }
    p.refused_as_written_plainly(&rows);
}

/// Lines that hide nothing are judged as before.
#[test]
fn a_line_that_hides_no_git_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "\"$@\" git status",
        "${EDITOR:-vi} notes.txt; git status",
        "export PATH=\"$HOME/.cargo/bin:$PATH\"; git status",
        "declare -a files=(a b); git status",
        "GH_PAGER=cat gh --version",
        "git log -1 | cat",
        "ls | grep bash; git status",
        "find . -name '*.rs' -exec wc -l {} +; git status",
        "[ -d .git ] && git status",
        "git log -1 --format='Git %H'",
        // Which repository or host gh talks to, and a search for a writer's name.
        "GH_REPO=o/r gh pr list",
        "GH_HOST=github.com gh auth status",
        "find . -name '*.rs' -exec grep -n 'git' {} +",
        "fd -e rs -x grep -H gh {}",
        // A `}` closing a brace expansion, a sed address or a jq object opens no default.
        "find crates -name Cargo.toml -exec echo {purlis-core,purlis-cli} \\;",
        "find . -name '*.md' -exec sed -n '/{gh-pages}/p' {} \\;",
        "find . -name '*.json' -exec jq '{name: .[\"my-git\"]}' {} \\;",
        "ssh host ls /srv/{gh-pages,main}",
        "trap 'echo {a-gh}' EXIT",
        // zsh's flagged expansion whose words name no writer as a program (O9).
        "${(z)cmd} --version; git status",
        "${(z)RUNNER} git-lfs-check",
        "files=(${(f)\"$(git ls-files)\"}); echo $files",
        // A writer's name as a path part of an argument, and a later command's own head (O10).
        "${(z)cmd} --dir=.git",
        "${(z)cmd} > git.log",
        "${(z)cmd} x; echo ${(q)b-gh-pages}",
        // A brace read as text after the braces have closed (O10 round 3).
        "${(z)cmd} '}'; git status",
        "${(z)cmd} {a,b}; git status",
        // Quotes, comments and escapes before a split head, read as zsh reads them (O10 round 4).
        "echo a # it's\n${(z)cmd} --version; git status",
        "echo \"${x-it's}\"; ${(z)cmd} --version; git status",
        "echo \\$'x' $'it\\'s'; ${(z)cmd} --version; git status",
        "${(z)cmd} readme#1; git status",
        "echo ${#x} a#b; ${(z)cmd} --version; git status",
        // A comment after a group has closed (O10 round 6).
        "(echo a) # it's\n${(z)cmd} --version; git status",
    ] {
        for (name, cwd) in p.folders() {
            let why = p.refusal_for(line, cwd, &p.folder, true);
            assert!(why.is_none(), "{line:?} from {name}: {why:?}");
        }
    }
}
