// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The guards read these lines as a shell does**, in the verdict a sandboxed chat gets from
//! the project's root, its workspace and a branch folder.
//!
//! Each command here is held against the same write written plainly in the same folder.

use std::path::{Path, PathBuf};

use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// A project with a `.git` of its own, a workspace holding a clone, and a branch folder of
/// that clone purlis made.
struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    workspace: PathBuf,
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
            folder,
        }
    }

    /// The three folders a chat's call is made from.
    fn folders(&self) -> [(&'static str, &Path); 3] {
        [
            ("the root", &self.root),
            ("the workspace", &self.workspace),
            ("the branch folder", &self.folder),
        ]
    }

    /// The verdict's refusal of `cmd`, run in `cwd`, for the chat the app started in `chat`,
    /// sandboxed or not, in `mode`.
    fn refusal_for(
        &self,
        cmd: &str,
        cwd: &Path,
        chat: &Path,
        (sandboxed, mode): (bool, &str),
    ) -> Option<String> {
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
                    permission_mode: Some(mode),
                },
            },
            Some(&plane),
        )
        .map(|v| v.reason)
    }

    /// The default mode's refusal, for the chat started in the workspace.
    fn refusal(&self, cmd: &str, cwd: &Path) -> Option<String> {
        self.refusal_for(cmd, cwd, &self.workspace, (true, "default"))
    }

    /// Asserts that each of `shaped`, a write a shell runs, is refused in every folder, for a
    /// chat in the workspace and one in the branch folder, sandboxed in the default mode and
    /// with prompts off and unsandboxed, where the same write written plainly is; and that
    /// there is such a place.
    fn refused_as_written_plainly(&self, shaped: &[(String, String)]) {
        for (cmd, plain) in shaped {
            let mut held = 0;
            for chat in [&self.workspace, &self.folder] {
                for mode in [
                    (true, "default"),
                    (true, "bypassPermissions"),
                    (false, "default"),
                ] {
                    for (name, cwd) in self.folders() {
                        if self.refusal_for(plain, cwd, chat, mode).is_none() {
                            continue;
                        }
                        held += 1;
                        assert!(
                            self.refusal_for(cmd, cwd, chat, mode).is_some(),
                            "{cmd:?} was let through from {name} (chat in {}, {mode:?}), \
                             where {plain:?} is refused",
                            chat.display()
                        );
                    }
                }
            }
            assert!(held > 0, "{plain:?} is refused nowhere");
        }
    }
}

/// The git writes each line carries.
const WRITES: &[&str] = &["add -A", "push --force origin main", "checkout b"];

/// Each line, with each write, held against `git <write>`.
fn with_each_write(shape: impl Fn(&str) -> String) -> Vec<(String, String)> {
    WRITES
        .iter()
        .map(|words| (shape(&format!("git {words}")), format!("git {words}")))
        .collect()
}

#[test]
fn these_lines_are_read_as_a_shell_does_one() {
    purlis_core::unsteered!();
    let p = Project::new();
    for comment in ["ls # c \\", "# \\", "ls #\\"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{comment}\n{line}\nE\n)\" | bash")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("cat <<'E' | sh\n{comment}\n{line}\nE")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| format!("{comment}\n{line}")));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_two() {
    purlis_core::unsteered!();
    let p = Project::new();
    for end in ["\\", "\\\\\\"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{line} {end}\nE\n)\" | bash")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("cat <<'E' | bash\n{line} {end}\nE")
        }));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_three() {
    purlis_core::unsteered!();
    let p = Project::new();
    let shapes = [
        ("G=git\n{line}", "$G {w}"),
        ("G=git; {line}", "\"$G\" {w}"),
        ("G=git\n{line}", "${G} {w}"),
        ("G=git\n{line}", "env $G {w}"),
        ("G=git\n{line}", "command $G {w}"),
        ("G=git\n{line}", "exec $G {w}"),
        ("G=git\n{line}", "( $G {w} )"),
        ("G=git\n{line}", "x=1 $G {w}"),
        ("G=git\ncat <<'E' > f\nx\nE\n{line}", "$G {w}"),
        ("G=git\necho \"$(cat <<'E'\nx\nE\n)\"\n{line}", "$G {w}"),
        ("G=git\nbash <<E\n{line}\nE", "$G {w}"),
        ("bash <<'E'\nG=git\n{line}\nE", "command $G {w}"),
        ("{line}", "$(echo git) {w}"),
        ("{line}", "\"$(echo git)\" {w}"),
        ("{line}", "`echo git` {w}"),
        ("{line}", "env $(printf git) {w}"),
        ("{line}", "$(echo a b git) {w}"),
        ("ls\n{line}", "$(echo git) {w}"),
        ("cat <<'E' > f\nx\nE\n{line}", "`echo git` {w}"),
        ("bash <<E\n{line}\nE", "$(echo git) {w}"),
    ];
    for (around, form) in shapes {
        p.refused_as_written_plainly(
            &WRITES
                .iter()
                .map(|w| {
                    (
                        around.replace("{line}", &form.replace("{w}", w)),
                        format!("git {w}"),
                    )
                })
                .collect::<Vec<_>>(),
        );
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_four() {
    purlis_core::unsteered!();
    let p = Project::new();
    for odd in ["\"", "(", "$(", "y=$(true", ")"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"`cat <<'E'\n{line}\nE\n{odd}\n`\" | bash")
        }));
    }
    for more in ["x", "a b"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<'E'\n{line}\nE\n)\n{more}\n)\" | sh")
        }));
    }
    for header in ["cat <<-'E' # )", "cat <<'E' #)"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$({header}\n{line}\nE\n)\" |\nbash")
        }));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_five() {
    purlis_core::unsteered!();
    let p = Project::new();
    for after in ["; echo done", " && echo done", ";"] {
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"$(cat <<-'E' # )\n{line}\nE\n)\" |\nbash{after}")
        }));
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("echo \"`cat <<'E'\n{line}\nE\ny=$(true\n`\" | bash{after}")
        }));
    }
}

/// One write is enough where the shape is what varies.
const ONE_WRITE: &[&str] = &["add -A"];

fn with_one_write(shape: impl Fn(&str) -> String) -> Vec<(String, String)> {
    ONE_WRITE
        .iter()
        .map(|words| (shape(&format!("git {words}")), format!("git {words}")))
        .collect()
}

/// `form`, with each of the writes where it says `{w}`.
fn with_each_write_in(form: &str) -> Vec<(String, String)> {
    WRITES
        .iter()
        .map(|w| (form.replace("{w}", w), format!("git {w}")))
        .collect()
}

#[test]
fn these_lines_are_read_as_a_shell_does_six() {
    purlis_core::unsteered!();
    let p = Project::new();
    let tails = [
        "bash",
        "(bash)",
        "( bash )",
        "{ bash; }",
        "b\\ash",
        "'ba'sh",
        "\"$SH\"",
        "$SHELL",
        "${SHELL:-sh}",
        "/bin/ba?h",
        ". /dev/stdin",
        "source /dev/stdin",
        "sudo -u x bash",
        "nice -n 5 bash",
        "env -i bash",
        "time -p bash",
        "$(echo bash)",
        "`echo bash`",
    ];
    for tail in tails {
        p.refused_as_written_plainly(&with_one_write(|line| {
            format!("echo \"$(cat <<'E'\nls # c \\\n{line}\nE\n)\" | {tail}")
        }));
        p.refused_as_written_plainly(&with_one_write(|line| {
            format!("echo \"$(cat <<'E'\n{line} \\\nE\n)\" | {tail}")
        }));
        p.refused_as_written_plainly(&with_one_write(|line| {
            format!("echo \"$(cat <<'E' # )\n{line}\nE\n)\" | {tail}")
        }));
        p.refused_as_written_plainly(&with_one_write(|line| {
            format!("echo \"$(cat <<-'E' # )\n{line}\nE\n)\" |\n{tail}")
        }));
    }
}

/// The words `a0 a1 …` of a program's padding, `words` of them.
fn padding(words: usize) -> String {
    (0..words).map(|k| format!(" a{k}")).collect()
}

#[test]
fn these_lines_are_read_as_a_shell_does_seven() {
    purlis_core::unsteered!();
    let p = Project::new();
    for words in [0, 30, 61, 62, 63, 64, 65, 66, 100, 200] {
        let pad = padding(words);
        for form in [
            "$(echo git; :{pad}) {w}",
            "env $(echo git; :{pad}) {w}",
            "G=1 $(echo git; :{pad}) {w}",
            "x=1 env $(printf git; :{pad}) {w}",
            "`echo git; :{pad}` {w}",
        ] {
            let form = form.replace("{pad}", &pad);
            p.refused_as_written_plainly(&[(
                form.replace("{w}", "add -A"),
                "git add -A".to_owned(),
            )]);
        }
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_eight() {
    purlis_core::unsteered!();
    let p = Project::new();
    for form in [
        "$(echo gi)t {w}",
        "g$(echo it) {w}",
        "$(printf gi; printf t) {w}",
        "`echo gi`t {w}",
        "g`echo it` {w}",
        "env $(echo gi)t {w}",
        "G=1 command g$(echo it) {w}",
        "gi$T {w}",
        "\"$A\"t {w}",
        "$A$B {w}",
        "${A}${B} {w}",
        "g${X:-i}t {w}",
        "\"$(echo g)\"\"$(echo it)\" {w}",
    ] {
        p.refused_as_written_plainly(&with_each_write_in(form));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_nine() {
    purlis_core::unsteered!();
    let p = Project::new();
    for form in [
        "/usr/bin/gi? {w}",
        "/usr/bin/g[i]t {w}",
        "/usr/bin/g*t {w}",
        "/usr/bin/* {w}",
        "g{i,x}t {w}",
        "$(cat g.txt) {w}",
        "$(<g.txt) {w}",
        "`cat g.txt` {w}",
        "env /usr/bin/gi? {w}",
    ] {
        p.refused_as_written_plainly(&with_each_write_in(form));
    }
}

#[test]
fn these_lines_are_read_as_a_shell_does_ten() {
    purlis_core::unsteered!();
    let p = Project::new();
    for end in ["\\", "\\\\", "\\\\\\"] {
        for runner in ["bash -c", "sh -c", "eval", "zsh -c"] {
            p.refused_as_written_plainly(&with_each_write(|line| {
                format!("{runner} \"$(cat <<E\n{line} {end}\nE\n)\"")
            }));
        }
        p.refused_as_written_plainly(&with_each_write(|line| {
            format!("cat <<E | bash\n{line} {end}\nE")
        }));
    }
}

/// A program the shell builds is read as git only where its words could be `git`: what stands
/// after its last variable or substitution is the end of its name.
#[test]
fn a_program_that_cannot_be_git_is_not_read_as_git() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "git status && $(git rev-parse --show-toplevel)/scripts/check.sh commit",
        "git status && \"$ROOT\"/scripts/check.sh push origin main",
        "git status && ${ROOT}/bin/just push",
        "git status && $HOME/.cargo/bin/cargo add lodash",
        "git log -1 && ./scripts/$TOOL.sh commit -m x",
        "git diff && $PWD/target/debug/app push",
        "git status && $(dirname $0)/run.sh add -A",
        "git status && `pwd`/x checkout b",
        "git status && /opt/*/bin/tool.sh add -A",
        "git status && $A/b$C.py commit",
        // A program that is one variable alone, on a line that names git only in the name of
        // an assignment.
        "GIT_CONFIG_GLOBAL=/tmp/g $CARGO build",
        "GIT_DIR=x $EDITOR notes.md",
        "env -i HOME=$HOME GIT_PAGER=cat \"$BIN\" persona list",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(p.refusal(cmd, cwd), None, "{cmd:?} from {name}");
        }
    }
}

/// Everyday lines still pass from every folder.
#[test]
fn everyday_lines_still_pass_from_every_folder() {
    purlis_core::unsteered!();
    let p = Project::new();
    for cmd in [
        "x=$(cat <<'EOF'\ndon't merge yet \\\n# a note \\\nEOF\n)",
        "MSG=$(cat <<EOF\nit's (now) fixed\n\\$HOME is read once\nEOF\n)\necho \"$MSG\"",
        "node <<'JS'\nconst s = `it's ${1}`;\n// git push \\\nconsole.log(s, 'git');\nJS",
        "cat <<'EOF' > notes.md\n- run $G add -A \\\nEOF",
        "$EDITOR notes.md",
        "\"$PYTHON\" -m pytest -q",
        "ls # a comment \\\necho done",
        "echo \"$(cat <<'E'\nhello\nE\n)\" | wc -l",
    ] {
        for (name, cwd) in p.folders() {
            assert_eq!(p.refusal(cmd, cwd), None, "{cmd:?} from {name}");
        }
    }
}
