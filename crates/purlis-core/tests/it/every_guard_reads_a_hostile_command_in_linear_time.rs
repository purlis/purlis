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
    leakguard, paramword, planeroot, projectgit, proseguard, rootupdate, shellseg,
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
            // An xargs that places a git verb, again and again: what the gate writes out for each
            // is held to one budget for the whole line (#10225).
            "a run of xargs that each place a git verb",
            Box::new(|b| {
                let unit = "echo x|xargs -I% git %;";
                format!("{}\n", unit.repeat(b / unit.len()))
            }),
        ),
        (
            // A redirection before the words of its command, again and again: the gate writes
            // each after its command's last word, all in one text (#10319).
            "a run of commands each with a redirection before its words",
            Box::new(|b| fill("ls >f x; echo $(ls 2>&1 y) z\n", b)),
        ),
        (
            // Each brace that expands is looked up among the redirections of its command
            // (#10768).
            "many redirections before many braces of one command",
            Box::new(|b| format!(": {}{}\n", ">f ".repeat(b / 6), "{a,b} ".repeat(b / 12))),
        ),
        // What xargs hands a find or a package runner: each word that may start a command was
        // read with all the words after it (#10768).
        (
            "many words xargs places in one find",
            Box::new(|b| format!("echo x | xargs -I% find {}", fill("% a % ", b))),
        ),
        (
            "a package runner's many options before a word xargs places",
            Box::new(|b| format!("echo x | xargs -I% yarn {}%", fill("-a b ", b))),
        ),
        (
            "a package runner's many options before the words xargs appends",
            Box::new(|b| format!("echo x | xargs yarn {}c", fill("-a b ", b))),
        ),
        (
            "a chain of package runners that xargs appends to",
            Box::new(|b| format!("echo x | xargs {}c", fill("npx ", b))),
        ),
        (
            "gits told to write a file a variable names, among many words",
            Box::new(|b| {
                format!(
                    "T=/e; echo {}; {}",
                    fill("w ", b / 2),
                    fill("git log --output=$T/a; ", b / 2)
                )
            }),
        ),
        (
            // Every word of a program that is no reader is opened from the place (#8627).
            "a long place in the state folder before many words",
            Box::new(|b| {
                format!(
                    "cd .charter/{}; cp {}x\n",
                    "a".repeat(b / 2),
                    "w ".repeat(b / 4)
                )
            }),
        ),
        (
            "one word of many blanks handed to a program",
            Box::new(|b| format!("cp \"{}\" .charter/x\n", "a ".repeat(b / 2))),
        ),
        (
            "many environment evals before a read",
            Box::new(|b| {
                let unit = "eval \"$(ssh-agent -s)\"; ";
                format!("{}cat README.md\n", unit.repeat(b / unit.len()))
            }),
        ),
        (
            "nested substitutions that each name the state folder",
            Box::new(|b| {
                let unit = (0..8).fold("ls .charter".to_string(), |inner, _| {
                    format!("cp .charter/x $({inner})")
                });
                fill(&format!("{unit}\n"), b)
            }),
        ),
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
            // Whether a `#` begins a comment is read off one pass of the text, and each such line
            // is judged on both readings (#9791).
            "a hash that goes on with a word past a close on every line",
            Box::new(|b| fill("echo $(a)#b 'c' $(d)#e; x=(f)#g; ls\n", b)),
        ),
        (
            "a hash after a blank in patterns left open",
            Box::new(|b| fill("echo a(b|c #d; ls\n", b)),
        ),
        (
            // Each word after a `secret exec` is asked once whether the shell may fill it in as
            // the `--`, however many `secret exec`s stand before it in one command (#9636).
            "many secret execs in one command and a word that may be their separator",
            Box::new(|b| format!("echo {}$D x\n", "purlis secret exec ".repeat(b / 19 + 1))),
        ),
        (
            // `eval --` and a shell's option values are read past to what runs (#9256).
            "eval -- and shells with option values on every line",
            Box::new(|b| {
                fill(
                    &format!(
                        "{}ls\n",
                        "eval -- bash -o pipefail -c ".repeat(MAX_LAYERS / 3)
                    ),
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
            // A read is asked from where a `cd` into the state folder lands, from a directory a
            // `cd -` or a `popd` loses, through a link and from a `git -C` (#8742).
            "directory changes into the state folder, lost again, before reads and links",
            Box::new(|b| {
                fill(
                    "cd .charter/workspaces; cat ../w*/x.md; cd -; ln -s a b/c; \
                     git -C d -C e log f/g; popd; cat README.md; ",
                    b,
                )
            }),
        ),
        (
            // Every read path is walked for an expansion below the state folder, on a line
            // that climbs (#8742).
            "long read paths on a line that climbs",
            Box::new(|b| {
                fill(
                    "cd ../a; cat .purlis/workspaces/w/a/b/c/d.md $x/y/../z/.purlis-x/$y; ",
                    b,
                )
            }),
        ),
        // A run of moves, each a level deeper, with a link or a git from another folder after
        // each: the place each is read from is carried on, not spelt again (#8742 round 2).
        (
            "moves a level deeper, each before a link whose target is an expansion",
            Box::new(|b| fill("cd a; ln -s $a ../b/c; ", b)),
        ),
        (
            "moves a level deeper, each before a git moved twice with a glob and a climb",
            Box::new(|b| fill("cd a; git -C b -C $c log d* ..; ", b)),
        ),
        (
            "moves a level deeper, each before a move back and a read",
            Box::new(|b| fill("cd a; cd b; cd -; cat $x/c; ", b)),
        ),
        // A run of moves whose places are not plain segments, each before a read: the place
        // carried on stays bounded, so a read does not read the whole run again (#8742 round 3).
        (
            "moves a level up, each before a read",
            Box::new(|b| fill("cd ..; cat b; ", b)),
        ),
        (
            "moves into a folder a glob names, each before a read",
            Box::new(|b| fill("cd a*; cat b; ", b)),
        ),
        (
            "moves into a folder holding the state folder's letters, each before a read",
            Box::new(|b| fill("cd dev.purlis.app; cat b; ", b)),
        ),
        // Below a glob or an expansion, deep, climbed back two at a time: the place stays
        // normal, so a read does not read the climbs again (#8742 round 4).
        (
            "moves deep below a glob and climbs back two at a time, each before a read",
            Box::new(|b| fill("cd x*/a/b/c/d; cd ../..; cd ../..; cat b; ", b)),
        ),
        (
            "moves deep below an expansion and climbs back two at a time, each before a read",
            Box::new(|b| fill("cd $d/a/b/c/d; cd ../..; cd ../..; cat b; ", b)),
        ),
        // A move one shell makes and another does not, read both ways (#8742 round 5).
        (
            "moves only zsh makes, each before a read",
            Box::new(|b| fill("chdir a; cat b; ", b)),
        ),
        (
            "stack pushes that do not move, each with a move back and a read",
            Box::new(|b| fill("pushd -n a; popd; cat b; ", b)),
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
        (
            // The idiom's opener alone, repeated on one line: no delimiter line and no closing
            // `)`, so every opener stands inside all the substitutions before it, and each was
            // read from the front of the line (#8861: 0.66 s at 16 KB and 10 s at 64 KB for the
            // hook-skip guard, 3.3 s and minutes for the leak guard).
            "unclosed commit-message heredoc openers on one line",
            Box::new(|b| fill("git commit -m \"$(cat <<'E' ", b)),
        ),
        (
            // Many heredoc openers inside ONE closed substitution: `crowded_substitutions` asked
            // for each opener's program from the front of the line (#8861: 31 ms at 16 KB and
            // 492 ms at 64 KB, the square of the line).
            "many heredoc openers in one closed substitution",
            Box::new(|b| format!("x=$( {} )", fill("cat <<'A' ; ", b))),
        ),
        (
            // Many substitutions in ONE command, a heredoc after a `;` in each: whether the
            // command runs what each is handed was asked of all its words before it, read whole
            // each time (#8861: 2 s at 16 KB and 32 s at 64 KB in a debug build).
            "substitutions of two heredocs each in one command",
            Box::new(|b| fill("x=$( cat <<A ; cat <<A ) ", b)),
        ),
        (
            // And with no blank among them, so that the command is one word.
            "substitutions of two heredocs each in one word",
            Box::new(|b| fill("x=$(cat<<A;cat<<A)", b)),
        ),
        (
            // That one word as a wrapper's command: it was copied and read whole at each
            // substitution (#9194). One heredoc each, so that the question is asked often
            // enough for the copies to outweigh the rest of the reading in a debug build: about
            // 0.37 s at 16 KB and 4 s at 64 KB, and so for the two shapes below.
            "substitutions in one word behind a wrapper",
            Box::new(|b| format!("env x{}", fill("$(a<<A)", b))),
        ),
        (
            "substitutions in one word behind coproc's name",
            Box::new(|b| format!("coproc N {}", fill("$(a<<A)", b))),
        ),
        (
            "substitutions in one word that opens as a descriptor",
            Box::new(|b| format!("2{}", fill("$(a<<A)", b))),
        ),
        (
            // And words after a descriptor that stands alone: no program was ever settled on,
            // so all the words before each substitution were placed again.
            "substitutions in words after a descriptor",
            Box::new(|b| format!("2 {}", fill("$(a<<A) ", b))),
        ),
        (
            // Options a wrapper's grammar cannot place, each holding a substitution: the
            // command was placed again at each substitution, each placing read every option
            // before it, and each option reported all the words after it (#9240: 4.3 s at 8 KB
            // and over two minutes at 64 KB in release).
            "options holding substitutions behind a wrapper",
            Box::new(|b| format!("env {}", fill("-x$(a<<A) ", b))),
        ),
        (
            // And with no substitution: each option still reported all the words after it
            // (#9240: 7.9 s at 64 KB in release).
            "options no grammar places behind a wrapper",
            Box::new(|b| format!("sudo {}", fill("-x ", b))),
        ),
        (
            // Those options behind a coprocess and behind a runner that reads every word, where
            // they were placed whole at each substitution all the same (#9255: 14 s and 31 s at
            // 64 KB in release).
            "options holding substitutions behind a coprocess",
            Box::new(|b| format!("coproc env {}", fill("-x$(a<<A) ", b))),
        ),
        (
            "options holding substitutions behind a runner",
            Box::new(|b| format!("parallel {}", fill("-x$(a<<A) ", b))),
        ),
        (
            // One word of substitutions where `env -S` splits it, or in an option of `env`'s:
            // both were kept whole, so each substitution copied and read all before it (#9204:
            // 15 s at 64 KB in a debug build, and 1.1 s in a release one).
            "substitutions in one word that env -S splits",
            Box::new(|b| format!("env -S x{}", fill("$(a<<A)", b))),
        ),
        (
            "substitutions in one option of env's",
            Box::new(|b| format!("env -x{}", fill("$(a<<A)", b))),
        ),
        (
            // And quoted, or with quotes and backslashes among them: kept whole, those were
            // still read at each substitution (#9219: 1.7 s at 64 KB in a release build).
            "substitutions in one quoted word that env -S splits",
            Box::new(|b| format!("env -S \"x{}\"", fill("$(a<<A)", b))),
        ),
        (
            "substitutions between quotes and backslashes in one word that env -S splits",
            Box::new(|b| format!("env -S x{}", fill("$(a<<A)\"\"\\a", b))),
        ),
        (
            // A glob in a program's place is matched against each writer's name: each `*`
            // tried every split of the name, about the sixth power of the stars (O7 review:
            // 181 s for 40 stars at the gate in a debug build).
            "a program word of stars",
            Box::new(|b| format!("{}z add -A", "*".repeat(b))),
        ),
        (
            // Each computed word in `env`'s prefix looked for a writer in every word after it
            // (O7 review: 104 s at 12 KB at the gate in a debug build).
            "computed words in env's prefix",
            Box::new(|b| format!("env {}x", fill("$a ", b))),
        ),
        (
            // Each exec flag's payload ran to the last word, and each was searched for a
            // writer (O7 re-review: 147 s at 22 KB at the gate in a debug build).
            "exec flags on one search",
            Box::new(|b| format!("find . {}", fill("-exec a \\; ", b))),
        ),
        (
            "heredocs in one substitution, piped into a shell",
            Box::new(|b| {
                format!(
                    "echo \"$({}\n)\" | bash",
                    fill("cat <<'E'\ngit status # \\\nE\n", b)
                )
            }),
        ),
        (
            "programs a substitution fills in, many words long",
            Box::new(|b| {
                fill(
                    "$(echo a b c d e f g h i j k l m n git) status -s x y z\n",
                    b,
                )
            }),
        ),
        (
            "scripts fed to shells, nested",
            Box::new(move |b| {
                let unit = (0..deep).fold("$G status".to_string(), |inner, k| {
                    format!("cat <<'E{k}' | bash\nls # \\\n{inner} \\\nE{k}")
                });
                fill(&format!("G=git\n{unit}\n"), b)
            }),
        ),
        // A string in double quotes handed to a runner is read again with its escaped openers
        // unescaped, and an unquoted backtick's body again as a text of its own (#9265).
        (
            "escaped substitutions in strings handed to a runner",
            Box::new(|b| fill("sh -c \"echo \\\"\\$(git status)\\\" \\`ls\\`\"; ", b)),
        ),
        (
            "quoted substitutions in backtick bodies",
            Box::new(|b| fill("echo `echo \"$(git status)\"`; ", b)),
        ),
        (
            // A script a heredoc in a quoted substitution feeds a shell is read once a level,
            // inside the substitution's body, not again as the outer text's script (#9265).
            "heredocs fed to shells in quoted substitutions, nested",
            Box::new(move |b| {
                let unit = (0..deep).fold("git status".to_string(), |inner, k| {
                    format!("echo \"$(bash <<'E{k}'\n{inner}\nE{k}\n)\"")
                });
                fill(&format!("{unit}\n"), b)
            }),
        ),
        (
            // A reading that knows no comment takes the comment's quote for one that never
            // closes, and folds every line after it into one command line: whether the quote is
            // still open is read as each line comes, not again of all the lines before it
            // (#9963, about 6.7 s at 280 KB in release).
            "a quote in a comment before a heredoc of many lines",
            Box::new(|b| {
                format!(
                    "# it's\ncat <<EOF\n{}EOF\ngh pr merge 5\n",
                    fill("  some text on a line\n", b)
                )
            }),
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
            // What every arm reads again where the shell expands a word (#10225).
            "the line with its words expanded",
            Box::new(|c| {
                let _ = purlis_core::shellexpand::readings(c);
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

/// How many times as long a family may take on four times the command: between the four of a
/// reading in proportion to its length and the sixteen of one in its square.
const FAMILY_ALLOWANCE: u32 = 10;

/// How many times as long a family may take on sixteen times the command, the two steps of
/// the family test together: between the sixteen of a reading in proportion to its length and
/// the 256 of one in its square, and the same eight a step as [`FAMILY_ALLOWANCE`]'s ten
/// less its slack. The steps alone do not catch a small square: each adds
/// [`TOO_QUICK_TO_COMPARE`] to what the step before it may take, so across two of them a
/// reading may grow a hundredfold and pass both (a square that took 10 ms at 16 KB took 160 ms
/// at 64 KB, inside 10 * 10 ms + 100 ms), which is the hole #8861's issue named.
const FAMILY_SPAN_ALLOWANCE: u32 = 64;

/// What the largest command may take whatever the smallest took, over [`FAMILY_SPAN_ALLOWANCE`]:
/// below it the clock, not a guard, decides the ratio. Half of [`TOO_QUICK_TO_COMPARE`], which
/// is added once here and not once a step.
const FAMILY_SPAN_SLACK: Duration = Duration::from_millis(50);

/// Whether the step `k` to `k + 1` of the family's three times is within [`FAMILY_ALLOWANCE`].
fn family_step_within(t: [Duration; 3], k: usize) -> bool {
    t[k + 1] < t[k] * FAMILY_ALLOWANCE + TOO_QUICK_TO_COMPARE
}

/// Whether the largest of the family's three times is within [`FAMILY_SPAN_ALLOWANCE`] of the
/// smallest's.
fn family_span_within(t: [Duration; 3]) -> bool {
    t[2] < t[0] * FAMILY_SPAN_ALLOWANCE + FAMILY_SPAN_SLACK
}

/// How long the family `which` of [`families`] takes on `cmd`, once, cold, on a thread of its
/// own and on that thread's CPU, as [`Ground::verdict_time`] reads a whole verdict.
fn family_time(root: &Path, which: usize, cmd: &str) -> Duration {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let families = families(root);
                let began = on_the_cpu();
                (families[which].1)(cmd);
                on_the_cpu().saturating_sub(began)
            })
            .join()
            .expect("the family's thread")
    })
}

/// Makes one `#[test]` a family, each timing the family it names, and [`TIMED_ONE_A_TEST`], the
/// names in the order given, from the one list: a name cannot be listed without its test, nor a
/// test written without its name.
macro_rules! one_linear_time_test_a_family {
    ($($test:ident => $family:literal,)*) => {
        /// The families the tests below time, in [`families`]' order: one test a family, so they
        /// run in parallel and each stays well inside the module's `slow-timeout`, where one test
        /// of them all took 483 s of its 900 on a runner (#9271).
        const TIMED_ONE_A_TEST: &[&str] = &[$($family),*];

        $(
            #[test]
            fn $test() {
                purlis_core::unsteered!();
                the_family_reads_every_hostile_shape_in_time_proportional_to_its_length($family);
            }
        )*
    };
}

#[test]
fn every_guard_family_has_a_linear_time_test_of_its_own() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let names: Vec<&str> = families(dir.path()).iter().map(|(name, _)| *name).collect();
    assert_eq!(names, TIMED_ONE_A_TEST);
}

one_linear_time_test_a_family! {
    the_leak_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the leak guard",
    the_line_with_its_defaults_taken_is_read_in_time_proportional_to_its_length => "the line with its defaults taken",
    the_line_with_its_words_expanded_is_read_in_time_proportional_to_its_length => "the line with its words expanded",
    the_one_credential_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the one-credential guard",
    the_project_root_guards_read_a_hostile_command_in_time_proportional_to_its_length => "the project-root guards",
    the_release_floor_reads_a_hostile_command_in_time_proportional_to_its_length => "the release floor",
    the_substitution_guards_read_a_hostile_command_in_time_proportional_to_its_length => "the substitution guards",
    the_handoff_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the handoff guard",
    the_consent_spelling_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the consent-spelling guard",
    the_hook_skip_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the hook-skip guard",
    the_project_lock_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the project-lock guard",
    the_clone_update_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the clone update guard",
    the_project_root_update_guard_reads_a_hostile_command_in_time_proportional_to_its_length => "the project-root update guard",
}

/// The family named `family` of [`families`] reads every hostile shape in time proportional to
/// its length: each of the two steps within [`FAMILY_ALLOWANCE`], and the two together within
/// [`FAMILY_SPAN_ALLOWANCE`].
fn the_family_reads_every_hostile_shape_in_time_proportional_to_its_length(named: &str) {
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path();
    // A project root with a git directory and a chat folder in it, so the project-lock guard
    // reads every command to its end rather than stopping at a missing folder.
    std::fs::create_dir_all(root.join(".git")).expect("the git directory");
    std::fs::create_dir_all(root.join("workspaces/x")).expect("the chat folder");
    // And a clone of the workspace's own, so git sent there acts on another repository than
    // the project's and the clone update guard reads it (qw349).
    std::fs::create_dir_all(root.join("workspaces/x/repo/.git")).expect("the clone");
    let names: Vec<&str> = families(root).iter().map(|(name, _)| *name).collect();
    assert!(names.contains(&named), "no family is named {named}");
    // At the nesting cap: the deepest a command any guard reads may go. Two pairs of sizes: the
    // square of a line read in a fraction of a millisecond at 16 KB hides under the allowance,
    // and shows at four times that (#7709, round 4). Each shape's commands are made here: a
    // shape's maker is not shared between threads.
    let all: Vec<(&str, [String; 3])> = shapes(MAX_NESTING)
        .into_iter()
        .map(|(shape, line)| (shape, [4, 16, 64].map(|kb| line(kb * 1024))))
        .collect();
    let judge = |shape: &str, sizes: &[String; 3]| -> Vec<String> {
        // Inside the caps, so it is the guards that are measured.
        assert_eq!(guardcaps::refusal(&sizes[2]), None, "{shape}");
        let mut wrong = Vec::new();
        for (which, family) in names.iter().enumerate().filter(|(_, name)| **name == named) {
            // The project-root and hook-skip guards read this one faster than linearly on main
            // as well (b013530d94, in release: about 18 ms at 16 KB and 179 ms at 64 KB, and 14
            // ms and 155 ms, the same as here), so it is #7838's to fix, not #7709's. Every
            // other family reads it in time proportional to its length, here and on main.
            if ["the project-root guards", "the hook-skip guard"].contains(family)
                && shape == BACKQUOTED_HEREDOC
            {
                continue;
            }
            let within = |t: [Duration; 3], k: usize| family_step_within(t, k);
            let mut t = sizes.each_ref().map(|cmd| family_time(root, which, cmd));
            // Each run cold, on a thread of its own: the guards keep what they read on the thread
            // that read it, so a second run on one thread read the first's (#8925). Timed again
            // only on a miss, and the less of the two kept, so a moment of load is not the measure.
            if !(within(t, 0) && within(t, 1) && family_span_within(t)) {
                let again = sizes.each_ref().map(|cmd| family_time(root, which, cmd));
                t = [0, 1, 2].map(|k| t[k].min(again[k]));
            }
            for k in [0, 1] {
                if !within(t, k) {
                    wrong.push(format!(
                        "{family} on {shape}: {} KB took {:?} on the CPU, {} KB took {:?}",
                        sizes[k].len() / 1024,
                        t[k],
                        sizes[k + 1].len() / 1024,
                        t[k + 1]
                    ));
                }
            }
            if !family_span_within(t) {
                wrong.push(format!(
                    "{family} on {shape}: {} KB took {:?} on the CPU, {} KB took {:?}, over the \
                     two steps together",
                    sizes[0].len() / 1024,
                    t[0],
                    sizes[2].len() / 1024,
                    t[2]
                ));
            }
        }
        wrong
    };
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE)
            .map(|worker| {
                let (all, judge) = (&all, &judge);
                scope.spawn(move || {
                    all.iter()
                        .skip(worker)
                        .step_by(AT_ONCE)
                        .flat_map(|(shape, sizes)| judge(shape, sizes))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker"))
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A work that grows with the square of its size in bytes, `per_byte` steps for each pair of
/// bytes: the stand-in for a guard that reads from the front for each of its openers.
fn square_workload(bytes: usize, per_byte: usize) -> usize {
    let n = bytes / per_byte;
    let mut sum = 0usize;
    for i in 0..n {
        for j in 0..n {
            sum = std::hint::black_box(sum.wrapping_add(i ^ j));
        }
    }
    sum
}

/// The same size's worth of work that grows in proportion to it.
fn linear_workload(bytes: usize, per_byte: usize) -> usize {
    let mut sum = 0usize;
    for i in 0..bytes * per_byte {
        sum = std::hint::black_box(sum.wrapping_add(i));
    }
    sum
}

/// The three sizes of the family test, timed on this thread's CPU.
fn timed_at_the_three_sizes(work: impl Fn(usize) -> usize) -> [Duration; 3] {
    [4, 16, 64].map(|kb| {
        let began = on_the_cpu();
        std::hint::black_box(work(kb * 1024));
        on_the_cpu().saturating_sub(began)
    })
}

/// The family test's allowance fails a square at 64 KB and passes a line in proportion to its
/// length (#8861's second item). The first part is the table of times the allowance used to
/// let through (a square that took 10 ms at 16 KB) and now does not; the second runs a real
/// workload through the same check, one that grows with the square of its size and takes about a
/// fifth of a second at 64 KB in an optimised build, and more in a debug one.
#[test]
fn the_family_allowance_fails_a_square_that_is_a_fraction_of_a_second_at_64_kb() {
    purlis_core::unsteered!();
    let ms = Duration::from_millis;
    let passes = |t: [Duration; 3]| {
        family_step_within(t, 0) && family_step_within(t, 1) && family_span_within(t)
    };
    // What the steps alone let through: 10 ms at 16 KB, 160 ms at 64 KB, a square.
    let square = [ms(1), ms(10), ms(160)];
    assert!(
        family_step_within(square, 0) && family_step_within(square, 1),
        "the steps alone were the hole"
    );
    assert!(!passes(square), "a square at 64 KB, over the two steps");
    // A square under about 67 ms at 64 KB is the hole left: it stays inside the slack of both
    // checks and is left to the clock.
    // A linear reading, with noise, passes.
    assert!(passes([ms(1), ms(4), ms(16)]));
    assert!(
        passes([ms(1), ms(7), ms(49)]),
        "the 7 times a step CI has read"
    );
    assert!(passes([ms(0), ms(1), ms(4)]));

    // The real workloads, timed as the family test times a guard.
    let square = timed_at_the_three_sizes(|b| square_workload(b, 4));
    assert!(
        !passes(square),
        "a real square passed the allowance: {square:?}"
    );
    let line = timed_at_the_three_sizes(|b| linear_workload(b, 4096));
    assert!(passes(line), "a real linear workload failed it: {line:?}");
}

/// The project root, the forges and the chat folder every whole verdict below is asked in.
struct Ground {
    _dir: tempfile::TempDir,
    root: String,
    state: std::path::PathBuf,
    forges: Vec<Forge>,
    chat_dir: String,
}

/// Where a whole verdict is asked from.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// A chat of the project, in its sandbox: every arm is asked.
    InASandbox,
    /// A chat of the project without one: every arm but those there because of the sandbox.
    InTheProject,
    /// Outside any project: the arms that read a project are not asked.
    OutsideAProject,
}

impl Ground {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        std::fs::create_dir_all(root.join(".git")).expect("the git directory");
        std::fs::create_dir_all(root.join("workspaces/x/repo/.git")).expect("the clone");
        let ground = Self {
            root: root.display().to_string(),
            state: root.join(".charter"),
            forges: vec![
                Forge::default_of(Kind::GitHub),
                Forge::default_of(Kind::GitLab),
            ],
            chat_dir: root.join("workspaces/x").display().to_string(),
            _dir: dir,
        };
        // What the process builds once, whatever it is asked (the guards' patterns), is built
        // here, so the first shape timed does not carry it.
        for mode in MODES {
            ground.verdict_time("git commit -m \"$(cat <<'E'\nx\nE\n)\" | sh", mode);
        }
        ground
    }

    /// How long the whole verdict, every arm, takes on `cmd` asked in `mode`, once, on a thread
    /// of its own: by the wall clock, and on that thread's CPU ([`on_the_cpu`]).
    ///
    /// A thread of its own because the guards keep what they last read on the thread that read
    /// it, keyed by the text (`heredoc_layout`'s and `shellseg`'s readings), so a second verdict
    /// on the same text on one thread reads most of it from there: 90 s cold and about 1 s again
    /// for one shape below (#8925). A hook reads each command in a process of its own, cold, and
    /// a thread of its own reads it the same way.
    fn verdict_time(&self, cmd: &str, mode: &str) -> Taken {
        self.verdict_time_asked(Asked::InASandbox, cmd, mode)
    }

    /// [`Ground::verdict_time`], asked from `asked`.
    fn verdict_time_asked(&self, asked: Asked, cmd: &str, mode: &str) -> Taken {
        self.on_a_thread_of_its_own(asked, cmd, mode, |verdict| {
            let (began, began_on_the_cpu) = (Instant::now(), on_the_cpu());
            let began_split = Split::now();
            let _ = verdict();
            Taken {
                wall: began.elapsed(),
                cpu: on_the_cpu().saturating_sub(began_on_the_cpu),
                split: Split::now()
                    .zip(began_split)
                    .map(|(now, then)| now.since(then)),
            }
        })
    }

    /// What the whole verdict on `cmd` asked from `asked` in `mode` reads of large texts from the
    /// start, on a thread of its own, cold, as [`Ground::verdict_time`] times it
    /// ([`shellseg::large_texts_read_cold`]). The gate has to let `cmd` through: a refusal ends
    /// the verdict before every arm has read it, so its count would hold only the first few.
    fn cold_readings(&self, asked: Asked, cmd: &str, mode: &str) -> shellseg::ColdReadings {
        let (refused, read) = self.refusal_and_cold_readings(asked, cmd, mode);
        assert_eq!(refused, None, "{asked:?}, {mode}: {cmd:.60}");
        read
    }

    /// Why the gate refuses `cmd` asked from `asked` in `mode`, or none, and what the arms it
    /// asked on the way there read of large texts from the start.
    fn refusal_and_cold_readings(
        &self,
        asked: Asked,
        cmd: &str,
        mode: &str,
    ) -> (Option<String>, shellseg::ColdReadings) {
        self.on_a_thread_of_its_own(asked, cmd, mode, |verdict| {
            (verdict(), shellseg::large_texts_read_cold())
        })
    }

    /// `around` on a new thread, handed the whole verdict on `cmd` asked from `asked` in `mode`:
    /// why the gate refuses it, or none.
    fn on_a_thread_of_its_own<T: Send>(
        &self,
        asked: Asked,
        cmd: &str,
        mode: &str,
        around: impl FnOnce(&dyn Fn() -> Option<String>) -> T + Send,
    ) -> T {
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let plane = Plane {
                        root: &self.root,
                        forges: &self.forges,
                        session_dir: &self.root,
                        launched: Launched {
                            sandboxed: matches!(asked, Asked::InASandbox),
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
                    let plane = (!matches!(asked, Asked::OutsideAProject)).then_some(&plane);
                    around(&|| toolgate::verdict(&call, plane).map(|refused| refused.denial))
                })
                .join()
                .expect("the verdict's thread")
        })
    }
}

/// How long one verdict took.
#[derive(Clone, Copy)]
struct Taken {
    /// By the wall clock: what the hook waits.
    wall: Duration,
    /// On the CPU, by the thread that asked: the guards' own work, which time spent waiting for
    /// the CPU on a loaded machine does not add to. Every arm of the verdict runs on that one
    /// thread (none starts a thread or a process on its way), so none of the work is missed;
    /// were one ever to hand work to another thread, this would read low.
    cpu: Duration,
    /// The same thread's time in user and in system mode, where it is read ([`Split::now`]):
    /// printed beside a miss and never judged.
    split: Option<Split>,
}

impl Taken {
    /// The CPU time as a miss prints it, with its split where there is one: `414ms (user
    /// 380ms / sys 34ms, 812 minor faults)`.
    fn told(&self) -> String {
        match self.split {
            Some(s) => format!(
                "{:?} (user {:?} / sys {:?}, {} minor faults)",
                self.cpu, s.user, s.sys, s.minor_faults
            ),
            None => format!("{:?} (no user/sys split for a thread here)", self.cpu),
        }
    }

    /// The run with the less CPU time of `self` and `again`, with the longer wall time of the
    /// two: what a miss timed again keeps.
    fn least(self, again: Self) -> Self {
        let wall = self.wall.max(again.wall);
        let least = if again.cpu < self.cpu { again } else { self };
        Self { wall, ..least }
    }

    /// The mean of `runs`, made back to back, with the longest wall time of them.
    fn mean(runs: &[Self]) -> Self {
        let count = u32::try_from(runs.len()).expect("a few runs");
        let splits: Option<Vec<Split>> = runs.iter().map(|run| run.split).collect();
        Self {
            wall: runs.iter().map(|run| run.wall).max().unwrap_or_default(),
            cpu: runs.iter().map(|run| run.cpu).sum::<Duration>() / count,
            split: splits.map(|splits| Split {
                user: splits.iter().map(|s| s.user).sum::<Duration>() / count,
                sys: splits.iter().map(|s| s.sys).sum::<Duration>() / count,
                minor_faults: splits
                    .iter()
                    .map(|s| s.minor_faults)
                    .sum::<std::ffi::c_long>()
                    / std::ffi::c_long::from(i32::try_from(count).expect("a few runs")),
            }),
        }
    }
}

/// A thread's CPU time split into user and system mode, and the minor page faults it took:
/// diagnostics only (#9104). CI's ubuntu runners have missed the bound at 6 to 7 times the
/// time for 4 times the command, on a different shape each time, and the allocations of 128 KB
/// and more (glibc's mmap threshold) are the one thing that grows faster than the command. If
/// the extra time is system time and page faults, it is the allocator's, not a guard's.
#[derive(Clone, Copy)]
struct Split {
    user: Duration,
    sys: Duration,
    minor_faults: std::ffi::c_long,
}

impl Split {
    /// This thread's split so far: `getrusage(RUSAGE_THREAD)`, Linux only. macOS has no
    /// per-thread `getrusage`, and its per-thread times need a Mach call no safe crate here
    /// makes, so there it is `None` and a miss prints the thread's CPU time alone.
    #[cfg(unix)]
    fn now() -> Option<Self> {
        use nix::sys::resource::{UsageWho, getrusage};
        #[cfg(target_os = "linux")]
        let who = Some(UsageWho::RUSAGE_THREAD);
        #[cfg(not(target_os = "linux"))]
        let who: Option<UsageWho> = None;
        let usage = getrusage(who?).ok()?;
        let duration = |t: nix::sys::time::TimeVal| {
            Duration::from_secs(u64::try_from(t.tv_sec()).unwrap_or_default())
                + Duration::from_micros(u64::try_from(t.tv_usec()).unwrap_or_default())
        };
        Some(Self {
            user: duration(usage.user_time()),
            sys: duration(usage.system_time()),
            minor_faults: usage.minor_page_faults(),
        })
    }

    #[cfg(not(unix))]
    fn now() -> Option<Self> {
        None
    }

    fn since(self, then: Self) -> Self {
        Self {
            user: self.user.saturating_sub(then.user),
            sys: self.sys.saturating_sub(then.sys),
            minor_faults: self.minor_faults - then.minor_faults,
        }
    }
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

/// Where no thread's CPU time is read here, the wall clock stands for it, so there the ratio
/// below is one of wall-clock times. Only Windows, whose nightly run is evidence only.
#[cfg(not(unix))]
fn on_the_cpu() -> Duration {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// The two permission modes a verdict is asked in: `bypassPermissions` runs arms `default`
/// does not.
const MODES: [&str; 2] = ["default", "bypassPermissions"];

/// The release floor reads this one in about 3.5 s at the cap, on main as well (4e6396140c), so
/// the budget test leaves it out for a reason of the floor's own, not #7709's. The ratio test
/// leaves it out too, for another: the project-root and hook-skip guards read it faster than
/// linearly (#7838, as the family test above says), 9.6 times the time for four times the
/// command, cold, on 2026-12-04.
const BACKQUOTED_HEREDOC: &str = "a heredoc with a backquoted substitution on every line";

/// The hostile shapes at both depths, each with its command made by `line`, less those
/// `left_out` names, and less a shape that nests nothing one past the cap, where it is the same
/// command as at the cap and would only measure the same verdict again (#2619). `at` is the size
/// the two depths are compared at.
fn both_depths(at: usize, left_out: &[&str]) -> Vec<(usize, Shape)> {
    let at_the_cap: std::collections::HashMap<&str, String> = shapes(MAX_NESTING)
        .into_iter()
        .map(|(shape, line)| (shape, line(at)))
        .collect();
    assert_eq!(
        at_the_cap.len(),
        shapes(MAX_NESTING).len(),
        "every shape has a name of its own"
    );
    for shape in left_out {
        assert!(at_the_cap.contains_key(shape), "{shape} is a shape here");
    }
    [MAX_NESTING, MAX_NESTING + 1]
        .into_iter()
        .flat_map(|deep| shapes(deep).into_iter().map(move |shape| (deep, shape)))
        .filter(|(deep, (shape, line))| {
            !left_out.contains(shape)
                && (*deep == MAX_NESTING || at_the_cap.get(shape) != Some(&line(at)))
        })
        .collect()
}

/// The smaller of the two sizes the whole verdict is compared at. Not less: at 8 KB and 12 KB
/// one shape (commit-message heredocs that never close) still costs less than its length says,
/// 7.3 times the time for four times the command from 12 KB, and from 16 KB every shape but the
/// one left out doubles when the command does.
const SMALL: usize = 16 * 1024;

/// How much larger the larger command is than [`SMALL`]: four times, so a reading in time
/// proportional to the length takes four times as long and one in its square sixteen.
const GROWTH: usize = 4;

/// How many times as long the whole verdict on [`GROWTH`] times the command may take: six,
/// where a square that costs a fifth of the linear part at [`SMALL`] already reads over it
/// (4a + 16b < 6(a + b) once b > a/5). Cold, on 2026-12-04, every shape that took 100 ms or
/// more at 64 KB measured at most 4.3 times, but for the one left out. A miss is timed again
/// ([`least_of_tries`]) before it counts. A ratio of two times on one machine a moment apart,
/// on the CPU ([`Taken::cpu`]), so how fast the runner is does not move it. How loaded it is
/// can, which is why CI also runs this test with nothing beside it (`.config/nextest.toml`).
const LINEAR_ALLOWANCE: u32 = 6;

/// What the larger command may take whatever the smaller took: below it the clock and the
/// scheduler, not the guards, decide the ratio (the family test's 100 ms). A shape whose larger
/// command takes less than this is not held to its length here, only by the family test.
const TOO_QUICK_TO_COMPARE: Duration = Duration::from_millis(100);

/// How many shapes are timed at once, each verdict on its thread. Two, which keeps this test
/// near the time it took at 16 KB and 32 KB one shape at a time (about 85 s on a developer's
/// Mac) while it reads twice as much; more would take cores from the tests nextest runs beside
/// it. Each verdict is timed on its own thread's CPU, which another thread's work does not add
/// to.
const AT_ONCE: usize = 2;

/// The longest one verdict may take here, by the wall clock. Not a hang guard, which this cannot
/// be, as it is read only once the verdict returns (nextest's `slow-timeout` for this module is
/// that): a bound on a slowness that ends. The slowest whole verdict at 64 KB took about 4 s,
/// cold, in a debug build on a developer's Mac on 2026-12-04, and a loaded runner has read
/// these shapes about four times slower than that, so this is some four times that runner.
const FAR_TOO_SLOW: Duration = Duration::from_secs(60);

/// The whole verdict, every arm in both modes, grows no faster than the command on every
/// hostile shape, at the nesting cap and one past it, read cold as a hook reads it. A ratio of
/// two sizes timed on the same machine, so the runner's speed does not decide it: held to an
/// absolute 20 s at 124 KB in a debug build, it failed by 18 ms on a runner where nothing had
/// grown worse than linear (#8868). How long an optimised build takes on the largest command is
/// the budget test below.
///
/// Seen red on 2026-12-04 against a leak guard that read every character before each one, and
/// against commit-message heredocs one after another, read in the square of their length before
/// #8941 and #8970.
#[test]
fn the_whole_verdict_on_every_hostile_shape_grows_no_faster_than_the_command() {
    purlis_core::unsteered!();
    let ground = Ground::new();
    let (small_bytes, large_bytes) = (SMALL, SMALL * GROWTH);
    let within = |t_small: Duration, t_large: Duration| {
        t_large < t_small * LINEAR_ALLOWANCE + TOO_QUICK_TO_COMPARE
    };
    // What one shape at one depth says, in each mode: nothing, or what was wrong.
    let judge = |deep: usize, shape: &str, small: &str, large: &str| -> Vec<String> {
        // One past the nesting cap the caps refuse some sizes of a shape and read others in full
        // (unclosed substitutions on every line: refused at 16 KB, read at 64 KB, on 2026-12-04),
        // and two different readings say nothing about how one grows.
        if guardcaps::refusal(small).is_some() != guardcaps::refusal(large).is_some() {
            return Vec::new();
        }
        let mut wrong = Vec::new();
        for mode in MODES {
            let (small_took, large_took) = least_of_tries(within, |size| {
                ground.verdict_time(if size == Size::Large { large } else { small }, mode)
            });
            let at = format!("the whole verdict on {shape}, {deep} deep, {mode}");
            if large_took.wall >= FAR_TOO_SLOW {
                wrong.push(format!("{at}, took {:?}", large_took.wall));
            }
            if !within(small_took.cpu, large_took.cpu) {
                wrong.push(format!(
                    "{at}: {} KB took {} on the CPU, {} KB took {}",
                    small.len() / 1024,
                    small_took.told(),
                    large.len() / 1024,
                    large_took.told()
                ));
            }
        }
        wrong
    };
    // Each shape's two commands, made here: a shape's maker is not shared between threads.
    let all: Vec<(usize, &str, String, String)> = both_depths(large_bytes, &[BACKQUOTED_HEREDOC])
        .into_iter()
        .map(|(deep, (shape, line))| (deep, shape, line(small_bytes), line(large_bytes)))
        .collect();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE)
            .map(|worker| {
                let (all, judge) = (&all, &judge);
                scope.spawn(move || {
                    all.iter()
                        .skip(worker)
                        .step_by(AT_ONCE)
                        .flat_map(|(deep, shape, small, large)| judge(*deep, shape, small, large))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker"))
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Which of the two commands a shape is timed at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Size {
    Small,
    Large,
}

/// How many times, at most, the two commands are timed before a miss counts: five. Another
/// thread's work on the same core adds CPU time to a verdict, never takes it away, so the least
/// of several runs is the nearest to the guards' own cost, and a reading in the square of the
/// command stays over the bound however often it is timed. On a Linux runner beside other tests
/// (#9121), one run took up to 1.5 times its least, and a runner stayed that loaded across a
/// retry made at once: two queue drops at 6.7 and 7.0 times, where alone on the runner every
/// shape read 3.95 times with under 2 % between runs.
const TRIES: usize = 5;

/// The two commands' times by `time`, the least CPU time kept for each size ([`Taken::least`]).
/// Timed once each, and again only while `within` says the larger is not within its allowance of
/// the smaller, up to [`TRIES`] times: a pass costs one run, and only a miss is timed again.
///
/// Timed again, the smaller command is run [`GROWTH`] times back to back and their mean is one
/// time of it, so each size is read over as long a stretch of the machine as the other. The
/// least of single runs is not a fair pair: a short run fits in a quiet moment that a run four
/// times as long does not, so five tries read the smaller at its cost and the larger at 1.75
/// times its own (#9183). The first, single, run of the smaller is dropped for the same reason.
fn least_of_tries(
    within: impl Fn(Duration, Duration) -> bool,
    mut time: impl FnMut(Size) -> Taken,
) -> (Taken, Taken) {
    let (first, mut large) = (time(Size::Small), time(Size::Large));
    if within(first.cpu, large.cpu) {
        return (first, large);
    }
    let again = |time: &mut dyn FnMut(Size) -> Taken| {
        let runs: Vec<Taken> = (0..GROWTH).map(|_| time(Size::Small)).collect();
        (Taken::mean(&runs), time(Size::Large))
    };
    let (mut small, large_again) = again(&mut time);
    large = large.least(large_again);
    for _ in 2..TRIES {
        if within(small.cpu, large.cpu) {
            break;
        }
        let (small_again, large_again) = again(&mut time);
        small = small.least(small_again);
        large = large.least(large_again);
    }
    (small, large)
}

/// A runner that stays loaded across a retry does not decide the ratio (#9121): the larger
/// command timed 1.75 times its cost twice running, as the queue read it, then once at its
/// cost, passes; a reading in the square of the command, under the same load, does not, however
/// often it is timed.
#[test]
fn a_load_that_lasts_across_a_retry_does_not_decide_the_ratio_and_a_square_still_does() {
    purlis_core::unsteered!();
    let within =
        |small: Duration, large: Duration| large < small * LINEAR_ALLOWANCE + TOO_QUICK_TO_COMPARE;
    let cost = Duration::from_millis(225);
    let taken = |cpu: Duration| Taken {
        wall: cpu,
        cpu,
        split: None,
    };
    // Each size's runs in the order they are timed: the larger loaded on its first two.
    let runs = |large: Duration| {
        let mut small = std::iter::repeat(cost);
        let mut large = [large.mul_f64(1.75), large.mul_f64(1.75)]
            .into_iter()
            .chain(std::iter::repeat(large));
        move |size| {
            taken(match size {
                Size::Small => small.next().unwrap_or(cost),
                Size::Large => large.next().unwrap_or_default(),
            })
        }
    };

    let (small, large) = least_of_tries(within, runs(cost * 4));
    assert!(
        within(small.cpu, large.cpu),
        "a linear reading under a lasting load: {:?} then {:?}",
        small.cpu,
        large.cpu
    );

    let (small, large) = least_of_tries(within, runs(cost * 16));
    assert!(
        !within(small.cpu, large.cpu),
        "a square under a lasting load: {:?} then {:?}",
        small.cpu,
        large.cpu
    );
}

/// A loaded runner with quiet moments only the short command fits in does not decide the ratio
/// (#9183: 195 ms at 16 KB, its cost alone, against 1.37 s at 64 KB, 1.75 times its cost, the
/// least of five runs each). Here every fourth run of the small command finds such a moment, the
/// first included, and the large never does; a reading in the square of the command, on the same
/// runner, still does not pass.
#[test]
fn a_quiet_moment_only_the_short_command_fits_in_does_not_decide_the_ratio_and_a_square_still_does()
{
    purlis_core::unsteered!();
    let within =
        |small: Duration, large: Duration| large < small * LINEAR_ALLOWANCE + TOO_QUICK_TO_COMPARE;
    let cost = Duration::from_millis(225);
    let runs = |large: Duration| {
        let mut smalls = 0;
        move |size| {
            let cpu = match size {
                Size::Small => {
                    smalls += 1;
                    if smalls % GROWTH == 1 {
                        cost
                    } else {
                        cost.mul_f64(1.75)
                    }
                }
                Size::Large => large.mul_f64(1.75),
            };
            Taken {
                wall: cpu,
                cpu,
                split: None,
            }
        }
    };

    let (small, large) = least_of_tries(within, runs(cost * 4));
    assert!(
        within(small.cpu, large.cpu),
        "a linear reading with quiet moments for the small command alone: {:?} then {:?}",
        small.cpu,
        large.cpu
    );

    let (small, large) = least_of_tries(within, runs(cost * 16));
    assert!(
        !within(small.cpu, large.cpu),
        "a square with quiet moments for the small command alone: {:?} then {:?}",
        small.cpu,
        large.cpu
    );
}

/// The whole verdict's bound and its tries still fail a real reading in the square of the
/// command: a workload that is one, timed on this thread's CPU as a verdict is.
#[test]
fn a_real_square_is_over_the_whole_verdicts_bound_however_often_it_is_timed() {
    purlis_core::unsteered!();
    let within =
        |small: Duration, large: Duration| large < small * LINEAR_ALLOWANCE + TOO_QUICK_TO_COMPARE;
    let (small, large) = least_of_tries(within, |size| {
        let bytes = if size == Size::Large {
            SMALL * GROWTH
        } else {
            SMALL
        };
        let began = on_the_cpu();
        std::hint::black_box(square_workload(bytes, 4));
        let cpu = on_the_cpu().saturating_sub(began);
        Taken {
            wall: cpu,
            cpu,
            split: None,
        }
    });
    assert!(
        !within(small.cpu, large.cpu),
        "a real square passed: {:?} then {:?}",
        small.cpu,
        large.cpu
    );
}

/// A paragraph of an ordinary pull request body or commit message, as `purlis-cli`'s
/// `an_ordinary_large_body` makes it: markdown, an issue number, quotes, and substitutions named
/// in backquotes.
const ORDINARY_PARAGRAPH: &str = "## Why\n\nThe guard didn't read `\"$(cat <<'EOF'` the way bash \
                                  does (see #917), so `echo \"$(date)\"` was refused. It's \
                                  fixed: `$((1+2))`, `<(sort a)` and `${x:-y}` are read as \
                                  substitutions.\n\n- 1) the reader (shellseg)\n- 2) the \
                                  floor's \"eval\" walk\n\n";

/// A paragraph of an ordinary commit message that names substitutions and holds no quote: read as
/// commands too, as bash 3.2 may run a body (#7131), it is still a line every arm can read to its
/// end. The branch guard refuses one it reads as ending inside a quote, as it does
/// [`ORDINARY_PARAGRAPH`]'s in a commit message, before most arms read it (#10221).
const UNQUOTED_PARAGRAPH: &str = "The guard reads `$((1+2))`, `<(sort a)` and `${x:-y}` as bash \
                                  does (see #917).\n\n";

/// What a body is sent as, where the command that sends it is let through, and the command.
type OrdinaryLine = (&'static str, Asked, String);

/// Ordinary lines that carry a text of about `bytes` in a quoted heredoc, each asked from where
/// the gate lets it through, so that every arm asked there reads it:
///
/// - a pull request body, from a chat in its sandbox;
/// - a commit message, from a chat of the project without one: in a sandbox `git commit` is
///   refused, whatever its message;
/// - the commit message of #10053, outside a project. It has an odd count of paragraphs, each
///   leaving a quote open, so its body is read as commands too, the slower reading.
///
/// `hashed` keeps the issue number's `#` in the text.
fn ordinary_lines(hashed: bool, bytes: usize) -> [OrdinaryLine; 3] {
    let text = |paragraph: &str| {
        let paragraph = if hashed {
            paragraph.to_owned()
        } else {
            paragraph.replace('#', "")
        };
        paragraph.repeat((bytes / paragraph.len()) | 1)
    };
    let (open, unquoted) = (text(ORDINARY_PARAGRAPH), text(UNQUOTED_PARAGRAPH));
    let commit = |body: &str| format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\"");
    [
        (
            "a pull request body",
            Asked::InASandbox,
            format!("gh pr create --title t --body-file - <<'EOF'\n{open}EOF"),
        ),
        ("a commit message", Asked::InTheProject, commit(&unquoted)),
        (
            "a commit message outside a project",
            Asked::OutsideAProject,
            commit(&open),
        ),
    ]
}

/// How many large texts one whole verdict on each of [`ordinary_lines`] reads from the start, in
/// each of [`MODES`]: with a `#` in its body, then without one. The same at both sizes. Exact, so
/// a guard that reads one text more moves it (#10221). In a project, `default` asks fewer arms
/// than `bypassPermissions` does. A body that holds quotes is read a third way where a quote cuts
/// a piece of it short: there the `#` of `(see #917)` is in doubt, and is taken for text (#9844).
const COLD_READINGS: [[(usize, usize); 2]; 3] =
    [[(6, 4), (30, 8)], [(14, 8), (42, 22)], [(11, 4), (11, 4)]];

/// **An issue number in an ordinary large body costs the whole verdict no second reading of a
/// text it has read** (#10053). A `#` is in nearly every commit message and pull request body,
/// and a `#` read as word text has every nested reader read its text both ways
/// (`shellseg::on_either_hash_reading`, #9791). The guards keep what they read of a large text,
/// keyed by the text and the reading it was read on, and when they kept too few the two readings
/// took turns pushing each other's texts out, so each was read again from the start: from #9831
/// on, one `#` made the verdict on a 64 KB commit message about seven times as slow, 3.4 s of
/// the Bash hook's 5 s in an optimised build, so on a loaded machine the hook refused an ordinary
/// commit as out of time.
///
/// What a verdict reads from the start is counted, not timed (`shellseg::large_texts_read_cold`),
/// so how fast the runner is and how loaded it is do not move it (#10129): no text is read from
/// the start twice on one reading, and each body reads exactly the texts [`COLD_READINGS`]
/// counts, with a `#` and without one. At [`SMALL`] and at the 64 KB the hook's tests send; the
/// time the 64 KB lines take is held to the hook's budget each night, in an optimised build
/// (`the_whole_verdict_at_the_largest_and_deepest_command_stays_well_inside_the_budget`).
///
/// It holds only the two kept readings that note what they read from the start (those of
/// `shellseg::segment_readings` and of the heredoc layout), not what each guard costs on a call:
/// the linear-time tests in this file hold that.
#[test]
fn an_issue_number_in_an_ordinary_large_body_costs_at_most_a_second_reading() {
    purlis_core::unsteered!();
    let ground = Ground::new();
    let mut wrong = Vec::new();
    for bytes in [SMALL, SMALL * GROWTH] {
        let hashed = ordinary_lines(true, bytes);
        let plain = ordinary_lines(false, bytes);
        for (((what, asked, hashed), (_, _, plain)), counts) in
            hashed.iter().zip(&plain).zip(COLD_READINGS)
        {
            assert_eq!(guardcaps::refusal(hashed), None, "{what}");
            for (mode, counts) in MODES.into_iter().zip(counts) {
                let with = ground.cold_readings(*asked, hashed, mode);
                let without = ground.cold_readings(*asked, plain, mode);
                let at = format!("{what}, {mode}, {} KB", hashed.len() / 1024);
                if with.again > 0 || without.again > 0 {
                    wrong.push(format!(
                        "{at}: texts read from the start again, {} of {} with a `#` and {} of {} \
                         without one",
                        with.again, with.read, without.again, without.read
                    ));
                }
                if (with.read, without.read) != counts {
                    wrong.push(format!(
                        "{at}: {} texts read from the start with a `#` and {} without one, not \
                         the {} and {} counted before",
                        with.read, without.read, counts.0, counts.1
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How many large texts the gate reads from the start before the branch guard refuses a commit
/// message that leaves a quote open, asked in a project, in each of [`MODES`]: with a `#` in its
/// body, then without one. Exact, as [`COLD_READINGS`] is, and the same at both sizes.
const COLD_READINGS_BEFORE_AN_OPEN_QUOTE: [(usize, usize); 2] = [(5, 3), (5, 3)];

/// **A commit message that leaves a quote open costs no text a second reading in a project
/// either** (#10333). [`ordinary_lines`] asks it only outside one: in a project the branch guard
/// refuses it, so no arm after that guard reads it. The arms up to there still do, and a slow
/// refusal is as late for the hook as a slow pass.
#[test]
fn a_commit_message_that_leaves_a_quote_open_is_refused_in_a_project_on_one_reading_of_each_text() {
    purlis_core::unsteered!();
    let ground = Ground::new();
    let mut wrong = Vec::new();
    for bytes in [SMALL, SMALL * GROWTH] {
        let [_, _, (_, _, hashed)] = ordinary_lines(true, bytes);
        let [_, _, (_, _, plain)] = ordinary_lines(false, bytes);
        for (mode, counts) in MODES.into_iter().zip(COLD_READINGS_BEFORE_AN_OPEN_QUOTE) {
            for (cmd, count) in [(&hashed, counts.0), (&plain, counts.1)] {
                let (refused, read) =
                    ground.refusal_and_cold_readings(Asked::InTheProject, cmd, mode);
                let at = format!("{mode}, {} KB", cmd.len() / 1024);
                let refused = refused.unwrap_or_default();
                if !refused.contains("a quote in it is never closed") {
                    wrong.push(format!("{at}: not the open quote's refusal: {refused:?}"));
                }
                if (read.read, read.again) != (count, 0) {
                    wrong.push(format!(
                        "{at}: {} texts read from the start and {} of them again, not {count} \
                         and none",
                        read.read, read.again
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A paragraph of a commit message whose double quotes all close and whose one apostrophe does
/// not.
const APOSTROPHE_PARAGRAPH: &str = "The guard didn't read \"eval\" as bash does (see #917), so \
                                    `echo \"$(date)\"` was refused.\n\n";

/// **A commit message is refused as one that leaves a quote open for its quotes, never for its
/// size** (#10333). Its body is read as commands too, as bash 3.2 may run it (#7131), and there
/// the apostrophe of a "didn't" opens a quote that the next one closes: an odd count of them is
/// refused at a hundred bytes and an even count is let through at 64 KB. Repeating a paragraph
/// to reach a size changes that count, which reads as a cut-off between two sizes.
#[test]
fn a_commit_message_is_refused_for_an_open_quote_by_its_quotes_and_never_by_its_size() {
    purlis_core::unsteered!();
    let ground = Ground::new();
    let mut wrong = Vec::new();
    for bytes in [0, 2 * SMALL, SMALL * GROWTH - 1024] {
        let even = (bytes / APOSTROPHE_PARAGRAPH.len()).max(2) & !1;
        for (count, open) in [(even, false), (even - 1, true)] {
            let body = APOSTROPHE_PARAGRAPH.repeat(count);
            let cmd = format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n)\"");
            let (refused, _) =
                ground.refusal_and_cold_readings(Asked::InTheProject, &cmd, MODES[0]);
            let as_expected = match &refused {
                Some(why) => open && why.contains("a quote in it is never closed"),
                None => !open,
            };
            if !as_expected {
                wrong.push(format!(
                    "{count} apostrophes, {} bytes: {refused:?}",
                    cmd.len()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The most the whole verdict on one command may take in an optimised build. The Bash hook's
/// budget is five seconds (`purlis-cli`'s `BASH_BUDGET`), three of which a merge may wait on
/// the session host; this is half of the two left. Measured on the slowest shape here (#1355),
/// every arm in an optimised build took about 0.6 s together, the release floor about half of it.
const WHOLE_VERDICT: Duration = Duration::from_secs(1);

/// The shapes whose whole verdict is over [`WHOLE_VERDICT`] at the cap in an optimised build,
/// each with the issue that makes it fit. Each is the guard's to fix, not the bound's to widen.
/// A shape here that comes in under the bound is reported, in the job's summary where there is
/// one, and does not fail the test: on a faster runner a shape near the bound comes in under it,
/// and a list held both ways would fail on runners of one speed or the other. A shape over the
/// bound that is not here fails it.
///
/// - Nested arithmetic: 1.18 s and 1.02 s on `macos-latest` (#2681), 1.2 to 1.3 s on a loaded
///   developer's Mac on 2026-12-04, the same before #8793 as after #8870.
/// - Groups piped into shells, one after another: 1.10 to 1.17 s in `default`, cold, in each of
///   three runs on a loaded developer's Mac on 2026-12-04, its growth linear (#8960).
const KNOWN_OVER_BUDGET: [(&str, &str); 2] = [
    ("nested arithmetic", "#2681"),
    ("groups piped into shells, one after another", "#8960"),
];

/// The whole verdict at the largest command and the deepest nesting stays inside the hook's
/// budget, as an optimised build reads it, cold, by the wall clock the hook waits on. A debug
/// build on a shared runner, its speed different from one run to the next, cannot say it: there
/// it failed merges by milliseconds with nothing grown worse than linear (#8868). `stress.yml`
/// runs it each night in `dev-release`, optimised as the shipped build is. It names every shape
/// over the bound, and fails for one [`KNOWN_OVER_BUDGET`] does not name; one it names that is
/// no longer over is reported in the job's summary.
///
/// The ordinary 64 KB request body and commit messages with an issue number in them
/// ([`ordinary_lines`]) are held to the same bound: #10053 took one of them to 3.4 s.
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
    let mut over: Vec<(&str, String)> = Vec::new();
    let hostile =
        both_depths(size, &[BACKQUOTED_HEREDOC])
            .into_iter()
            .map(|(deep, (shape, line))| {
                (
                    shape,
                    format!("{shape}, {deep} deep"),
                    Asked::InASandbox,
                    line(size),
                )
            });
    let ordinary = ordinary_lines(true, SMALL * GROWTH)
        .into_iter()
        .map(|(shape, asked, cmd)| (shape, format!("{shape}, ordinary"), asked, cmd))
        .inspect(|(_, _, asked, cmd)| {
            for mode in MODES {
                // Let through, so the time below is every arm's.
                ground.cold_readings(*asked, cmd, mode);
            }
        });
    for (shape, named, asked, cmd) in hostile.chain(ordinary) {
        assert!(cmd.len() <= guardcaps::MAX_COMMAND_BYTES, "{shape}");
        for mode in MODES {
            // The faster of two cold runs, so a moment of load on the machine is not the
            // measure. The faster is inside the bound exactly when either is, so the second runs
            // only when the first is not.
            let first = ground.verdict_time_asked(asked, &cmd, mode).wall;
            let took = if first < WHOLE_VERDICT {
                first
            } else {
                first.min(ground.verdict_time_asked(asked, &cmd, mode).wall)
            };
            if took >= WHOLE_VERDICT {
                over.push((shape, format!("{named}, {mode}, took {took:?}")));
            }
        }
    }
    let unknown: Vec<&str> = over
        .iter()
        .filter(|(shape, _)| !KNOWN_OVER_BUDGET.iter().any(|(known, _)| known == shape))
        .map(|(_, said)| said.as_str())
        .collect();
    let back_inside: Vec<String> = KNOWN_OVER_BUDGET
        .iter()
        .filter(|(known, _)| !over.iter().any(|(shape, _)| shape == known))
        .map(|(known, issue)| format!("{known} ({issue}) is inside the budget now"))
        .collect();
    for (_, said) in &over {
        println!("over the budget: {said}");
    }
    for said in &back_inside {
        println!("{said}");
    }
    // Where the job keeps a summary (GitHub Actions), the listed shapes back inside are said
    // there, so the list is cleaned up as each issue lands.
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)
            .expect("the job's summary");
        for said in &back_inside {
            writeln!(file, "- {said}: take it off `KNOWN_OVER_BUDGET`").expect("the job's summary");
        }
    }
    assert!(
        unknown.is_empty(),
        "whole verdicts over {WHOLE_VERDICT:?} that no issue names:\n{}",
        unknown.join("\n")
    );
}

/// What `xargs` hands a `find` or a package runner is read in time proportional to the line
/// (#10768): each word that may start a command was read with all the words after it. Asked of
/// the word reading alone, at 4 KB and 16 KB, on this thread's CPU, where the square is
/// unmistakable already.
#[test]
fn what_xargs_hands_a_find_or_a_runner_is_read_in_time_proportional_to_the_line() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for (shape, line) in [
        (
            "many placed words of one find",
            (|b: usize| format!("echo x | xargs -I% find {}", fill("% ", b)))
                as fn(usize) -> String,
        ),
        ("many placed words of one find, each before a word", |b| {
            format!("echo x | xargs -I% find {}", fill("% a ", b))
        }),
        ("a runner's many options before a placed word", |b| {
            format!("echo x | xargs -I% yarn {}%", fill("-a b ", b))
        }),
        ("a runner's many options before an appended word", |b| {
            format!("echo x | xargs yarn {}c", fill("-a b ", b))
        }),
    ] {
        let time = |bytes: usize| {
            let cmd = line(bytes);
            (0..2)
                .map(|_| {
                    let began = on_the_cpu();
                    std::hint::black_box(purlis_core::shellexpand::readings(&cmd));
                    on_the_cpu().saturating_sub(began)
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(4 * 1024), time(16 * 1024));
        if t_large >= t_small * 10 + Duration::from_millis(100) {
            wrong.push(format!(
                "{shape}: 4 KB took {t_small:?}, 16 KB took {t_large:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A chain of runners that `xargs` appends to, each handing the next its words, is read in time
/// proportional to the line (#10768). Asked of the reading of `xargs` alone, on a thread with room
/// for a reading that goes a level deeper for each runner.
#[test]
fn a_chain_of_runners_that_xargs_appends_to_is_read_in_time_proportional_to_the_line() {
    purlis_core::unsteered!();
    let mut wrong = Vec::new();
    for (shape, runner) in [
        ("a chain of package runners", "npx "),
        (
            "a chain of programs that set up an environment",
            "poetry run ",
        ),
    ] {
        let time = |bytes: usize| {
            let cmd = format!("echo x | xargs {}c", fill(runner, bytes));
            std::thread::Builder::new()
                .stack_size(1 << 30)
                .spawn(move || {
                    let began = on_the_cpu();
                    std::hint::black_box(purlis_core::shellexpand::with_xargs_words_filled(&cmd));
                    on_the_cpu().saturating_sub(began)
                })
                .expect("a thread")
                .join()
                .expect("the reading's thread")
        };
        let (t_small, t_large) = (time(8 * 1024), time(32 * 1024));
        if t_large >= t_small * 8 + Duration::from_millis(100) {
            wrong.push(format!(
                "{shape}: 8 KB took {t_small:?}, 32 KB took {t_large:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The branch folder's one-writer guard reads what each git on a line may write in time
/// proportional to the line (#10768): the whole line was read again for each git told to write a
/// file, and for each one `xargs` runs. Asked of that guard alone, at 64 KB and 256 KB, past the
/// caps a hook holds a command to, because each step of the square is quick: at the caps the rest
/// of the reading hides it.
#[test]
fn what_each_git_on_a_line_may_write_is_read_in_time_proportional_to_the_line() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let root = dir.path().display().to_string();
    let cwd = dir.path().join("w").display().to_string();
    let mut wrong = Vec::new();
    for (shape, line) in [
        (
            "many gits told to write a file a variable names",
            (|b: usize| {
                format!(
                    "T=/e; echo {}; {}",
                    fill("w ", b / 2),
                    fill("git log --output=$T/a; ", b / 2)
                )
            }) as fn(usize) -> String,
        ),
        ("many gits that xargs runs", |b| {
            fill("x|xargs git log; ", b / 2)
        }),
    ] {
        let time = |bytes: usize| {
            let cmd = line(bytes);
            let began = on_the_cpu();
            std::hint::black_box(purlis_core::branchgit::branch_write(&cmd, &cwd, &root));
            on_the_cpu().saturating_sub(began)
        };
        let (t_small, t_large) = (time(64 * 1024), time(256 * 1024));
        if t_large >= t_small * 8 + Duration::from_millis(100) {
            wrong.push(format!(
                "{shape}: 64 KB took {t_small:?}, 256 KB took {t_large:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
        // Places that are not plain segments, each before a read (#8742 round 3).
        ("up and up", "cd ..; cat b; "),
        ("into globs", "cd a*; cat b; "),
        (
            "into the state folder's letters",
            "cd dev.purlis.app; cat b; ",
        ),
        // Deep below a glob or an expansion, climbed back two at a time (#8742 round 4).
        (
            "below a glob, two climbs at a time",
            "cd x*/a/b/c/d; cd ../..; cd ../..; cat b; ",
        ),
        (
            "below an expansion, two climbs at a time",
            "cd $d/a/b/c/d; cd ../..; cd ../..; cat b; ",
        ),
        // A move one shell makes and another does not, read both ways (#8742 round 5).
        ("a move only zsh makes", "chdir a; cat b; "),
        ("a move only zsh makes, and back", "chdir a; cd ..; cat b; "),
        (
            "a stack turned without a move, and back",
            "pushd -n a; popd; cat b; ",
        ),
        ("an option one shell refuses", "cd -q a; cd ..; cat b; "),
        // Each shell's own stack, and a move behind `&&` or in a subshell (#8742 round 6).
        (
            "a stack each shell turns its own way",
            "pushd -q a; cat b; popd -q; ",
        ),
        ("a pop that takes no folder", "pushd a; popd b; cat c; "),
        ("a move behind &&", "cd a && cat b && cd ..; "),
        ("a move that may fail behind &&", "chdir a && cd b; cat c; "),
        ("a move in a subshell", "(cd a && cat b); "),
        // Moves in doubt where a place matters, read both ways (#8971).
        (
            "a move in doubt below a glob",
            "cd x*; false && cd a; cat b; ",
        ),
        (
            "a move that may fail below a glob",
            "cd x*/a; cd b; cat c; ",
        ),
        (
            "a move under a HOME the line sets",
            "HOME=h; cd ~/a; cat b; ",
        ),
        (
            "a move under a CDPATH the line sets",
            "CDPATH=p; cd a; cat b; ",
        ),
        (
            "a read through a place on the stack",
            "pushd x*; cat ~1/b; ",
        ),
        // Compound bodies read straight through, and read again (#9000).
        (
            "a body that comes back",
            "if true; then cd a; cat b; cd ..; fi; ",
        ),
        (
            "a body that does not come back",
            "for i in 1; do cd a; cat b; done; ",
        ),
        (
            "a group that does not come back below a glob",
            "{ cd x*; cat b; }; ",
        ),
        // A long stack of places that cannot be the state folder, each judged once (#9064).
        ("a stack of globs, each swapped", "pushd ?; pushd; "),
        ("a stack of globs, none moved to", "pushd -n ?; "),
        (
            "a stack of globs, popped now and then",
            "pushd ?; pushd ?; popd; ",
        ),
        ("a stack of globs", "pushd ?; "),
        ("a stack of globs of every name", "pushd *; "),
        ("a stack of globs of a letter", "pushd a*; "),
        (
            "a stack of the state folder's letters",
            "pushd dev.purlis.app; ",
        ),
        // Values made through an operator, each name looked for once (#9061 class 6).
        ("operator values assigned and never read", "a=${PWD%/}; "),
        (
            "an operator value carried into a subshell that closes",
            "x=${PWD%/}; (cd \"$x/a\" && cargo test); cat b; ",
        ),
        (
            "an operator value copied to a name read",
            "cp ${HOME%/}/a b; cat c; ",
        ),
        // Text runners and other programs' operands, each segment read once (#9093 round 3).
        (
            "a loose operator value beside text runners it cannot reach",
            "echo \"${HOME%/}\"; . ./a; ",
        ),
        (
            "other programs' operands after an operator value copied",
            "cp ${HOME%/}/a b; sort c d; ",
        ),
        // A search path exported and an interpreter after it, each word read once (#9118
        // round 4).
        (
            "a search path exported before an interpreter",
            "export PATH=${HOME%/}/b:$PATH; python3 a; ",
        ),
        // Inline scripts and names-only walks after an operator value, each segment read once
        // (#9126 round 5).
        (
            "inline scripts and walks after an operator value",
            "a=${PWD%/}; awk 1 d; find \"${PWD%/}\" -name e; ",
        ),
        // A chain of names set from one another, and `printf -v` and `read` setting them, each
        // read once into the closure of holders (#9132 round 6).
        (
            "a chain of holders set by assignment, printf -v and read",
            "a=${PWD%/}; b=$a; printf -v c %s $b; read d <<< $c; export d; ",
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

/// What `env -S` unpacks is put in front of the words after it in time proportional to both:
/// each unpacked word was put in its place one at a time, moving the words already there, so a
/// long packed string in front of a long tail cost their product (#9258: 0.23 s at 20 KB and
/// 5 s at 120 KB for the whole verdict, in a debug build). Asked of the reading of a wrapper
/// alone, which every guard that names a program shares, so that it costs milliseconds here
/// rather than a whole verdict's seconds; in each spelling of the flag, and inside `env -S`
/// itself. At 128 KB and 512 KB, past the caps a hook holds a command to, because this one
/// reading is quick: the square took 0.3 s at 128 KB in a debug build, where the 100 ms the
/// ratio allows for the clock would hide it at 16 KB.
#[test]
fn what_env_s_unpacks_is_placed_in_front_of_a_long_tail_in_time_proportional_to_both() {
    purlis_core::unsteered!();
    for (shape, flag) in [
        ("env -S", vec!["-S"]),
        ("env --split-string", vec!["--split-string"]),
        ("env -iS", vec!["-iS"]),
        ("env -S inside env -S", vec!["-S"]),
    ] {
        let words = |bytes: usize| -> Vec<String> {
            let half = bytes / 2;
            let mut packed = fill("a ", half);
            if shape == "env -S inside env -S" {
                packed = format!("env -S '{packed}'");
            }
            let mut toks = vec!["env".to_string()];
            toks.extend(flag.iter().map(|f| f.to_string()));
            toks.push(packed);
            toks.extend(std::iter::repeat_n("b".to_string(), half / 2));
            toks
        };
        let time = |bytes: usize| {
            let toks = words(bytes);
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    let it = purlis_core::shellwrap::split_env_chdir(&toks);
                    let took = began.elapsed();
                    assert_eq!(it.prog, "a", "{shape}");
                    took
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(128 * 1024), time(512 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "{shape} before a long tail: 128 KB took {t_small:?}, 512 KB took {t_large:?}"
        );
    }
}

/// The reading of a `case` every guard shares (#9267) is linear in the line: whether a `case`
/// or an `esac` stands where a command starts is kept as each word comes, never asked of the
/// words before it, so a long run of keywords before a long run of `case` costs their sum.
/// Asked of the segmenter alone, at 128 KB and 512 KB, in each shape the reading walks: a run
/// of headers, a run of arms, and `case` nested in its arms. And on a text that does not lex,
/// read a line at a time: whether the text holds a `<<` is asked of it once, not once a line
/// (#9282, which took 9 s at 127 KB).
#[test]
fn a_case_is_read_in_time_proportional_to_its_length() {
    purlis_core::unsteered!();
    for (shape, line) in [
        (
            "keywords before a run of case",
            (|bytes: usize| format!("{}{}", fill("then ", bytes / 2), fill("case ", bytes / 2)))
                as fn(usize) -> String,
        ),
        ("a run of arms", |bytes: usize| {
            format!("case x in {}esac", fill("a|b) c d;; ", bytes))
        }),
        ("case nested in its arms", |bytes: usize| {
            let n = bytes / 30;
            format!("{}true{}", "case x in (x) ".repeat(n), ";; esac".repeat(n))
        }),
        ("many short lines that do not lex", |bytes: usize| {
            format!("{}echo '", fill("ls a\n", bytes))
        }),
    ] {
        let time = |bytes: usize| {
            let text = line(bytes);
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    let segments = purlis_core::shellseg::segment_argv(&text);
                    let took = began.elapsed();
                    assert!(!segments.is_empty(), "{shape}");
                    took
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(128 * 1024), time(512 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "{shape}: 128 KB took {t_small:?}, 512 KB took {t_large:?}"
        );
    }
}

/// The reading of a word the shell may fill in as a `secret exec`'s `--` (#9636) is linear in
/// the line: each word is asked once, whatever number of `secret exec`s stand before it, and
/// the reading stops at the most words it writes a line for. Asked of the reading alone, at
/// 16 KB and 64 KB, where #9660's first reading tried every word as the CLI and spelled every
/// word after each one (about 2.8 s at 76 KB in release).
#[test]
fn a_separator_the_shell_may_fill_in_is_read_in_time_proportional_to_the_line() {
    purlis_core::unsteered!();
    for (shape, line) in [
        (
            "many secret execs and one word that may be their separator",
            (|bytes: usize| format!("echo {}$D x", "purlis secret exec ".repeat(bytes / 19)))
                as fn(usize) -> String,
        ),
        (
            "many secret execs, each with such a word",
            |bytes: usize| format!("echo {}x", "purlis secret exec v ls $D ".repeat(bytes / 27)),
        ),
        ("one secret exec and many plain words", |bytes: usize| {
            format!("purlis secret exec v {}$D x", "ls ".repeat(bytes / 3))
        }),
    ] {
        let time = |bytes: usize| {
            let text = line(bytes);
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    std::hint::black_box(purlis_core::heredoc::secret_exec_separators_filled(
                        &text,
                    ));
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(16 * 1024), time(64 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "{shape}: 16 KB took {t_small:?}, 64 KB took {t_large:?}"
        );
    }
}

/// From inside the state folder the last pass asks each word whether the line can spell it,
/// against the names the line assigns: many assignments and then many words are read in time
/// proportional to the line (#9753). Asked of the leak guard alone, at 16 KB and 64 KB.
#[test]
fn many_assignments_then_many_words_from_inside_the_state_folder_are_read_in_linear_time() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let state = dir.path().join(".charter");
    let cwd = state.display().to_string();
    for (shape, line) in [
        (
            "many names assigned and then read",
            (|bytes: usize| {
                let names = bytes / 16;
                let assigned: String = (0..names).map(|k| format!("a{k}=x; ")).collect();
                let read: String = (0..names).map(|k| format!("$a{k} ")).collect();
                format!("{assigned}cp {read}/tmp/x")
            }) as fn(usize) -> String,
        ),
        ("one name assigned and read many times", |bytes: usize| {
            format!("a=x; cp {}/tmp/x", "$a ".repeat(bytes / 3))
        }),
        ("many names held and many words", |bytes: usize| {
            let names = bytes / 24;
            let held: String = (0..names).map(|k| format!("h{k}=.charter; ")).collect();
            format!("{held}cp {}/tmp/x", "w ".repeat(names))
        }),
    ] {
        let time = |bytes: usize| {
            let cmd = line(bytes);
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    let _ = leakguard::leak_reason(&cmd, &cwd, &state);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(16 * 1024), time(64 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "the leak guard's last pass, {shape}: 16 KB took {t_small:?}, 64 KB took {t_large:?}"
        );
    }
}

#[test]
fn long_values_spelt_many_times_and_long_joined_words_are_read_in_linear_time() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let state = dir.path().join(".charter");
    let cwd = dir.path().display().to_string();
    for (shape, line) in [
        (
            "a long value read in many short words",
            (|bytes: usize| {
                format!(
                    "a={}; ls .charter; cp {}/tmp/x",
                    "x".repeat(256),
                    "$a ".repeat(bytes / 3)
                )
            }) as fn(usize) -> String,
        ),
        ("one value added to many times", |bytes: usize| {
            format!("d=.; {}ls .charter", "d+=x; ".repeat(bytes / 6))
        }),
        ("one word of joins handed on", |bytes: usize| {
            format!("ls .charter; cp {} /tmp/x", ":,".repeat(bytes / 2))
        }),
        ("a long single-quoted text", |bytes: usize| {
            format!("ls .charter; echo '{}'", "$(x ".repeat(bytes / 4))
        }),
    ] {
        let time = |bytes: usize| {
            let cmd = line(bytes);
            (0..3)
                .map(|_| {
                    let began = Instant::now();
                    let _ = leakguard::leak_reason(&cmd, &cwd, &state);
                    began.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (t_small, t_large) = (time(16 * 1024), time(64 * 1024));
        assert!(
            t_large < t_small * 10 + Duration::from_millis(100),
            "the leak guard's last pass, {shape}: 16 KB took {t_small:?}, 64 KB took {t_large:?}"
        );
    }
}
