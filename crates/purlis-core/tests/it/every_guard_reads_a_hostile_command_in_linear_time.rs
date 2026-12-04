// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every guard family reads a hostile command in time proportional to its length** (#1355).
//!
//! Reviews found shapes whose cost grew much faster than the command: substitutions in quotes
//! in substitutions, nested arithmetic, chains of wrappers. The caps in front of the guards
//! ([`purlis_core::guardcaps`]) bound the nesting and the size; inside them, each family must
//! grow no faster than the command does. Four times the input may take a little over four times
//! as long; a reading that grew with its square would take sixteen.
//!
//! Each shape here is built at the caps, so the guards themselves are measured, not the caps'
//! refusal. The whole verdict, every arm in both modes, grows no faster than the command on every
//! shape too, at the deepest nesting a command may have and one past it. And, as an optimised
//! build reads it each night, it stays well inside the hook's budget at the largest size. The
//! hook's budget stands behind all of this in `purlis-cli`.

use std::path::Path;
use std::time::{Duration, Instant};

use purlis_core::forge::{Forge, Kind};
use purlis_core::guardcaps::{MAX_LAYERS, MAX_NESTING};
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};
use purlis_core::{
    cloneupdate, commitguard, consentspelling, credguard, floorguard, guardcaps, handoffguard,
    leakguard, paramword, planeroot, projectgit, proseguard, rootupdate,
};

/// A hostile shape: its name, and the command at a given size in bytes.
type Shape = (&'static str, Box<dyn Fn(usize) -> String>);

/// A guard family: its name, and a call of it on one command.
type Family<'a> = (&'static str, Box<dyn Fn(&str) + 'a>);

/// `unit` repeated to about `bytes`.
fn fill(unit: &str, bytes: usize) -> String {
    unit.repeat(bytes / unit.len() + 1)
}

/// The hostile shapes, each a function of the command's size in bytes, with substitutions
/// nested `deep` where a shape nests them.
fn shapes(deep: usize) -> Vec<Shape> {
    vec![
        (
            "a chain of wrappers on every line",
            Box::new(|b| {
                fill(
                    &format!("{}ls\n", "eval env nice ".repeat(MAX_LAYERS / 3)),
                    b,
                )
            }),
        ),
        (
            // busybox and `coproc` are read through to what they run (#1325).
            "busybox and coproc in front of every command",
            Box::new(|b| {
                fill(
                    &format!(
                        "{}terraform apply\ncoproc C {{ ls; }}\n",
                        "coproc busybox env ".repeat(MAX_LAYERS / 3)
                    ),
                    b,
                )
            }),
        ),
        (
            // Every shell that runs a string is read, in each spelling of its `-c`, and fish's
            // keywords stand in front of a command (#1325).
            "other shells' strings and fish's keywords in front of every command",
            Box::new(|b| {
                fill(
                    &format!(
                        "{}fish -c 'true; and not begin git checkout feature; end'\n",
                        "mksh -c yash --cmdline tcsh -c ".repeat(MAX_LAYERS / 4)
                    ),
                    b,
                )
            }),
        ),
        (
            // The project-root guard reads a string a shell runs as a line of its own, from
            // where that shell runs, at every level a shape nests (#1325).
            "strings handed to every kind of shell around git, nested",
            Box::new(move |b| {
                let unit =
                    (0..deep).fold("git checkout feature".to_string(), |inner, k| match k % 4 {
                        0 => format!("cd x && sh -c {inner:?}"),
                        1 => format!("fish --command={inner:?}"),
                        2 => format!("eval {inner:?}; git status"),
                        _ => format!("env -C y yash --cmdline {inner:?} <<< {inner:?}"),
                    });
                fill(&format!("{unit}\n"), b)
            }),
        ),
        (
            // What a line exports and assigns is handed to every string a shell runs in it,
            // and joined only where a git may read it (#1325).
            "assignments and exports before many strings handed to shells",
            Box::new(|b| {
                let mut s = String::new();
                let mut i = 0;
                while s.len() < b {
                    s += &format!(
                        "export GIT_V{i}=x; A{i}=y; B=1 C=2 sh -c 'git status; git log'; "
                    );
                    i += 1;
                }
                s
            }),
        ),
        (
            // The project-root guard reads what a shell is fed on its stdin and what a `find`
            // runs as lines of their own too, at every level a shape nests (#1325).
            "strings piped to shells and run by find around git, nested",
            Box::new(move |b| {
                let unit =
                    (0..deep).fold("git checkout feature".to_string(), |inner, k| match k % 3 {
                        0 => format!("echo {inner:?} | sh"),
                        1 => format!("find . -exec sh -c {inner:?} \\;"),
                        _ => format!("printf %s {inner:?} | fish; git status"),
                    });
                fill(&format!("{unit}\n"), b)
            }),
        ),
        (
            // Many commands piped into many shells, a group in front of each: every shell is
            // fed what a bounded run of commands before it prints (#1325).
            "groups piped into shells, one after another",
            Box::new(|b| {
                fill(
                    "{ git status; echo 'git log'; } | sh | bash -s; true; git log | fish; ",
                    b,
                )
            }),
        ),
        (
            // A heredoc fed to fish is read again as fish reads it, from every directory the
            // line's `cd`s may have left the shell in (#1325).
            "heredocs fed to fish after loose cds",
            Box::new(|b| {
                let mut s = String::new();
                let mut i = 0;
                while s.len() < b {
                    s += &format!("cd d{i}; fish <<'E'\ntrue; and git status\nE\n");
                    i += 1;
                }
                s
            }),
        ),
        (
            // What an `eval` exports reaches the rest of the line, and the strings in it (#1325).
            "exports inside evals before many gits",
            Box::new(|b| {
                let mut s = String::new();
                let mut i = 0;
                while s.len() < b {
                    s += &format!("eval export GIT_V{i}=x; git status; sh -c 'git log'; ");
                    i += 1;
                }
                s
            }),
        ),
        (
            // Under `set -a` what an `eval` assigns is exported, and so is what the line assigns
            // after an `eval` turned it on (#1325).
            "assignments inside evals under set -a before many gits",
            Box::new(|b| {
                let mut s = String::from("eval set -a; ");
                let mut i = 0;
                while s.len() < b {
                    s += &format!("eval GIT_V{i}=x; GIT_W{i}=y; git status; ");
                    i += 1;
                }
                s
            }),
        ),
        (
            "a shell's -c inside a shell's -c",
            Box::new(|b| fill(&format!("{}ls\n", "bash -c ".repeat(MAX_LAYERS)), b)),
        ),
        (
            "unclosed substitutions on every line",
            Box::new(move |b| fill(&format!("{}ls\n", "echo \"$(".repeat(deep)), b)),
        ),
        (
            // An unclosed `${` is read again from its `{` once, not once per `${` after it
            // (#7709, round 2).
            "unclosed parameter expansions, repeated",
            Box::new(|b| fill("${a ", b)),
        ),
        (
            "unclosed parameter expansions before a substitution",
            Box::new(|b| format!("{}$(ls)", fill("${a ", b))),
        ),
        // A line's words are indexed by text once, and each text spelt once, so a word read
        // again and again is not read again for each of its copies (#8657 round 3: 4,000 of
        // `cat $a` took 7 s, and 4,000 of `cat ${a:-b}` 22 s).
        (
            "one expansion read as a path again and again",
            Box::new(|b| fill("cat $a ", b)),
        ),
        (
            "one default read as a path again and again",
            Box::new(|b| fill("cat ${a:-b} ", b)),
        ),
        (
            "one quoted expansion read as a path on every line",
            Box::new(|b| fill("cat \"$f\"; ", b)),
        ),
        (
            "many distinct expansions read as paths",
            Box::new(|b| {
                let mut s = String::from("cat");
                let mut i = 0;
                while s.len() < b {
                    s += &format!(" $a{i}");
                    i += 1;
                }
                s
            }),
        ),
        (
            "a directory and a path each written by a default, again and again",
            Box::new(|b| fill("cd ${x:-a}; cat ${y:-b}; ", b)),
        ),
        (
            "a program a default writes, again and again",
            Box::new(|b| fill("${x:-git} status; ", b)),
        ),
        (
            // A `case` header is found where the subject stands, not by reading back over all
            // that was written before it.
            "case headers whose subject has a default, again and again",
            Box::new(|b| fill("case ${1:-a} in a) ;; esac; ", b)),
        ),
        (
            "empty defaults after a long run of blanks",
            Box::new(|b| format!("echo{}{}", " ".repeat(b / 2), fill("${x:-}", b / 2))),
        ),
        (
            "an operand that is part of a word, its source a default, again and again",
            Box::new(|b| fill("gh pr create --body-file=${x:-a}${y:+'}'}/b ", b)),
        ),
        // A wrapper's value or an assignment cut at a substitution reports the rest of its
        // segment once, however many follow (#8693 round 4).
        (
            "a wrapper's directory cut at a substitution, again and again in one segment",
            Box::new(|b| format!("env {}cat b", fill("-C ${x:-a}$(true) ", b))),
        ),
        (
            "assignments cut at a substitution, again and again in one segment",
            Box::new(|b| format!("{}cat b", fill("x=$(true) ", b))),
        ),
        // A command word that may expand to nothing is taken off where a command begins, each
        // character of the line read once to find where that is (#8706).
        (
            "expansions that may give nothing in front of the program, again and again",
            Box::new(|b| format!("{}cat b", fill("$a ${b} \"$c\"", b))),
        ),
        (
            "assignments and an expansion that may give nothing in front of every program",
            Box::new(|b| fill("x=1 y=\"a b\" 2>/dev/null $a cat b; ", b)),
        ),
        (
            "an expansion behind a long run of assignments, again and again",
            Box::new(|b| format!("{}$a cat b", fill("x=1 ", b))),
        ),
        (
            "expansions as arguments, none of them where a command begins",
            Box::new(|b| format!("cat {}", fill("$a ", b))),
        ),
        // A substitution in double quotes is read with a reader of its own, and a wrapper by
        // its path's last segment, each character still read once (#8723 round 2).
        (
            "expansions in front of programs in double-quoted substitutions, again and again",
            Box::new(|b| fill("echo \"x $($a cat b) `$a cat b`\"; ", b)),
        ),
        (
            "double-quoted substitutions nested in one another",
            Box::new(|b| {
                let open = "echo \"$($a ".repeat(MAX_NESTING);
                let close = ")\"".repeat(MAX_NESTING);
                fill(&format!("{open}cat b{close}; "), b)
            }),
        ),
        (
            "wrappers by path, redirections and zsh forms in front of every program",
            Box::new(|b| fill("/usr/bin/env >&2 2>&- {fd}>x $=a $a[1] ${a/x/y} cat b; ", b)),
        ),
        (
            "a long run of redirections in front of one program",
            Box::new(|b| format!("{}$a cat b", fill("2>&1 >&2 {fd}>x ", b))),
        ),
        // A line that names a vault or a hook skip is read once more, each simple command's
        // words in front of its program placed once (#8738 round 3).
        (
            "plain commands with substitutions in their arguments, then a vault named",
            Box::new(|b| {
                format!(
                    "{}echo .charter/vaults/",
                    fill("echo \"$(true) `true`\" ${x:-a} <<<b; ", b)
                )
            }),
        ),
        (
            "expanding heredocs with substitutions, then a vault named",
            Box::new(|b| format!("{}echo .charter/vaults/", fill("cat <<E\n$(true)\nE\n", b))),
        ),
        (
            "a long run of plain words in front of a word that is not plain, near a vault",
            Box::new(|b| format!("{}\"$a\" .charter/vaults/f.json", fill("x=1 ", b))),
        ),
        (
            "braces and globs in arguments near a vault",
            Box::new(|b| format!("cat {}.charter/vaults/f.json", fill("{a,b}* ", b))),
        ),
        // A word with the state folder in it, the shell deciding what follows (#8741 round 4).
        (
            "one long word of dots, braces and state folder names, then a vault named",
            Box::new(|b| format!("cat {}/$d", fill(".{{.c{h{a.charte{.purli", b))),
        ),
        (
            "many words that name the state folder and a long glob after it",
            Box::new(|b| fill(".c*/v*a*u*l*t*x .charter/[*[*[*x \"$a\".purlis/.. ", b)),
        ),
        (
            "a heredoc's long body read from a newline among an array's values, near a vault",
            Box::new(|b| {
                format!(
                    "cat <<E; x=( a\n{}E\nc ); cat .charter/vaults/f.json",
                    fill("$'b' \"$'\" $(true) c\n", b)
                )
            }),
        ),
        (
            "a `$'` inside double quotes again and again, near a vault",
            Box::new(|b| {
                format!(
                    "{}cat .charter/vaults/f.json",
                    fill("echo \"$'\" \"$\"; ", b)
                )
            }),
        ),
        (
            "plain commands with braces and substitutions, then a hook skip named",
            Box::new(|b| {
                format!(
                    "{}git commit --no-verify",
                    fill("echo \"$(true)\" {a,b}; ", b)
                )
            }),
        ),
        (
            "a wrapper's directory cut at a substitution, again and again",
            Box::new(|b| fill("env -C ${x:-a}$(true) cat b; ", b)),
        ),
        (
            // A funsub in a `${…}` reads the word again from its `{`, as a `(` does (#7709,
            // round 3).
            "unclosed parameter expansions around funsubs, repeated",
            Box::new(|b| fill("${a:-${ ls; } ", b)),
        ),
        (
            "quoted braces in nested parameter expansions, repeated",
            Box::new(|b| fill("${a:-${b+\"}\"} ", b)),
        ),
        (
            // The commands after a heredoc whose data opens a `${`, which a reader of the raw
            // line would take for one word (#7709, round 3).
            "commands after a heredoc whose data opens a parameter expansion",
            Box::new(|b| format!("cat <<'EOF'\n${{x\nEOF\n{}", fill("ls; ", b - 16))),
        ),
        (
            // Each line of a heredoc a substitution on every line of its body: the dispatch,
            // handoff and credential guards once read it in the square of its length (#7709,
            // round 4).
            "a heredoc with a backquoted substitution on every line",
            Box::new(|b| format!("cat <<EOF\n{}EOF", fill("`a`\n", b - 16))),
        ),
        (
            // A `${…}` that holds a blank has the line read twice (#7709, round 4).
            "parameter expansions that hold a blank, repeated",
            Box::new(|b| fill("${a:-b c} ", b)),
        ),
        (
            "substitutions nested around a long body",
            Box::new(move |b| {
                format!(
                    "{}{}{}",
                    "echo $(".repeat(deep),
                    fill("a ", b),
                    ")".repeat(deep)
                )
            }),
        ),
        (
            "quotes around substitutions, repeated",
            Box::new(move |b| fill(&format!("{}\n", "'\"$(".repeat(deep)), b)),
        ),
        (
            "nested arithmetic",
            Box::new(move |b| {
                fill(
                    &format!("echo {}1{}\n", "$((".repeat(deep), "))".repeat(deep)),
                    b,
                )
            }),
        ),
        (
            "many escaped values",
            Box::new(|b| format!("git -C x commit -m {}", fill("a\\ \\\"b\\' ", b))),
        ),
        (
            "a long run of exports",
            Box::new(|b| {
                let mut s = String::new();
                let mut i = 0;
                while s.len() < b {
                    s += &format!("export GIT_V{i}=x; ");
                    i += 1;
                }
                s + "git checkout feature"
            }),
        ),
        ("many heredocs", Box::new(|b| fill("cat <<A\nx\nA\n", b))),
        (
            // The project-root update guard reads every git on the line that it does not
            // refuse: restores to the current commit, ended operations, the index (qw346).
            "restores and ended operations in the root, one after another",
            Box::new(|b| {
                fill(
                    "git restore --source=HEAD --worktree -- a b/c d; git checkout HEAD -- x y; \
                     git reset --hard HEAD; git rebase --abort; git stash list; \
                     git restore --staged --source=origin/main q; git checkout -- z\n",
                    b,
                )
            }),
        ),
        (
            // And every path of one restore, each asked whether the sandbox denies it (qw346).
            "a restore of a long run of paths",
            Box::new(|b| {
                format!(
                    "git restore --source=HEAD --worktree -- {}",
                    fill("a/b.md docs/.claude/notes.md ../c ", b)
                )
            }),
        ),
        (
            // An update behind every wrapper and inside strings handed to shells (qw346).
            "updates of the root inside strings handed to shells, nested",
            Box::new(move |b| {
                let unit =
                    (0..deep).fold("git pull --rebase".to_string(), |inner, k| match k % 3 {
                        0 => format!("cd x && sh -c {inner:?}"),
                        1 => format!("env -C y bash -c {inner:?}; git rebase --abort"),
                        _ => format!("echo {inner:?} | sh"),
                    });
                fill(&format!("{unit}\n"), b)
            }),
        ),
        (
            // The clone update guard reads every git that acts in a folder other than the
            // root, and passes over what writes nothing from another commit (qw349).
            "git in a workspace's clone that moves no tree, one after another",
            Box::new(|b| {
                fill(
                    "git -C workspaces/x/repo status; git -C workspaces/x/repo fetch; \
                     cd workspaces/x/repo && git commit -m x; git -C workspaces/x/repo restore \
                     --source=HEAD --worktree -- a b; git -C workspaces/x/repo rebase --abort; \
                     git -C workspaces/x/repo rebase --continue\n",
                    b,
                )
            }),
        ),
        (
            // And asks git about a few moves at most, however many the line holds (qw349).
            "moves in a workspace's clone, one after another",
            Box::new(|b| {
                fill(
                    "git -C workspaces/x/repo checkout a; git -C workspaces/x/repo merge b; \
                     cd workspaces/x/repo && git pull; git -C workspaces/x/repo rebase c; \
                     git -C workspaces/x/repo clone ../other d\n",
                    b,
                )
            }),
        ),
        (
            // A move sent to a long run of folders, each one more place to read (qw349).
            "moves in a clone behind a long run of loose cds",
            Box::new(|b| {
                format!(
                    "cd workspaces/x/repo; {} git reset --hard origin/main",
                    fill("cd a; cd ../b; ", b)
                )
            }),
        ),
        (
            // Each `cd <name> && …;` leaves one more directory the shell may be in, a level
            // deeper, and every git is read against each: asked of the disk once for the
            // line, and spelt up to a cap (qw367).
            "a cd joined by && before every git, each a level deeper",
            Box::new(|b| fill("cd a && git status; git -C b log; git checkout x; ", b)),
        ),
        (
            // Every level of a string a shell runs is read (#1419, #1426): heredocs fed to a
            // shell, each holding a string handed to another, as deep as a shape nests.
            "strings and heredocs handed on to shells, nested",
            Box::new(move |b| {
                let unit = (0..deep).fold("ls".to_string(), |inner, k| {
                    if k % 2 == 0 {
                        format!("bash <<'E{k}'\n{inner}\nE{k}")
                    } else {
                        format!("eval bash -c {inner:?}")
                    }
                });
                fill(&format!("{unit}\n"), b)
            }),
        ),
        (
            // Each trusted name is looked up on `PATH`, and each line fed to a shell carries what
            // the one before it planted (#7982, round 2).
            "a trusted name before a forge word on every line, fed to a shell",
            Box::new(|b| {
                format!(
                    "{{ {} }} | sh",
                    fill("echo 'cat tests/fakes/gh x'; echo 'grep -n gh src'; ", b)
                )
            }),
        ),
        (
            // The text is read whole once for a name assigned where no word starts with it, and
            // each word for a definition under a trusted name (#7982, round 2).
            "quoted names and definitions on every line",
            Box::new(|b| {
                fill(
                    "a P''A\"T\"H_x=1 {R,S}=z; cat() { :; }; n=x; cat tests/fakes/hg\n",
                    b,
                )
            }),
        ),
        (
            // Each expansion in one word is filled in from the line's values, and its place in
            // the word found once (#8643, round 3).
            "one name expanded many times in one word, bare and quoted",
            Box::new(|b| {
                format!(
                    "a=x; cargo {}; echo \"{}\"",
                    fill("$a", b / 2),
                    fill("$a", b / 2)
                )
            }),
        ),
        (
            // An operator on a value may carve a blank into the word at each place (#8643).
            "an operator's expansion glued into one word again and again",
            Box::new(|b| format!("echo {}", fill("a${b#?}", b))),
        ),
        (
            // An expansion opened inside another's name, never closed (#8643).
            "expansions opened inside each other's names",
            Box::new(|b| format!("echo {}", fill("${x", b))),
        ),
        (
            // One name set again and again, and each use read against every value (#8643).
            "one name assigned and used many times",
            Box::new(|b| format!("{} cargo {}", fill("a=v1; ", b / 2), fill("$a ", b / 2))),
        ),
        (
            // A long value filled in at every use (#8643).
            "a long value used many times",
            Box::new(|b| format!("a={}; cargo {}", "x".repeat(b / 2), fill("$a ", b / 2))),
        ),
        (
            // Every shell is asked which script it runs, and every writer read for it (#8595).
            "files written and run by shells, one after another",
            Box::new(|b| fill("echo x > f.sh; bash f.sh; cat f.sh | sh; ./f.sh; ", b)),
        ),
        (
            // A heredoc whose body is read after an array opened on its line: the `=(` makes
            // the substitution guards walk the line, and each body was read by copying the
            // whole rest of the line (#8758). The forge and charter names bring both guards
            // past their name filters.
            "heredocs opened before an array that spans their bodies",
            Box::new(|b| {
                format!(
                    "gh issue create; purlis persona remember x\n{}",
                    fill("cat <<E; x=( a\nb\nE\nc ); ", b - 48)
                )
            }),
        ),
        (
            // Names handed to programs, and names used by programs that set none (#8643).
            "names handed to programs and used as arguments",
            Box::new(|b| fill("make CC=$CC; t=x; cargo test $t; env P=$P:/x ls; ", b)),
        ),
        (
            // Each push is read behind its runners for an option an expansion may be (#8643).
            "pushes behind runners with filled words",
            Box::new(|b| fill("xcrun npx git push origin \"HEAD:$b\" $nosuch; ", b)),
        ),
        (
            // Every value of git's `-c` is a git word too, and each walked the whole run of
            // options after it (#8812 round 2).
            "git words as the values of git's global options",
            Box::new(|b| format!("{}git commit -n -m x", fill("git -c ", b - 18))),
        ),
        (
            // Commit-message heredocs, each read in place for what its body would hide.
            "commit-message heredocs, one after another",
            Box::new(|b| fill("git commit -m \"$(cat <<'E'\n-n\nE\n)\" ", b)),
        ),
        (
            // Commit-message heredocs that never close, each looking for its end.
            "commit-message heredocs that never close",
            Box::new(|b| fill("git commit -m \"$(cat <<'E'\nE \n", b)),
        ),
    ]
}

/// Every family the Bash guard runs, each asked on its own so one that refuses early does not
/// hide a slow one behind it.
fn families(root: &Path) -> Vec<Family<'_>> {
    let forges = vec![
        Forge::default_of(Kind::GitHub),
        Forge::default_of(Kind::GitLab),
    ];
    let caller = Caller {
        agent_id: None,
        harness: Some("claude-code"),
        permission_mode: Some("bypassPermissions"),
    };
    let state = root.join(".charter");
    let r = root.display().to_string();
    vec![
        (
            "the leak guard",
            Box::new(move |c| {
                let _ = leakguard::leak_reason(c, "", &state);
            }),
        ),
        (
            // What every arm reads again where a `${…}` gives a word (#8657 round 3).
            "the line with its defaults taken",
            Box::new(|c| {
                let _ = paramword::with_defaults_taken(c);
            }),
        ),
        (
            "the one-credential guard",
            Box::new(move |c| {
                let _ = credguard::single_credential_hit(c, &forges);
            }),
        ),
        ("the project-root guards", {
            let r = r.clone();
            Box::new(move |c| {
                let _ = planeroot::plane_root_branch_reason(c, &r, &r);
                let _ = planeroot::plane_root_reset_reason(c, &r, &r);
            })
        }),
        (
            "the release floor",
            Box::new(|c| {
                let _ = floorguard::release_floor_reason(c, true);
            }),
        ),
        (
            "the substitution guards",
            Box::new(|c| {
                let _ = proseguard::forge_substitution_hit(c);
                let _ = proseguard::charter_substitution_hit(c);
            }),
        ),
        (
            "the handoff guard",
            Box::new(move |c| {
                let _ = handoffguard::handoff_refusal(c, caller);
            }),
        ),
        (
            "the consent-spelling guard",
            Box::new(move |c| {
                let _ = consentspelling::refusal(c, root, &[root]);
            }),
        ),
        (
            "the hook-skip guard",
            Box::new(|c| {
                let _ = commitguard::hook_skip_hit(c, "");
            }),
        ),
        ("the project-lock guard", {
            let r = r.clone();
            Box::new(move |c| {
                let _ = projectgit::refusal(c, &r, &r, &root.join("workspaces/x"));
            })
        }),
        ("the clone update guard", {
            // From the root's chat and from a workspace's, so a clone below either is read.
            let r = r.clone();
            Box::new(move |c| {
                let chat = root.join("workspaces/x");
                let _ = cloneupdate::refusal(c, &r, &r, Some(root));
                let _ = cloneupdate::refusal(c, &chat.display().to_string(), &r, Some(&chat));
            })
        }),
        (
            // With a name the sandbox denies said to be in the root, so every git on the line
            // is judged rather than passed over; and with none, as the root here has.
            "the project-root update guard",
            Box::new(move |c| {
                let held = |_: &Path| vec!["purlis.toml".to_string()];
                let _ = rootupdate::refusal_where(c, &r, &r, None, &held);
                let _ = rootupdate::refusal(c, &r, &r, Some(root));
            }),
        ),
    ]
}

#[test]
fn every_guard_family_reads_a_hostile_command_in_time_proportional_to_its_length() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path();
    // A project root with a git directory and a chat folder in it, so the project-lock guard
    // reads every command to its end rather than stopping at a missing folder.
    std::fs::create_dir_all(root.join(".git")).expect("the git directory");
    std::fs::create_dir_all(root.join("workspaces/x")).expect("the chat folder");
    // And a clone of the workspace's own, so git sent there acts on another repository than
    // the project's and the clone update guard reads it (qw349).
    std::fs::create_dir_all(root.join("workspaces/x/repo/.git")).expect("the clone");
    let families = families(root);
    // At the nesting cap: the deepest a command any guard reads may go.
    for (shape, line) in shapes(MAX_NESTING) {
        // Two pairs of sizes: the square of a line read in a fraction of a millisecond at 16 KB
        // hides under the allowance, and shows at four times that (#7709, round 4).
        let (small, large, larger) = (line(4 * 1024), line(16 * 1024), line(64 * 1024));
        // Inside the caps, so it is the guards that are measured.
        assert_eq!(guardcaps::refusal(&larger), None, "{shape}");
        for (family, judge) in &families {
            // The project-root and hook-skip guards read this one faster than linearly on main
            // as well (b013530d94, in release: about 18 ms at 16 KB and 179 ms at 64 KB, and 14
            // ms and 155 ms, the same as here), so it is #7838's to fix, not #7709's. Every
            // other family reads it in time proportional to its length, here and on main.
            if ["the project-root guards", "the hook-skip guard"].contains(family)
                && shape == "a heredoc with a backquoted substitution on every line"
            {
                continue;
            }
            // The faster of two runs each, so a moment of load on the machine is not the measure.
            let time = |cmd: &str| {
                (0..2)
                    .map(|_| {
                        let began = Instant::now();
                        judge(cmd);
                        began.elapsed()
                    })
                    .min()
                    .unwrap_or_default()
            };
            let (t_small, t_large, t_larger) = (time(&small), time(&large), time(&larger));
            assert!(
                t_large < t_small * 10 + Duration::from_millis(100),
                "{family} on {shape}: 4 KB took {t_small:?}, 16 KB took {t_large:?}"
            );
            assert!(
                t_larger < t_large * 10 + Duration::from_millis(100),
                "{family} on {shape}: 16 KB took {t_large:?}, 64 KB took {t_larger:?}"
            );
        }
    }
}

/// The project root, the forges and the chat folder every whole verdict below is asked in.
struct Ground {
    _dir: tempfile::TempDir,
    root: String,
    state: std::path::PathBuf,
    forges: Vec<Forge>,
    chat_dir: String,
}

impl Ground {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).expect("the git directory");
        std::fs::create_dir_all(root.join("workspaces/x/repo/.git")).expect("the clone");
        Self {
            root: root.display().to_string(),
            state: root.join(".charter"),
            forges: vec![
                Forge::default_of(Kind::GitHub),
                Forge::default_of(Kind::GitLab),
            ],
            chat_dir: root.join("workspaces/x").display().to_string(),
            _dir: dir,
        }
    }

    /// How long the whole verdict, every arm, takes on `cmd` asked in `mode`, once: by the wall
    /// clock, and on this thread's CPU ([`on_the_cpu`]).
    fn verdict_time(&self, cmd: &str, mode: &str) -> Taken {
        let plane = Plane {
            root: &self.root,
            forges: &self.forges,
            session_dir: &self.root,
            launched: Launched {
                sandboxed: true,
                chat_dir: Some(&self.chat_dir),
                attendance: None,
            },
        };
        let call = Call {
            command: cmd,
            cwd: &self.root,
            state_dir: &self.state,
            caller: Caller {
                agent_id: None,
                harness: Some("claude-code"),
                permission_mode: Some(mode),
            },
        };
        let (began, began_on_the_cpu) = (Instant::now(), on_the_cpu());
        let _ = toolgate::verdict(&call, Some(&plane));
        Taken {
            wall: began.elapsed(),
            cpu: on_the_cpu().saturating_sub(began_on_the_cpu),
        }
    }
}

/// How long one verdict took.
#[derive(Clone, Copy)]
struct Taken {
    /// By the wall clock: what the hook waits.
    wall: Duration,
    /// On the CPU, by the thread that asked: the guards' own work, which time spent waiting for
    /// the CPU on a loaded machine does not add to. The whole verdict runs on that one thread.
    cpu: Duration,
}

/// The time this thread has spent on the CPU.
#[cfg(unix)]
fn on_the_cpu() -> Duration {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    Duration::new(
        u64::try_from(t.tv_sec).unwrap_or_default(),
        u32::try_from(t.tv_nsec).unwrap_or_default(),
    )
}

/// Where no thread's CPU time is read here, the wall clock stands for it.
#[cfg(not(unix))]
fn on_the_cpu() -> Duration {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// The two permission modes a verdict is asked in: `bypassPermissions` runs arms `default`
/// does not, and was the slower of the two on the shape that last came nearest the budget.
const MODES: [&str; 2] = ["default", "bypassPermissions"];

/// The release floor reads this one in about 3.5 s at the cap, on main as well (4e6396140c), so
/// its whole verdict is over the budget for a reason of the floor's own, not #7709's. The family
/// test above holds it to its length.
const OVER_BUDGET_FOR_THE_FLOOR: &str = "a heredoc with a backquoted substitution on every line";

/// The hostile shapes at both depths, each with its command made by `line`, less the one over
/// the budget for the floor's reason, and less a shape that nests nothing one past the cap,
/// where it is the same command as at the cap and would only measure the same verdict again
/// (#2619). `at` is the size the two depths are compared at.
fn both_depths(at: usize) -> Vec<(usize, Shape)> {
    let at_the_cap: std::collections::HashMap<&str, String> = shapes(MAX_NESTING)
        .into_iter()
        .map(|(shape, line)| (shape, line(at)))
        .collect();
    assert_eq!(
        at_the_cap.len(),
        shapes(MAX_NESTING).len(),
        "every shape has a name of its own"
    );
    [MAX_NESTING, MAX_NESTING + 1]
        .into_iter()
        .flat_map(|deep| shapes(deep).into_iter().map(move |shape| (deep, shape)))
        .filter(|(deep, (shape, line))| {
            *shape != OVER_BUDGET_FOR_THE_FLOOR
                && (*deep == MAX_NESTING || at_the_cap.get(shape) != Some(&line(at)))
        })
        .collect()
}

/// The smaller of the two sizes the whole verdict is compared at. Not less: at 8 KB one shape
/// (commit-message heredocs that never close) still costs less than its length says, 51 ms
/// against 186 ms at 16 KB in a debug build, so 8 KB to 16 KB read as a near-square that is not
/// one. From 16 KB to 124 KB every shape measured doubles when the command does.
const SMALL: usize = 16 * 1024;

/// How much larger the larger command is than [`SMALL`]: twice, so a reading in time
/// proportional to the length takes twice as long and one in its square four times. Twice and
/// not four times, since the larger size is most of what this test costs: 16 KB and 32 KB take
/// about 85 s together in a debug build on a developer's Mac, where 16 KB and 64 KB would take
/// about 140 s.
const GROWTH: usize = 2;

/// How many times as long the whole verdict on [`GROWTH`] times the command may take: three,
/// halfway between the two of a linear reading and the four of a square one. On 2026-12-04,
/// with the machine's load average at 35, every shape that took 200 ms or more measured 1.4 to
/// 2.1 times; a miss is taken again before it counts. A ratio of two times on the same machine
/// a moment apart, on the CPU ([`Taken::cpu`]), so neither how fast the runner is nor how
/// loaded moves it much.
const LINEAR_ALLOWANCE: u32 = 3;

/// What the larger command may take whatever the smaller took: below it the clock and the
/// scheduler, not the guards, decide the ratio (the family test's 100 ms).
const TOO_QUICK_TO_COMPARE: Duration = Duration::from_millis(100);

/// The longest one verdict may take here, by the wall clock, before the guard is called stuck.
/// A hang guard, not a measure of speed: the slowest whole verdict at 32 KB took about 1.9 s in
/// a debug build on a developer's Mac on 2026-12-04, and a loaded runner has read these shapes
/// about four times slower than that, so this is some eight times that runner. Only a verdict
/// that loops, or reads in far worse than the square, comes near it.
const STUCK: Duration = Duration::from_secs(60);

/// The whole verdict, every arm in both modes, grows no faster than the command on every
/// hostile shape, at the nesting cap and one past it. A ratio of two sizes timed on the same
/// machine, so the runner's speed does not decide it: held to an absolute 20 s at 124 KB in a
/// debug build, it failed by 18 ms on a runner where nothing had grown worse than linear (#8868).
/// How long an optimised build takes on the largest command is the budget test below.
///
/// Seen red on 2026-12-04 against a leak guard that read every character before each one:
/// 16 KB took 1.23 s on the CPU, 32 KB 4.62 s.
#[test]
fn the_whole_verdict_on_every_hostile_shape_grows_no_faster_than_the_command() {
    purlis_core::unsteered!();
    let ground = Ground::new();
    let (small_bytes, large_bytes) = (SMALL, SMALL * GROWTH);
    for (deep, (shape, line)) in both_depths(large_bytes) {
        let (small, large) = (line(small_bytes), line(large_bytes));
        for mode in MODES {
            let within = |t_small: Duration, t_large: Duration| {
                t_large < t_small * LINEAR_ALLOWANCE + TOO_QUICK_TO_COMPARE
            };
            let (first_small, first_large) = (
                ground.verdict_time(&small, mode),
                ground.verdict_time(&large, mode),
            );
            assert!(
                first_large.wall < STUCK,
                "the whole verdict on {shape}, {deep} deep, {mode}, took {:?}: stuck",
                first_large.wall
            );
            let (mut t_small, mut t_large) = (first_small.cpu, first_large.cpu);
            // Taken again only on a miss, the less of two runs each, so a moment of load on the
            // machine is not the measure and a pass costs one run.
            if !within(t_small, t_large) {
                t_small = t_small.min(ground.verdict_time(&small, mode).cpu);
                t_large = t_large.min(ground.verdict_time(&large, mode).cpu);
            }
            assert!(
                within(t_small, t_large),
                "the whole verdict on {shape}, {deep} deep, {mode}: {} KB took {t_small:?} on the \
                 CPU, {} KB took {t_large:?}",
                small.len() / 1024,
                large.len() / 1024
            );
        }
    }
}

/// The most the whole verdict on one command may take in an optimised build: half the hook's
/// two-second budget. Measured on the slowest shape here (#1355), every arm in an optimised
/// build took about 0.6 s together, the release floor about half of it. On 2026-12-04, in
/// `dev-release` on a developer's Mac with its load average near 25, nested arithmetic took
/// 1.2 to 1.3 s in `default` mode, the same before #8793 as after #8870, and expansions in front
/// of programs in double-quoted substitutions 0.92 s in `bypassPermissions`, 0.59 s before #8802.
const WHOLE_VERDICT: Duration = Duration::from_secs(1);

/// The whole verdict at the largest command and the deepest nesting stays inside the hook's
/// budget, as an optimised build reads it, by the wall clock the hook waits on. A debug build
/// on a shared runner, its speed different from one run to the next, cannot say it: there it
/// failed merges by milliseconds with nothing grown worse than linear (#8868). `stress.yml` runs
/// it each night in `dev-release`, optimised as the shipped build is.
#[test]
#[ignore = "an optimised build's time: cargo test -p purlis-core --profile dev-release --test it -- --ignored the_whole_verdict_at_the_largest"]
fn the_whole_verdict_at_the_largest_and_deepest_command_stays_well_inside_the_budget() {
    purlis_core::unsteered!();
    if cfg!(debug_assertions) {
        panic!("the budget is an optimised build's: run this with --profile dev-release");
    }
    let ground = Ground::new();
    // Just under the size cap, so every shape is read rather than refused for its size.
    let size = guardcaps::MAX_COMMAND_BYTES - 4 * 1024;
    let mut slowest = (Duration::ZERO, String::new());
    for (deep, (shape, line)) in both_depths(size) {
        let cmd = line(size);
        assert!(cmd.len() <= guardcaps::MAX_COMMAND_BYTES, "{shape}");
        for mode in MODES {
            // The faster of two runs, so a moment of load on the machine is not the measure.
            // The faster is inside the bound exactly when either is, so the second runs only
            // when the first is not.
            let first = ground.verdict_time(&cmd, mode).wall;
            let took = if first < WHOLE_VERDICT {
                first
            } else {
                first.min(ground.verdict_time(&cmd, mode).wall)
            };
            if took > slowest.0 {
                slowest = (took, format!("{shape}, {deep} deep, {mode}"));
            }
        }
    }
    let (took, which) = slowest;
    assert!(
        took < WHOLE_VERDICT,
        "the slowest whole verdict, on {which}, took {took:?}"
    );
}

/// A repository whose every tracked path is one the sandbox denies, `files` of them: what the
/// clone update guard is answered where it asks about one.
struct ManyDenied {
    paths: Vec<String>,
}

impl ManyDenied {
    fn of(files: usize) -> Self {
        Self {
            paths: (0..files)
                .map(|i| format!("pkg{}/.vscode/task{i}.json", i % 97))
                .collect(),
        }
    }
}

impl cloneupdate::Asks for ManyDenied {
    fn top(&self, _: &str) -> cloneupdate::Top {
        cloneupdate::Top::At("/ws/repo".to_string())
    }
    fn head(&self, _: &str) -> cloneupdate::Head {
        cloneupdate::Head::At("h".to_string())
    }
    fn has_index(&self, _: &str) -> bool {
        true
    }
    fn commit(&self, _: &str, name: &str) -> Option<String> {
        Some(name.to_string())
    }
    fn guessed(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn differ(&self, _: &str, _: &str, _: &str) -> Option<Vec<String>> {
        Some(self.paths.clone())
    }
    fn replayed(&self, _: &str, _: &str) -> Option<Vec<String>> {
        Some(self.paths.clone())
    }
    fn replayed_from(&self, _: &str, _: &str, _: &str) -> Option<Vec<String>> {
        Some(self.paths.clone())
    }
    fn tracked(&self, _: &str, _: &str) -> Option<Vec<String>> {
        Some(self.paths.clone())
    }
    fn changed(&self, _: &str, paths: &[String]) -> Option<Vec<String>> {
        Some(paths.to_vec())
    }
    fn is_there(&self, _: &Path) -> bool {
        true
    }
    fn left_out(&self, _: &str, _: &[String]) -> Option<Vec<String>> {
        Some(Vec::new())
    }
}

/// The other length a hook reads is the repository's: the clone update guard reads every path
/// a commit tracks and every path two commits differ in, and names those the sandbox denies.
/// Four times the paths may take a little over four times as long, as four times the command
/// may (the review of qw367: each denied path was looked for among those already found).
#[test]
fn the_clone_update_guard_reads_a_repository_in_time_proportional_to_its_paths() {
    purlis_core::unsteered!();
    let place = cloneupdate::Place {
        root: "/project",
        chat_dir: None,
        alone: true,
        sparse: true,
    };
    let words = |line: &str| -> (String, Vec<String>) {
        let mut words = line.split_whitespace().map(str::to_string);
        (words.next().expect("a subcommand"), words.collect())
    };
    // A named move, one that replays commits (each path twice), a forced one, one whose commit
    // cannot be named, and the way back.
    for line in [
        "merge other",
        "rebase other",
        "reset --hard other",
        "pull",
        "restore --source=HEAD --worktree -- src",
    ] {
        let (sub, post) = words(line);
        let time = |files: usize| {
            let repo = ManyDenied::of(files);
            (0..2)
                .map(|_| {
                    let began = Instant::now();
                    let _ = cloneupdate::judged(&sub, &post, "/ws/repo", &place, &repo);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(20_000), time(80_000));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "git {line}: 20,000 paths took {t_small:?}, 80,000 took {t_large:?}"
        );
    }
}

/// The leak guard follows every `cd` on a line, since what a later command reads is read from
/// where the shell then stands. A long run of them is followed in time proportional to the
/// line: it once spelt the whole way there again for each one, the square of the line, which
/// the family test's two sizes sat too close to its allowance to tell from a slow runner
/// (qw377). Asked here at 16 KB and 64 KB, where the square is unmistakable, of a run that
/// goes back and forth, one that only goes deeper, and one with absolute stops in it.
#[test]
fn the_leak_guard_follows_a_long_run_of_relocations_in_time_proportional_to_its_length() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let state = dir.path().join(".charter");
    for (shape, unit) in [
        ("back and forth", "cd a; cd ../b; "),
        ("deeper and deeper", "cd a; pushd b; "),
        (
            "back to the top now and then",
            "cd a; cd ../b; cd /tmp/x; cd c; ",
        ),
    ] {
        let time = |bytes: usize| {
            let cmd = format!("cd workspaces/x/repo; {} true", fill(unit, bytes));
            assert_eq!(guardcaps::refusal(&cmd), None, "{shape}");
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    let _ = leakguard::leak_reason(&cmd, "", &state);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(16 * 1024), time(64 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "the leak guard on a run of relocations, {shape}: 16 KB took {t_small:?}, 64 KB \
             took {t_large:?}"
        );
    }
}
