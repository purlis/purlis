// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The Bash guard's arm for git on the PROJECT from a sandboxed chat outside its root folder: a
//! command that would take one of git's lock files in the project's own repository (#1345).
//!
//! A sandboxed chat writes inside its own folder. A workspace chat's folder is inside the
//! project's working tree, but the project's `.git` is not inside the chat's folder, so `git
//! add`, `git commit`, `git fetch` and every other command that takes `index.lock` or a ref's
//! lock stop on `Operation not permitted`, and git's own message names a lock file and nothing
//! else. An agent reading it retries, deletes the "stale" lock, or concludes the repository is
//! broken. None of that is the answer: the app saves and syncs the project.
//!
//! **A mistake guard, not the boundary.** The sandbox already refuses the write; this arm only
//! says why before the command runs, and what to do instead. So it speaks only where it is sure:
//!
//! - **the chat was given a sandbox**, as the app says in the chat's own environment
//!   ([`crate::sandbox::chat_is_sandboxed`]) — never because the project's policy is on, which
//!   a chat opted out, a system with no backend, or a harness started from a terminal is not;
//! - **the chat's folder is not the project's root folder**, which a chat there may write;
//! - **git will use the project's repository**: the one repository git names, from `--git-dir`
//!   or `GIT_DIR` where one is given and from discovery at the last `-C` otherwise
//!   ([`repository`]);
//! - and it fails OPEN wherever it cannot place the command: a `cd` on the line, a wrapper's own
//!   chdir, a shell expansion in what names the repository.
//!
//! A line it cannot read at all is another matter: one that does not lex, and may name git or
//! holds a `$`, is refused unread, since nothing on it was placed or read ([`refusal`]).
//!
//! **Brokering is the other answer, and a later one.** Saving and syncing the project from a
//! chat through the app, as `save` will be (#1333), would let these run. Until then a sentence
//! that names who does it is the honest answer.

use std::path::{Path, PathBuf};

use crate::shellwrap::{self, base_lower};
use crate::{gitconfig, shellseg};

/// The trace reason this arm is tallied under.
pub const REASON: &str = "project-git-lock";

/// The git subcommands that take a lock file in the repository they act on: the index's or a
/// ref's. Read-only ones (`status`, `log`, `diff`, `show`) work from a sandboxed chat and are
/// not here; `branch` and `tag` are not either, because their listing forms are read-only and
/// the arm only speaks when it is sure.
const LOCKING: [&str; 18] = [
    "add",
    "am",
    "checkout",
    "cherry-pick",
    "commit",
    "fetch",
    "gc",
    "merge",
    "mv",
    "pull",
    "push",
    "rebase",
    "reset",
    "revert",
    "rm",
    "stash",
    "switch",
    "update-index",
];

/// Whether `git <sub> <post…>` takes a lock: a [`LOCKING`] subcommand, except the forms that
/// only read — `stash list` and `stash show`, and the dry runs of `push` (`--dry-run`, `-n`),
/// `fetch` and `commit` (`--dry-run`; their `-n` is `--no-tags` and `--no-verify`, which write).
/// `add -n` is not one: it takes the index's lock all the same (#1345's own probe).
fn locks(sub: &str, post: &[String]) -> bool {
    if !LOCKING.contains(&sub) {
        return false;
    }
    let has = |flag: &str| post.iter().any(|arg| arg == flag);
    match sub {
        "stash" => !matches!(post.first().map(String::as_str), Some("list" | "show")),
        "push" => !(has("--dry-run") || has("-n")),
        "fetch" | "commit" => !has("--dry-run"),
        _ => true,
    }
}

/// What the chat is told, for `git <sub>`.
pub fn said(sub: &str) -> String {
    format!(
        "this chat runs sandboxed in a folder below the project's root, and its sandbox does not \
         let it write the project's own git folder, so `git {sub}` would stop on one of git's \
         lock files (Operation not permitted). That lock file is not stale, and removing it will \
         not help. The app saves and syncs the project: by itself where auto-save is on, and \
         otherwise when the operator presses Save in the title bar or saves from the Saving \
         view. Leave the project's commits, pushes and fetches to it, and tell the operator \
         when something is ready to save. Read-only git (`git status`, `git log`, `git diff`) \
         works here. A workspace's clone or branch folder is another repository: run `purlis \
         worktree update` in it, and the app brings it up to its remote for this chat. The \
         project itself is brought up to date by the operator's Update in the window, or by \
         `purlis worktree update` from a chat at the project root."
    )
}

/// The refusal for `cmd`, run in `cwd` by a sandboxed chat whose folder is `chat_dir`, in the
/// project at `root`: `(subcommand, sentence)`, or `None`.
///
/// The caller has already asked whether the chat was given a sandbox, and found its folder
/// (`toolgate::Plane::chat_dir`); this asks everything else.
pub fn refusal(cmd: &str, cwd: &str, root: &str, chat_dir: &Path) -> Option<(String, String)> {
    if !crate::heredoc::may_run_git(cmd) {
        return None;
    }
    let root_real = std::fs::canonicalize(root).ok()?;
    let chat_real = std::fs::canonicalize(chat_dir).ok()?;
    // The root's own chat writes the root, `.git` with it; a folder outside the project is not
    // a chat this project starts.
    if chat_real == root_real || !chat_real.starts_with(&root_real) {
        return None;
    }
    let project_git = real_git_dir(&root_real)?;
    read_line(cmd, cwd, &project_git, 0)
}

/// How many scripts a line hands a shell are read as lines of their own, at each level; past
/// it the line is refused unread where it may name git, as a string nested too deep is.
const MOST_SCRIPTS_READ: usize = 64;

/// [`refusal`] of `cmd`, a command line or a script a shell is handed `depth` levels in.
fn read_line(cmd: &str, cwd: &str, project_git: &Path, depth: usize) -> Option<(String, String)> {
    let unread = || (UNREAD.to_owned(), unread_said());
    let unread_deep = || (UNREAD.to_owned(), unread_deep_said());
    if depth > crate::guardcaps::MAX_NESTING {
        return (shellwrap::may_name(cmd, "git") || cmd.contains('$')).then(unread_deep);
    }
    // A heredoc body nothing runs is data, and only the substitutions of one the shell
    // expands run (#6293).
    let runs = crate::heredoc::commands_a_shell_runs(cmd);
    let found = match shellseg::joined_argv(&runs) {
        // A body line a shell may run in place whose program the shell fills in may run git:
        // it is read as git, as the floor reads it as each program it could be.
        Some(segments) => {
            locking_as_git_may(&runs, &segments, cwd, project_git, depth).or_else(|| {
                let in_place = crate::heredoc::in_place_programs_built_as(cmd, "git");
                locking_of_texts(&in_place, cwd, project_git, depth)
            })
        }
        None => {
            // A body line read as a command only as bash 3.2's hedge may be prose with a quote
            // left open: the line is read without those, and those as the shell that runs them
            // may ([`crate::heredoc::in_place_reading`]). Where the rest does not lex either,
            // or one of those cannot be read, it is refused unread where it may name git.
            let unhedged = crate::heredoc::commands_a_shell_runs_without_lines_in_place(cmd);
            match shellseg::joined_argv(&unhedged) {
                None => (shellwrap::may_name(&runs, "git") || unhedged.contains('$')).then(unread),
                Some(segments) => {
                    let hedged =
                        crate::heredoc::in_place_reading(cmd, crate::heredoc::Bodies::EveryLine);
                    locking_as_git_may(&unhedged, &segments, cwd, project_git, depth)
                        .or_else(|| {
                            hedged
                                .texts
                                .iter()
                                .filter_map(|text| Some((text, shellseg::joined_argv(text)?)))
                                .find_map(|(text, segments)| {
                                    locking_as_git_may(text, &segments, cwd, project_git, depth)
                                })
                        })
                        .or_else(|| hedged.unread_where_it_may_name(cmd, "git").then(unread))
                }
            }
        }
    };
    // Each script a heredoc hands a shell is read as the lines that shell runs: where it
    // stands inside a quote or a substitution, the line around it reads it as one word.
    found.or_else(|| {
        let scripts = crate::heredoc::scripts_a_shell_reads(cmd);
        if scripts.len() > MOST_SCRIPTS_READ {
            return shellwrap::may_name(cmd, "git").then(unread_deep);
        }
        scripts
            .iter()
            .find_map(|script| read_line(script, cwd, project_git, depth + 1))
    })
}

/// [`locking`] of `segments`, which `text` lexes to, and again of `text` with each program the
/// shell builds written as git, where it may be ([`crate::heredoc::programs_built_as`]).
fn locking_as_git_may(
    text: &str,
    segments: &[shellseg::JoinedSegment],
    cwd: &str,
    project_git: &Path,
    depth: usize,
) -> Option<(String, String)> {
    locking(segments, cwd, project_git, depth).or_else(|| {
        let built = crate::heredoc::programs_built_as(text, "git");
        locking_of_texts(&built, cwd, project_git, depth)
    })
}

/// [`locking`] of each text a line's built programs were written as git in; a text that does not
/// lex, or a program the line did not place, is refused unread.
fn locking_of_texts(
    built: &crate::heredoc::BuiltAs,
    cwd: &str,
    project_git: &Path,
    depth: usize,
) -> Option<(String, String)> {
    let unread = || (UNREAD.to_owned(), unread_said());
    built
        .texts
        .iter()
        .find_map(|text| match shellseg::joined_argv(text) {
            Some(segments) => locking(&segments, cwd, project_git, depth),
            None => Some(unread()),
        })
        .or_else(|| built.unread.then(unread))
}

/// What the refusal of a line that does not lex names in place of a subcommand.
const UNREAD: &str = "<subcommand>";

/// Why a line whose scripts are handed on deeper, or more of them, than this reads, or that hands
/// a shell a script from a folder the shell fills in, is refused unread: no quote is left open
/// in it, so [`unread_said`] would tell the chat to close one (#9254).
pub fn unread_deep_said() -> String {
    "cannot read this command: it hands a shell a script nested deeper, or more scripts, than \
     purlis reads, or runs one in a folder the shell fills in, so purlis cannot tell whether a \
     `git` in it takes one of git's lock files in the project's own git folder, which this \
     chat's sandbox does not let it write. Write the script to a file and run the file, or name \
     the folder."
        .to_owned()
}

/// What the chat is told of a line that does not lex and may name git.
pub fn unread_said() -> String {
    "cannot read this command: a quote in it is never closed, or it ends in a backslash, so \
     purlis cannot tell whether a `git` in it takes one of git's lock files in the project's own \
     git folder, which this chat's sandbox does not let it write. Close the quote, or write the \
     script to a file and run the file."
        .to_owned()
}

/// The first git among the line's `segments`, run in `cwd`, that takes a lock in the
/// repository `project_git`: `(subcommand, sentence)`, or `None`. The line is a script a shell
/// is handed `depth` levels in.
///
/// A script a segment hands a shell to run where it runs (`sh -c`, `eval`'s words, the string a
/// runner such as `watch` hands `sh -c`, [`shellwrap::scripts_handed_on`]) is read as a line of
/// its own, from `cwd`, in its turn (#9244). What the line exports to it is not carried in: a
/// `GIT_DIR` that points it elsewhere is read as the discovery from `cwd` it replaces.
fn locking(
    segments: &[shellseg::JoinedSegment],
    cwd: &str,
    project_git: &Path,
    depth: usize,
) -> Option<(String, String)> {
    let argvs: Vec<Vec<String>> = segments.iter().map(|s| s.argv.clone()).collect();
    let exported = shellwrap::exported_env_shared(&argvs);
    for (i, segment) in segments.iter().enumerate() {
        let before = exported.before(i);
        // A function's body runs where the line calls it, here (`f() { git add -A; }; f`).
        let call = shellwrap::split_env_chdir(shellwrap::past_function_header_words(&segment.argv));
        let program = base_lower(&call.prog);
        if matches!(program.as_str(), "cd" | "pushd" | "popd") {
            // A move in a function's body moves the shell only where the line calls the
            // function: the definition is no move of the line's own.
            if shellwrap::past_function_headers(&segment.argv).is_some() {
                continue;
            }
            // Where the rest of the line runs is no longer `cwd`: fail open.
            return None;
        }
        if program != "git" {
            // A script this segment hands a shell runs where its program runs: after a
            // wrapper's own chdir (`env -C <dir> sh -c '…'`). From a folder the shell fills in,
            // nowhere this can name, it may run in the project itself: it is read there, and
            // one with a git that takes a lock there is refused unread (#9254). Where the
            // project's git folder is not its own `.git`, one that may name git is.
            let scripts = shellwrap::handed_scripts_in(segments, i, &call.prog, &call.argv);
            if scripts.is_empty() {
                continue;
            }
            if unplaceable(&call.chdir) {
                let top = project_git
                    .parent()
                    .filter(|top| real_git_dir(top).as_deref() == Some(project_git));
                let may_lock = |s: &shellwrap::HandedScript| match top {
                    Some(top) => {
                        read_line(&s.text, &top.to_string_lossy(), project_git, depth + 1).is_some()
                    }
                    None => shellwrap::may_name(&s.text, "git"),
                };
                if scripts.iter().any(may_lock) {
                    return Some((UNREAD.to_owned(), unread_deep_said()));
                }
                continue;
            }
            // What `find -execdir` runs is read from where `find` runs: each folder it finds is
            // below it, in the same repository unless one of its own is nested there.
            let runs_in = if call.chdir.is_empty() {
                cwd.to_owned()
            } else {
                Path::new(cwd)
                    .join(&call.chdir)
                    .to_string_lossy()
                    .into_owned()
            };
            if let Some(found) = scripts
                .iter()
                .find_map(|script| read_line(&script.text, &runs_in, project_git, depth + 1))
            {
                return Some(found);
            }
            continue;
        }
        if !call.chdir.is_empty() {
            continue;
        }
        let (pre, rest) = shellwrap::git_globals(&call.argv);
        let Some((sub, post)) = rest.split_first() else {
            continue;
        };
        if !locks(sub, post) {
            continue;
        }
        // Earlier exports first, then this invocation's own assignments, which override them.
        let mut env = before.to_vec();
        env.extend(call.env.iter().cloned());
        if repository(Path::new(cwd), &pre, &env).as_deref() == Some(project_git) {
            return Some((sub.clone(), said(sub)));
        }
    }
    None
}

/// Whether a word names a place only the shell knows: an expansion this arm cannot follow.
pub(crate) fn unplaceable(word: &str) -> bool {
    word.contains(['$', '`', '~'])
}

/// The one repository git will use, run in `cwd` with its global options `pre` and the
/// environment assignments `env` (`NAME=value`, later ones winning), as the kernel names it.
///
/// `--git-dir` or `GIT_DIR` where one is given — the option winning over the variable, as in
/// git — and otherwise the repository git discovers from the directory the last `-C` leaves it
/// in. A work tree (`--work-tree`, `GIT_WORK_TREE`) moves no lock: the index and the refs are
/// the git directory's. `None` where a word naming the place is a shell expansion, or the
/// place does not resolve.
pub(crate) fn repository(cwd: &Path, pre: &[String], env: &[String]) -> Option<PathBuf> {
    let mut git_dir: Option<String> = env
        .iter()
        .rev()
        .find_map(|assign| assign.strip_prefix("GIT_DIR="))
        .map(str::to_owned);
    let mut here = cwd.to_path_buf();
    let mut i = 0;
    while i < pre.len() {
        let token = pre[i].as_str();
        if token == "-C" {
            let value = pre.get(i + 1)?;
            if unplaceable(value) {
                return None;
            }
            if !value.is_empty() {
                here = here.join(value);
            }
            i += 2;
            continue;
        }
        if let Some(value) = token.strip_prefix("--git-dir=") {
            git_dir = Some(value.to_owned());
            i += 1;
            continue;
        }
        if token == "--git-dir" {
            git_dir = Some(pre.get(i + 1)?.clone());
            i += 2;
            continue;
        }
        i += if shellwrap::GIT_VALUE_OPTS.contains(&token) {
            2
        } else {
            1
        };
    }
    match git_dir.filter(|dir| !dir.is_empty()) {
        Some(dir) if unplaceable(&dir) => None,
        Some(dir) => std::fs::canonicalize(here.join(dir)).ok(),
        None => real_git_dir(&here),
    }
}

/// The git directory git discovers from `dir`, resolved.
fn real_git_dir(dir: &Path) -> Option<PathBuf> {
    let found = gitconfig::git_dir_at(&dir.to_string_lossy())?;
    std::fs::canonicalize(found).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with a `.git` of its own, a workspace folder inside it, and a clone of its own
    /// in that workspace. A `.git` directory is all git's discovery looks for.
    struct Project {
        _dir: tempfile::TempDir,
        root: PathBuf,
    }

    impl Project {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = std::fs::canonicalize(dir.path()).unwrap();
            std::fs::create_dir_all(root.join(".git")).unwrap();
            std::fs::create_dir_all(root.join("workspaces/ide/repo/.git")).unwrap();
            Self { _dir: dir, root }
        }

        fn root(&self) -> String {
            self.root.display().to_string()
        }

        fn workspace(&self) -> String {
            self.root.join("workspaces/ide").display().to_string()
        }

        fn clone(&self) -> String {
            self.root.join("workspaces/ide/repo").display().to_string()
        }

        /// The refusal for `cmd` from the sandboxed workspace chat, run in `cwd`.
        fn asked_from_workspace(&self, cmd: &str, cwd: &str) -> Option<(String, String)> {
            refusal(cmd, cwd, &self.root(), Path::new(&self.workspace()))
        }
    }

    #[test]
    fn git_that_takes_a_lock_on_the_project_from_a_workspace_chat_is_refused_with_who_does_it() {
        let p = Project::new();
        for (cmd, sub) in [
            ("git add -n .", "add"),
            ("git fetch", "fetch"),
            ("git fetch -n", "fetch"),
            ("git commit -m 'x'", "commit"),
            ("git commit -n -m 'x'", "commit"),
            ("git stash", "stash"),
            ("git push", "push"),
        ] {
            let (said_sub, why) = p
                .asked_from_workspace(cmd, &p.workspace())
                .unwrap_or_else(|| panic!("{cmd} was let through"));
            assert_eq!(said_sub, sub);
            assert!(why.contains("The app saves and syncs the project"), "{why}");
            assert!(why.contains("Save in the title bar"), "{why}");
            assert!(why.contains("Saving view"), "{why}");
            assert!(why.contains(&format!("`git {sub}`")), "{why}");
            // #3831: a clone or branch folder the app updates for the chat.
            assert!(why.contains("`purlis worktree update`"), "{why}");
        }
        let named = format!("git -C {} fetch", p.root());
        assert!(
            p.asked_from_workspace(&named, &p.workspace()).is_some(),
            "{named}"
        );
        let by_dir = format!("GIT_DIR={}/.git git commit -m x", p.root());
        assert!(
            p.asked_from_workspace(&by_dir, &p.clone()).is_some(),
            "{by_dir}"
        );
    }

    #[test]
    fn read_only_git_and_dry_runs_are_let_through() {
        let p = Project::new();
        for cmd in [
            "git status",
            "git log -1",
            "git diff",
            "git stash list",
            "git push --dry-run",
            "git push -n",
            "git fetch --dry-run",
            "git commit --dry-run",
            "ls",
        ] {
            assert_eq!(p.asked_from_workspace(cmd, &p.workspace()), None, "{cmd}");
        }
    }

    /// A heredoc body nothing runs is data (#6293), and what a shell does run is still read.
    #[test]
    fn a_heredoc_body_nothing_runs_takes_no_lock() {
        let p = Project::new();
        for cmd in [
            "cat >> ledger.md <<'EOF'\ngit push\nEOF",
            "cat > p.sh <<-'EOF'\n\tgit commit -am x\n\tEOF",
            "cat > notes.md <<EOF\ngit fetch for $USER\nEOF",
        ] {
            assert_eq!(p.asked_from_workspace(cmd, &p.workspace()), None, "{cmd}");
        }
        for cmd in [
            "cat > f <<'EOF'\nnotes\nEOF\ngit push",
            "cat > f <<EOF\n$(git push)\nEOF",
        ] {
            assert!(
                p.asked_from_workspace(cmd, &p.workspace()).is_some(),
                "{cmd} was let through"
            );
        }
    }

    #[test]
    fn git_on_a_workspaces_own_clone_is_let_through_however_it_is_named() {
        let p = Project::new();
        let ws = p.workspace();
        let clone = p.clone();
        assert_eq!(p.asked_from_workspace("git commit -m x", &clone), None);
        for cmd in [
            format!("git -C {clone} fetch"),
            format!("git --git-dir={clone}/.git --work-tree={clone} commit -m x"),
            format!("git --git-dir {clone}/.git commit -m x"),
            format!("GIT_DIR={clone}/.git git commit -m x"),
            format!("export GIT_DIR={clone}/.git; git commit -m x"),
            format!(
                "git -C {} -C ide/repo commit -m x",
                p.root.join("workspaces").display()
            ),
        ] {
            assert_eq!(p.asked_from_workspace(&cmd, &ws), None, "{cmd}");
        }
    }

    #[test]
    fn the_root_folders_own_chat_is_let_through() {
        let p = Project::new();
        assert_eq!(
            refusal("git add .", &p.root(), &p.root(), &p.root),
            None,
            "the root's chat writes the root"
        );
    }

    /// A line the reader cannot split into commands is not read: where it may name git it is
    /// refused unread, from the folder that may hold the project's own repository as from any.
    #[test]
    fn a_line_that_does_not_lex_and_may_name_git_is_refused_unread() {
        let p = Project::new();
        for cmd in [
            "git commit -m \"never closed",
            "git fetch 'never closed",
            "echo ok && git push \\",
        ] {
            for cwd in [p.workspace(), p.clone()] {
                let (sub, why) = p
                    .asked_from_workspace(cmd, &cwd)
                    .unwrap_or_else(|| panic!("{cmd:?} in {cwd} was let through"));
                assert_eq!(sub, "<subcommand>", "{cmd:?}");
                assert!(why.contains("cannot read this command"), "{why}");
            }
        }
        assert_eq!(
            p.asked_from_workspace("ls \"never closed", &p.workspace()),
            None
        );
    }

    /// Everyday lines a chat runs in its own clone are read, and let through: a commit or pull
    /// request body with apostrophes, quotes and parentheses, whichever way its heredoc is
    /// quoted, and a comment holding an apostrophe.
    #[test]
    fn everyday_messages_with_apostrophes_quotes_and_parentheses_are_read_and_let_through() {
        let p = Project::new();
        let clone = p.clone();
        for cmd in [
            "x=$(cat <<'EOF'\ndon't merge yet\nEOF\n)",
            "MSG=$(cat <<EOF\nit's (now) fixed\nEOF\n)\ngit commit -m \"$MSG\"",
            "MSG=$(cat <<'EOF'\nFix the parser's handling of (nested) quotes\nEOF\n)\ngit commit -m \"$MSG\"",
            "MSG=$(cat <<EOF\ndon't merge yet\nEOF\n)\ngit commit -m \"$MSG\"",
            "node <<'JS'\nconst s = `it's ${1}`;\nconsole.log(s, 'git');\nJS",
            "git commit -m \"it's done\"",
            "ls # don't",
            "git status # it's clean",
            "git commit -F - <<'EOF'\nIt's read (as \"it is\") and closed.\nEOF",
            "git commit -F - <<EOF\nIt's read (as \"it is\") and closed.\nEOF",
            "git commit -m \"$(cat <<'EOF'\nThe guard's reading (the layout's) holds.\n\nIt doesn't move \"quoted\" text.\nEOF\n)\"",
            "git commit -m \"$(cat <<EOF\nThe guard's reading (the layout's) holds.\nEOF\n)\"",
            "gh pr create --title \"Guard: read it\" --body \"$(cat <<'EOF'\n## Summary\n- git's reading (it's closed) doesn't move\nEOF\n)\"",
            "gh pr create --title t --body \"$(cat <<EOF\n- git's reading (it's closed)\nEOF\n)\"",
        ] {
            assert_eq!(p.asked_from_workspace(cmd, &clone), None, "{cmd}");
        }
    }

    #[test]
    fn a_line_it_cannot_place_is_let_through_rather_than_guessed_at() {
        let p = Project::new();
        let cd = format!("cd {} && git commit -m x", p.clone());
        assert_eq!(p.asked_from_workspace(&cd, &p.workspace()), None, "{cd}");
        for cmd in [
            "git -C $REPO fetch",
            "GIT_DIR=$X git commit -m x",
            "git --git-dir=~/r/.git commit -m x",
        ] {
            assert_eq!(p.asked_from_workspace(cmd, &p.workspace()), None, "{cmd}");
        }
    }

    /// A body line read as a command only for bash 3.2, which does not lex on its own, is read from
    /// where bash 3.2 begins it.
    #[test]
    fn a_body_line_that_does_not_lex_on_its_own_is_still_read() {
        let p = Project::new();
        let cmd = crate::heredoc::hedged_shapes::unlexed_alone("git", "push");
        assert!(
            p.asked_from_workspace(&cmd, &p.workspace()).is_some(),
            "{cmd:?}"
        );
    }

    /// A body line read as a command only for bash 3.2 that ends in a backslash is read with the
    /// line it continues onto.
    #[test]
    fn a_body_line_ending_in_a_backslash_is_read_with_the_next() {
        let p = Project::new();
        let cmd = crate::heredoc::hedged_shapes::continued("git", "push");
        assert!(
            p.asked_from_workspace(&cmd, &p.workspace()).is_some(),
            "{cmd:?}"
        );
    }

    /// A body line read as a command only for bash 3.2 is read from inside the double quote around
    /// the substitution, which bash 3.2 still holds there.
    #[test]
    fn a_body_line_is_read_from_inside_the_quote_bash_3_2_still_holds() {
        let p = Project::new();
        let cmd = crate::heredoc::hedged_shapes::inside_the_quote("git", "push");
        assert!(
            p.asked_from_workspace(&cmd, &p.workspace()).is_some(),
            "{cmd:?}"
        );
    }

    /// A body line read as a command only for bash 3.2 whose program is a variable is not let
    /// through.
    #[test]
    fn a_body_line_whose_program_is_a_variable_is_not_let_through() {
        let p = Project::new();
        let cmd = crate::heredoc::hedged_shapes::through_a_variable("git", "push");
        assert!(
            p.asked_from_workspace(&cmd, &p.workspace()).is_some(),
            "{cmd:?}"
        );
    }

    /// Everyday commit and pull request bodies that name git inside quotes and parentheses, with
    /// apostrophes, whichever way their heredoc is quoted, are read as before.
    #[test]
    fn everyday_bodies_naming_git_in_quotes_and_parentheses_are_read_as_before() {
        let p = Project::new();
        for cmd in [
            "git commit -m \"$(cat <<'EOF'\nGuard: read \"git add\" lines (#12)\n\n- It's \"done\" (it's fine)\n- Fix git's parser\nEOF\n)\"",
            "git commit -m \"$(cat <<EOF\nGuard: read \"git add\" lines (see 12)\n\n- It's \"done\" (it's fine)\nEOF\n)\"",
            "gh pr create --title \"Guard: read it\" --body \"$(cat <<'EOF'\n## Summary\n- Read \"git push\" (the lock's) as git does\n- Don't refuse it (\"quoted\")\nEOF\n)\"",
            "gh pr create --title t --body \"$(cat <<EOF\n- Read \"git push\" (the lock's) as git does\n- Don't refuse it (\"quoted\")\nEOF\n)\"",
        ] {
            assert_eq!(p.asked_from_workspace(cmd, &p.clone()), None, "{cmd}");
        }
    }

    /// A line that does not lex is read body line by body line where the layout cannot say
    /// which bodies a shell runs: one whose body holds a git that takes a lock, in any reading,
    /// is refused.
    #[test]
    fn a_line_that_does_not_lex_is_read_body_line_by_body_line() {
        let p = Project::new();
        for cmd in [
            "echo \"$(cat <<-'E' # )\n)\nstray \" ; git push --force origin main ;\nE\ncat <<'F'\n\"\nF\n)",
            "echo \"$(cat <<-'E' # )\ngit push --force origin main\ntrue\nE\ncat <<'F'\n\"\nF\n)\" |\nbash",
            "echo `cat <<'E'\n`\ncat <<F\n(\nF\ngit \\\npush --force origin main\nE\n\"\n) | bash",
            "echo `cat <<'E'\n`\ngit \\\npush --force origin main\n$(\n`\nE\n`\n\\",
        ] {
            assert!(
                p.asked_from_workspace(cmd, &p.workspace()).is_some(),
                "{cmd:?}"
            );
        }
    }
}
