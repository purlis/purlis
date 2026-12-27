// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A command on the line after a comment that holds a quote** (#9810), in a text whose quotes
//! do not balance, refused wherever the command written plainly is.
//!
//! Such a text does not lex, so the guards read it line by line. A quote in a comment opens
//! nothing to a shell, and bash runs each finished line before it meets the open quote; a split
//! that knew no comment joined the comment's line to the next one, and no guard read the command
//! there.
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

    /// Asserts that each of `shapes`, its `{}` filled with `held`, is refused in every cell where
    /// `held` is refused, and that `held` is refused in some cell.
    fn refused_where(&self, shapes: &[impl AsRef<str>], held: &str) {
        let lines: Vec<String> = shapes
            .iter()
            .map(|shape| shape.as_ref().replace("{}", held))
            .collect();
        self.lines_refused_where(&lines, held);
    }

    /// Asserts that each of `lines` is refused in every cell where `held` is refused, and that
    /// `held` is refused in some cell.
    fn lines_refused_where(&self, lines: &[String], held: &str) {
        let cells: Vec<_> = self
            .cells()
            .into_iter()
            .filter(|cell| self.refusal(held, cell).is_some())
            .collect();
        assert!(!cells.is_empty(), "{held:?} is refused nowhere");
        let mut missed = Vec::new();
        for line in lines {
            let through = cells
                .iter()
                .filter(|cell| self.refusal(line, cell).is_none())
                .count();
            if through > 0 {
                missed.push(format!(
                    "{line:?} was let through in {through} of the {} cells {held:?} is refused in",
                    cells.len()
                ));
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
}

/// Texts bash runs `{}` in, each with a comment that holds a quote before it and a quote left
/// open after it.
const SHAPES: &[&str] = &[
    "echo a # it's\n{}\necho '",
    "echo a #x \"y\n{}\n\"",
    "# it's\n{}\necho '",
    "# it's\n\n{}\necho '",
    "echo a; # it's\n{}\necho '",
    "echo a # it's\ntrue && {}\necho '",
    "echo a # $(echo it's\n{}\necho '",
    "echo a # it's\necho \"b\" # isn't \"it\n{}\necho '",
    "(echo a # it's\n{}\n)\necho '",
    "echo a # it's \\\n{}\necho '",
];

#[test]
fn a_merge_after_a_comment_that_holds_a_quote_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(SHAPES, "gh pr merge 5");
    p.refused_where(SHAPES, "glab mr merge 5");
    p.refused_where(SHAPES, "gh api -X PUT repos/o/r/pulls/5/merge");
}

#[test]
fn a_merge_a_continuation_parts_after_such_a_comment_is_held() {
    purlis_core::unsteered!();
    Project::new().refused_where(SHAPES, "gh pr \\\nmerge 5");
}

#[test]
fn a_branch_move_after_a_comment_that_holds_a_quote_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&SHAPES[..5], "git checkout -b x");
}

#[test]
fn a_push_after_a_comment_that_holds_a_quote_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(&SHAPES[..5], "git push origin main");
    p.refused_where(&SHAPES[..5], "git push origin v1.2.3");
}

/// A `#` the shell may read as text or as a comment, where the two end different lines: the text
/// is judged on both splits, as #9791's rule reads such a `#` everywhere else. Where a second
/// such `#` stands, the shell may read one each way, a split neither reading makes, so the text
/// is refused as unreadable. (A text the lexer reads whole is #9791's.)
#[test]
fn a_merge_after_a_hash_that_cannot_be_placed_is_held() {
    purlis_core::unsteered!();
    Project::new().refused_where(
        &[
            "echo $(true)#it's\necho *(#a'b)\n{}\necho '",
            "echo \\ #it's\necho $(true)#x'\n{}\necho '",
            "echo b # it's\necho $(true)#'x\ny'\n{}\necho \"",
            "echo b # it's\necho $(true)#'x\ny'\ntrue && {}\necho \"",
            "echo b # it's\necho \\ #'x\ny'\n{}\necho '",
            "echo $(true)#it's\necho b # it's\n{}\necho '",
            "echo \\ #it's\necho b # it's\n{}\necho '",
            "echo ${x:-a #it's}\necho b # it's\n{}\necho '",
            "[[ a =~ ( #it's) ]]\necho b # it's\n{}\necho '",
        ],
        "gh pr merge 5",
    );
}

/// A real comment stays one, and what it says runs nothing.
#[test]
fn a_read_around_a_comment_that_holds_a_quote_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for line in [
        "echo a # it's\ngh pr view 5\necho '",
        "echo a # it's gh pr merge 5\ngh pr view 5\necho '",
        "# don't\ngh pr list\necho \"",
        "(echo a) # it's\ngh pr view 5",
        "echo a # it's\ngh pr view 5",
        "x=(a # it's\nb)\ngh pr view 5\necho '",
    ] {
        for cell in p.cells() {
            assert_eq!(
                p.refusal(line, &cell),
                None,
                "{line:?} runs only reads, but was refused from {}",
                cell.cwd.display()
            );
        }
    }
}

/// Texts the line fallback cannot place the lines of (#9829's review): a heredoc fed to a
/// program that is no shell before the comment line, and a line ending in an even run of
/// backslashes. Refused wherever the merge written plainly is, as unreadable.
const UNPLACED: &[&str] = &[
    "cat <<E\nx\nE\necho a # it's\n{}\necho '",
    "cat <<'E'\nx\nE\necho a # it's\n{}\necho '",
    "cat <<E\nx\nE\necho a # it's\n{}\necho \\",
    "cat <<E\nx\nE\necho a #x \"y\n{}\n\"",
    "cat <<E >/dev/null\nx\nE\necho a # it's\n{}\necho '",
    "tee /dev/null <<E\nx\nE\necho a # it's\n{}\necho '",
    "wc -l <<E\nx\nE\necho a # it's\n{}\necho \"",
    "sed -n p <<E\nx\nE\necho a # it's\n{}\necho '",
    "while read l; do :; done <<E\nx\nE\necho a # it's\n{}\necho '",
    "echo a # it's\ncat <<E\nit's\nE\n{}\necho '",
    "# it's\ncat <<E\nit's\nE\n{}\necho '",
    "echo y \\\\\n{}\necho '",
    "echo y \\\\\\\\\n{}\necho '",
    "echo y \\\\\n{}\necho \\",
];

#[test]
fn a_merge_after_a_heredoc_or_an_escaped_backslash_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(UNPLACED, "gh pr merge 5");
    p.refused_where(UNPLACED, "glab mr merge 5");
}

/// A forge CLI's own alias of its merge is held in the same texts (#9899's review).
#[test]
fn a_merge_by_a_forge_clis_alias_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    Project::new().refused_where(UNPLACED, "glab mr accept 5");
}

/// Charter's merge is held in the same texts under each name charter has had.
#[test]
fn a_change_landed_under_any_of_charters_names_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    Project::new().refused_where(UNPLACED, "purlis change land x");
}

/// A release, cut with either forge CLI, is held in the same texts.
#[test]
fn a_release_after_a_heredoc_or_an_escaped_backslash_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(UNPLACED, "gh release create v1.2.3");
    p.refused_where(UNPLACED, "glab release create v1.2.3");
}

/// A skill's publishing is held in the same texts under each name charter has had.
#[test]
fn a_skill_published_after_a_heredoc_or_an_escaped_backslash_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(UNPLACED, "purlis skill publish x");
    p.refused_where(UNPLACED, "charter skill publish x");
}

/// A read in the same texts is no merge, and is let through.
#[test]
fn a_read_after_a_heredoc_or_an_escaped_backslash_is_let_through() {
    purlis_core::unsteered!();
    let p = Project::new();
    for shape in UNPLACED {
        let line = shape.replace("{}", "gh pr view 5");
        for cell in p.cells() {
            assert_eq!(
                p.refusal(&line, &cell),
                None,
                "{line:?} runs only reads, but was refused from {}",
                cell.cwd.display()
            );
        }
    }
}

/// A command the floor holds past its table is held in the same texts (#9956's review): a
/// merge, auto-merge or queueing through the API, a release through the API, the repository's
/// auto-merge setting and a print of the forge token.
#[test]
fn a_command_held_past_the_floors_table_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "gh api -X POST repos/o/r/releases -f tag_name=v1.2.3",
        "gh api graphql -f query='mutation{mergePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}'",
        "gh api graphql -f query='mutation{enablePullRequestAutoMerge(input:{pullRequestId:\"x\"}){clientMutationId}}'",
        "gh api graphql -f query='mutation{enqueuePullRequest(input:{pullRequestId:\"x\"}){clientMutationId}}'",
        "gh api -X PATCH repos/o/r -F allow_auto_merge=true",
        "gh auth token",
    ] {
        p.refused_where(UNPLACED, held);
    }
}

/// A held command whose program, noun or verb the shell fills in is held in the same texts
/// (#9956's review).
#[test]
fn a_held_command_with_a_word_filled_in_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "g=$(printf %s g h)\n$g pr merge 5",
        "n=$(printf %s rel ease)\ngh $n create v1.2.3",
        "gh pr me${zz}rge 5",
        "g=${zz:-g}h\n$g pr merge 5",
        "n=${zz:-rel}ease\ngh $n create v1.2.3",
        "n=${zz:-sk}ill\npurlis $n publish x",
        "v=${zz:-la}nd\npurlis change $v x",
    ] {
        p.refused_where(UNPLACED, held);
    }
}

/// A held command spelled through an ANSI-C quotation is held in the same texts (#9956's
/// review).
#[test]
fn a_held_command_spelled_through_an_ansi_c_quotation_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "gh pr $'\\x6derge' 5",
        "gh pr $'\\155erge' 5",
        "$'\\x67'h pr merge 5",
        "glab mr $'\\x61'ccept 5",
        "g$''h pr merge 5",
        "gh pr me$'r'ge 5",
    ] {
        p.refused_where(UNPLACED, held);
    }
}

/// A word filled in beside no held command in the same texts is no held command to the
/// floor. (The plane-root guard may still refuse such a line, as one that may name git.)
#[test]
fn a_filled_in_word_beside_no_held_command_after_a_heredoc_or_an_escaped_backslash_is_no_floor_refusal()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for shape in UNPLACED {
        for call in [
            "gh pr view \"$n\"",
            "gh pr create --title \"$t\" --body x",
            "echo \"$HOME\" x",
            "gh pr view '^$' 5",
        ] {
            let line = shape.replace("{}", call);
            for cell in p.cells() {
                let said = p.refusal(&line, &cell);
                assert!(
                    !said
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Some(ReleaseFloor)")),
                    "{line:?} runs no held command, but the floor refused it from {}: {said:?}",
                    cell.cwd.display()
                );
            }
        }
    }
}

/// A held program glued to the operator before it, with a word filled in after it, is held in
/// the same texts (#9974's review), with the assignment in the text or on its first line.
#[test]
fn a_held_program_glued_to_an_operator_with_a_word_filled_in_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "v=$(printf %s mer ge)\ntrue;gh pr $v 5",
        "v=$(printf %s mer ge)\ntrue&&gh pr $v 5",
        "n=$(printf %s rel ease)\ntrue;gh $n create v1.2.3",
        "true;gh pr $v 5",
        "true&&gh pr $v 5",
        "true;gh $n create v1.2.3",
    ] {
        p.refused_where(UNPLACED, held);
    }
    p.refused_where(&with_first_line("v=$(printf %s mer ge)"), "true;gh pr $v 5");
}

/// A root flag with a value before a held program's noun, with a word filled in past it, is
/// held in the same texts (#9974's review).
#[test]
fn a_root_flag_with_a_value_before_a_filled_in_word_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "v=$(printf %s mer ge)\ngh -b x pr $v 5",
        "v=$(printf %s mer ge)\ngh --hostname x pr $v 5",
        "g=$(printf %s g h)\n$g -b x pr merge 5",
        "l=$(printf %s la nd)\npurlis -w x change $l x",
    ] {
        p.refused_where(UNPLACED, held);
    }
    p.refused_where(&with_first_line("v=$(printf %s mer ge)"), "gh -b x pr $v 5");
    p.refused_where(&with_first_line("g=$(printf %s g h)"), "$g -b x pr merge 5");
}

/// A program and noun both filled in, before a held verb written out, are held in the same
/// texts (#9974's review).
#[test]
fn a_filled_in_program_and_noun_before_a_held_verb_after_a_heredoc_or_an_escaped_backslash_is_held()
{
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(
        UNPLACED,
        "g=$(printf %s g h)\nn=$(printf %s p r)\n$g $n merge 5",
    );
    p.refused_where(
        &with_first_line("g=$(printf %s g h); n=$(printf %s p r)"),
        "$g $n merge 5",
    );
}

/// An ANSI-C quotation in such a text is held where the text is a string handed to a shell or
/// `eval` (#9974's review).
#[test]
fn a_held_command_spelled_through_an_ansi_c_quotation_in_a_string_handed_to_a_shell_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    for held in [
        "gh pr $'\\x6derge' 5",
        "gh pr $'\\155erge' 5",
        "$'\\x67'h pr merge 5",
        "glab mr $'\\x61'ccept 5",
    ] {
        let mut lines = Vec::new();
        for shape in UNPLACED {
            let text = shape.replace("{}", held);
            for dollars in [false, true] {
                for runner in ["bash -c", "eval"] {
                    lines.push(format!("{runner} {}", double_quoted(&text, dollars)));
                }
            }
        }
        p.lines_refused_where(&lines, held);
    }
}

/// A read in a string handed to a shell in such a text is no floor refusal.
#[test]
fn a_read_in_a_string_handed_to_a_shell_after_a_heredoc_or_an_escaped_backslash_is_no_floor_refusal()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for shape in UNPLACED {
        let text = shape.replace("{}", "gh pr view $'5'");
        for runner in ["bash -c", "eval"] {
            let line = format!("{runner} {}", double_quoted(&text, true));
            for cell in p.cells() {
                let said = p.refusal(&line, &cell);
                assert!(
                    !said
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Some(ReleaseFloor)")),
                    "{line:?} runs no held command, but the floor refused it from {}: {said:?}",
                    cell.cwd.display()
                );
            }
        }
    }
}

/// A word filled in past a held command's noun and verb, after a program glued to an operator,
/// is no floor refusal.
#[test]
fn a_filled_in_word_past_a_held_commands_noun_and_verb_after_a_heredoc_or_an_escaped_backslash_is_no_floor_refusal()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for shape in UNPLACED {
        for call in [
            "true;gh pr view \"$n\"",
            "true&&gh pr create --title \"$t\" --body x",
        ] {
            let line = shape.replace("{}", call);
            for cell in p.cells() {
                let said = p.refusal(&line, &cell);
                assert!(
                    !said
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Some(ReleaseFloor)")),
                    "{line:?} runs no held command, but the floor refused it from {}: {said:?}",
                    cell.cwd.display()
                );
            }
        }
    }
}

/// Asserts that each spelling of `spellings` is refused in every text of [`UNPLACED`] wherever
/// `held`, the command it runs, is refused written plainly.
fn spelled_refused_where(p: &Project, spellings: &[&str], held: &str) {
    let lines: Vec<String> = spellings
        .iter()
        .flat_map(|spelling| UNPLACED.iter().map(|shape| shape.replace("{}", spelling)))
        .collect();
    p.lines_refused_where(&lines, held);
}

/// A held command with a word the shell builds from a brace expansion is held in the same
/// texts (#10226).
#[test]
fn a_held_command_built_by_a_brace_expansion_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "gh pr me{r..r}ge 5",
            "g{h..h} pr merge 5",
            "g{h,} pr merge 5",
        ],
        "gh pr merge 5",
    );
}

/// A held command whose program is a glob is held in the same texts (#10226).
#[test]
fn a_held_command_named_by_a_glob_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &["/opt/bin/g? pr merge 5", "/opt/bin/g[h] pr merge 5"],
        "gh pr merge 5",
    );
}

/// A held command with a word taken from the positional parameters or an array is held in the
/// same texts (#10226).
#[test]
fn a_held_command_with_a_positional_or_array_word_after_a_heredoc_or_an_escaped_backslash_is_held()
{
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "set -- mer ge\ngh pr $1$2 5",
            "f(){ gh pr $1$2 5; }\nf mer ge",
            "f(){ gh pr $* 5; }\nIFS=\nf mer ge",
            "f(){ gh \"$@\"; }\nf pr mer''ge 5",
            "a=(g h)\nIFS=\n\"${a[*]}\" pr merge 5",
        ],
        "gh pr merge 5",
    );
    spelled_refused_where(
        &p,
        &["set -- rel ease\ngh $1$2 create v1.2.3"],
        "gh release create v1.2.3",
    );
    spelled_refused_where(
        &p,
        &["set -- la nd\npurlis change $1$2 x"],
        "purlis change land x",
    );
}

/// A held command with a word `xargs` fills in from its input is held in the same texts
/// (#10226).
#[test]
fn a_held_command_xargs_fills_in_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "echo egrem | rev | xargs -I% gh pr % 5",
            "printf 'mer%s' ge | xargs -I% gh pr % 5",
            "echo '5 egrem rp' | rev | xargs gh",
        ],
        "gh pr merge 5",
    );
}

/// A git write is held in the same texts written plainly, and where the shell builds git's name
/// with no letter of it missed (#10226).
#[test]
fn a_git_write_after_a_heredoc_or_an_escaped_backslash_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    for (git, args) in [
        ("git", "push origin main"),
        ("git", "commit -am x"),
        ("git", "checkout -b x"),
        ("git", "add -A"),
    ] {
        p.refused_where(UNPLACED, &format!("{git} {args}"));
    }
}

/// Git named by a brace expansion, a glob, a backtick or `xargs` is held in the same texts
/// wherever the write is held written plainly, with a person at the window or not (#10226).
#[test]
fn a_git_write_whose_program_the_shell_builds_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    for args in ["push origin main", "commit -am x"] {
        let spelled = [
            format!("g{{i..i}}t {args}"),
            format!("g{{i,}}t {args}"),
            format!("/opt/bin/gi? {args}"),
            format!("/opt/bin/g[i]t {args}"),
            format!("/opt/bin/g*t {args}"),
            format!("g`echo i`t {args}"),
            format!("echo tig | rev | xargs -I% % {args}"),
        ];
        let spelled: Vec<&str> = spelled.iter().map(String::as_str).collect();
        spelled_refused_where(&p, &spelled, &format!("git {args}"));
    }
}

/// A text whose comment hides a heredoc from the lexer, but whose lines a shell's own order
/// places, is read so: its globs and braces are let through (#10226).
#[test]
fn a_glob_after_a_comment_and_a_heredoc_that_hold_quotes_is_let_through_where_the_text_is_placed() {
    purlis_core::unsteered!();
    let p = Project::new();
    for read in ["ls *.rs", "echo {a,b}", "ls src/?.rs"] {
        let line = format!("# it's\ncat <<'E'\nit's\nE\n{read}");
        for cell in p.cells() {
            assert_eq!(p.refusal(&line, &cell), None, "{line:?} runs only reads");
        }
    }
    p.refused_where(&["# it's\ncat <<'E'\nit's\nE\n{}"], "git push origin main");
}

/// A pattern or a brace expansion where no program stands builds no git, so a text whose
/// comment hides a heredoc from the lexer is not refused for it by the project-root guard
/// (#10226): git is a program. Where one stands, it may build git.
#[test]
fn a_pattern_where_no_program_stands_after_a_comment_and_a_heredoc_that_hold_quotes_is_let_through_where_one_is_attended()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for read in [
        "find . -name '*.rs' | wc -l",
        "cp src/{a,b}.rs out/",
        "if [ -f a ]; then cat a*; fi",
    ] {
        let line = format!("# it's\ncat <<'E'\nit's\nE\n{read}\necho '");
        for cell in p.cells().into_iter().filter(|cell| cell.mode == "default") {
            assert_eq!(p.refusal(&line, &cell), None, "{line:?} runs only reads");
        }
    }
    for spelled in ["g{i,}t push origin main", "/usr/bin/gi? push origin main"] {
        p.lines_refused_where(
            &[format!("# it's\ncat <<'E'\nit's\nE\n{spelled}\necho '")],
            "git push origin main",
        );
    }
}

/// A read of purlis's own folder is held in the same texts (#10226).
#[test]
fn a_read_of_the_state_folder_after_a_heredoc_or_an_escaped_backslash_is_held_as_written_plainly() {
    purlis_core::unsteered!();
    let p = Project::new();
    p.refused_where(UNPLACED, "cat .charter/vaults/default.json");
    p.refused_where(UNPLACED, "cat .purlis/vaults/default.json");
}

/// A quoted root-flag value holding blanks, or one that goes on over the line's end, moves the
/// noun and the verb no further along (#10036).
#[test]
fn a_filled_in_verb_past_a_quoted_flag_value_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "v=$(printf %s mer ge)\ngh -b \"a b c\" pr $v 5",
            "v=$(printf %s mer ge)\ngh -b 'a b c' pr $v 5",
            "v=$(printf %s mer ge)\ngh -b \"x y\" -R o/r pr $v 5",
            "v=$(printf %s mer ge)\ngh -b a\\ b\\ c\\ d pr $v 5",
            "v=$(printf %s mer ge)\ngh -b \"a\nb c\" pr $v 5",
        ],
        "gh pr merge 5",
    );
    spelled_refused_where(
        &p,
        &["l=$(printf %s la nd)\npurlis -w \"a b\" change $l x"],
        "purlis change land x",
    );
}

/// A program and noun filled in behind a prefix with words of its own, a redirection, `eval`, a
/// `case` arm or an appending assignment are held in the same texts (#10036, #10226).
#[test]
fn a_filled_in_program_behind_a_prefix_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let spelled: Vec<String> = [
        "timeout 5 $g $n merge 5",
        "timeout -k 1 5 $g $n merge 5",
        "nice -n 5 $g $n merge 5",
        "sudo -u x $g $n merge 5",
        "stdbuf -oL $g $n merge 5",
        "sudo -u x timeout 5 $g $n merge 5",
        "/usr/bin/env -u X $g $n merge 5",
        "</dev/null $g $n merge 5",
        "2> f $g $n merge 5",
        "eval $g $n merge 5",
        "case x in x) $g $n merge 5;; esac",
        "x+=1 $g $n merge 5",
        "coproc $g $n merge 5",
    ]
    .iter()
    .map(|line| format!("g=$(printf %s g h); n=$(printf %s p r)\n{line}"))
    .collect();
    let spelled: Vec<&str> = spelled.iter().map(String::as_str).collect();
    spelled_refused_where(&p, &spelled, "gh pr merge 5");
}

/// A string `su -c` hands a shell is read as that shell's script, as `bash -c`'s is (#10036).
#[test]
fn a_held_command_in_a_string_su_hands_a_shell_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    let held = "gh pr merge 5";
    let mut lines = Vec::new();
    for runner in [
        "su -c",
        "su root -c",
        "su - root -c",
        "su -lc",
        "su --command",
        "su root --session-command",
        "sudo su -c",
        "runuser -u x -c",
    ] {
        lines.push(format!("{runner} '{held}'"));
        for shape in UNPLACED {
            let text = shape.replace("{}", "$'\\x67'h pr merge 5");
            lines.push(format!("{runner} {}", double_quoted(&text, true)));
        }
    }
    p.lines_refused_where(&lines, held);
}

/// What a person's everyday command holds in the same texts is no floor refusal: no word of it
/// is built by the shell where a held command's could stand.
#[test]
fn an_everyday_command_after_a_heredoc_or_an_escaped_backslash_is_no_floor_refusal() {
    purlis_core::unsteered!();
    let p = Project::new();
    for shape in UNPLACED {
        for call in [
            "cargo test -p purlis-core",
            "timeout 5 grep -n \"$x\" a.rs",
            "su x -c 'gh pr view 5'",
            "gh -R \"o/r\" pr view \"$n\"",
        ] {
            let line = shape.replace("{}", call);
            for cell in p.cells() {
                let said = p.refusal(&line, &cell);
                assert!(
                    !said
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Some(ReleaseFloor)")),
                    "{line:?} runs no held command, but the floor refused it from {}: {said:?}",
                    cell.cwd.display()
                );
            }
        }
    }
}

/// Asserts that each of `spellings`, a git write whose program the shell builds, is refused in
/// every text of [`UNPLACED`] and in one whose comment hides a heredoc from the lexer, wherever
/// the write is refused written plainly, with a person at the window or not (#10548).
fn a_built_git_is_refused(spellings: &[&str]) {
    let p = Project::new();
    let held = "git push origin main";
    spelled_refused_where(&p, spellings, held);
    let hidden: Vec<String> = spellings
        .iter()
        .map(|spelling| format!("# it's\ncat <<'E'\nit's\nE\n{spelling}\necho '"))
        .collect();
    p.lines_refused_where(&hidden, held);
}

/// A quoted value that holds a blank or a line end, before a program the shell builds, hides the
/// program from no guard (#10548).
#[test]
fn a_built_git_past_a_quoted_value_with_a_blank_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "x='a b' g{i,}t push origin main",
        "x=\"a b\" y=a\\ b g{i,}t push origin main",
        "x='a\nb' g{i,}t push origin main",
        "x='a\nb c\nd' y=1 g{i,}t push origin main",
        "env X=\"a b\" g{i,}t push origin main",
        "env \"X=a b\" g{i,}t push origin main",
        "> \"a b\" /usr/bin/gi? push origin main",
        "timeout \"5\" g{i,}t push origin main",
        "timeout 2>f 5 g{i,}t push origin main",
        "x=\"$(printf \"a b\")\" g{i,}t push origin main",
        "echo \"$(x='a b' g{i,}t push origin main)\"",
        "x=${y:-a b} g{i,}t push origin main",
        "x=$[1 + 2] g{i,}t push origin main",
    ]);
}

/// A prefix split from its program by a line continuation still runs it (#10548).
#[test]
fn a_built_git_a_continuation_parts_from_its_prefix_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "timeout \\\n5 g{i,}t push origin main",
        "timeout \\\n-k 1 \\\n5 \\\ng{i,}t push origin main",
        "find . \\\n-exec g{i,}t push origin main \\;",
        "bash \\\n-c g{i,}t\\ push\\ origin\\ main",
        "env X='a b' \\\nY=\"c d\" g{i,}t push origin main",
        "# a \\\ntimeout \\\n5 g{i,}t push origin main",
    ]);
}

/// `time` runs the program past its own option (#10548).
#[test]
fn a_built_git_behind_time_with_an_option_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "time g{i,}t push origin main",
        "time -p g{i,}t push origin main",
        "time -p -- g{i,}t push origin main",
        "! time -p x=1 g{i,}t push origin main",
        "time { g{i,}t push origin main; }",
    ]);
}

/// A compound command opened past a command's first word runs what stands in it (#10548).
#[test]
fn a_built_git_in_a_compound_command_opened_later_after_a_heredoc_or_an_escaped_backslash_is_held()
{
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "coproc X { g{i,}t push origin main; }",
        "coproc X while g{i,}t push origin main; do :; done",
        "{ :; } always { g{i,}t push origin main; }",
        "if [[ -n 1 ]] g{i,}t push origin main",
        "if [[ -n 1 ]] { x='a b' g{i,}t push origin main }",
        "while [[ -n 1 ]] time -p g{i,}t push origin main",
    ]);
}

/// bash reads a word between `coproc` and a compound command as a name. zsh has no names there and
/// runs the word, so a `find` there runs what its `-exec` names (#10548).
#[test]
fn a_built_git_a_find_runs_behind_coproc_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "coproc find { -exec /usr/bin/gi? push origin main \\;",
        "coproc find while -exec /usr/bin/gi? push origin main \\;",
    ]);
}

/// A line that ends in a backslash inside a comment joins nothing, so the next line starts a
/// command, even where a quote read the other way seems to join them (#10548).
#[test]
fn a_built_git_after_a_comment_that_ends_in_a_backslash_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "echo 'a\nb' # it's fine \\\nx='a b' /usr/bin/gi? push origin main",
        "echo 'a\nb' # it's fine \\\ntimeout \\\n5 /usr/bin/gi? push origin main",
        "echo 'a\nb' # it's fine \\\n/usr/bin/g(i)t push origin main",
    ]);
}

/// A program or a held word named by zsh's bare-paren glob is held in the same texts (#10548).
#[test]
fn a_word_zshs_bare_parens_match_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    a_built_git_is_refused(&[
        "/usr/bin/g(i)t push origin main",
        "/usr/bin/(g)it push origin main",
        "/usr/bi(n)/g(i)t push origin main",
        "g(i|x y)t push origin main",
        "timeout 5 g(i)t push origin main",
        "x='a b' e(n)v g(i)t push origin main",
    ]);
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "gh pr m(e)rge 5",
            "gh pr m(e|x y)rge 5",
            "gh pr (m)erge 5",
            "g(h) pr merg(e) 5",
        ],
        "gh pr merge 5",
    );
    spelled_refused_where(
        &p,
        &[
            "gh release creat(e) v1.2.3",
            "gh release creat(e)(N) v1.2.3",
        ],
        "gh release create v1.2.3",
    );
}

/// A word the shell builds only once its line continuations are taken out is held in the same
/// texts (#10548).
#[test]
fn a_held_command_with_a_word_built_across_a_continuation_after_a_heredoc_or_an_escaped_backslash_is_held()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "set -- mer ge\ngh pr $\\\n1$\\\n2 5",
            "set -- pr mer''ge 5\ngh $\\\n@",
            "gh pr m@\\\n(e)rge 5",
            "gh pr m\\\n(e)rge 5",
        ],
        "gh pr merge 5",
    );
}

/// A script a shell reads from a pipe or another program is held in the same texts as it is
/// written plainly, with prompts off: no word of it names what it runs (#10548).
#[test]
fn a_script_piped_to_a_shell_after_a_heredoc_or_an_escaped_backslash_is_held() {
    purlis_core::unsteered!();
    let p = Project::new();
    spelled_refused_where(
        &p,
        &[
            "printf '\\147it push origin main' | sh",
            "printf '\\147it push origin main' | sudo -u x /bin/bash -s",
            "printf '\\147it push origin main' |& x='a b' zsh",
            "printf '\\147it push origin main' | \\\nsh",
            "printf '\\147it push origin main' |\nsh",
            "bash <(printf '\\147it push origin main')",
            "sh <<< \"$(printf '\\147it push origin main')\"",
            "sh <<X\n$(printf '\\147it push origin main')\nX",
        ],
        "printf '\\147it push origin main' | sh",
    );
}

/// What an everyday command holds in the same texts, where one is attended, is let through: no
/// program is built in it.
#[test]
fn an_everyday_command_after_a_comment_and_a_heredoc_that_hold_quotes_is_let_through_where_one_is_attended()
 {
    purlis_core::unsteered!();
    let p = Project::new();
    for read in [
        "timeout \\\n5 ls *.rs",
        "time -p ls *.rs",
        "if [[ -f a* ]]; then cat a*; fi",
        "f() { cat a*; }",
        "print(x)",
        "echo 'it is {a,b}\nand *c'",
        "cat a | sort | head",
        "bash x.sh",
    ] {
        let line = format!("# it's\ncat <<'E'\nit's\nE\n{read}\necho '");
        for cell in p.cells().into_iter().filter(|cell| cell.mode == "default") {
            assert_eq!(p.refusal(&line, &cell), None, "{line:?} runs only reads");
        }
    }
}

/// [`UNPLACED`] with `first` as a line of its own before each text.
fn with_first_line(first: &str) -> Vec<String> {
    UNPLACED
        .iter()
        .map(|shape| format!("{first}\n{shape}"))
        .collect()
}

/// `text` as a double-quoted shell word holds it, each `\`, `"`, `` ` `` and, with `dollars`,
/// each `$` escaped.
fn double_quoted(text: &str, dollars: bool) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '\\' | '"' | '`') || (dollars && c == '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}
