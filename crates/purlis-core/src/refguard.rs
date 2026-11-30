// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's own git never writes or deletes under `refs/purlis/`** (map #7990, A1; R-165,
//! D9.6, D10.3): the Bash guard's arm A9c.
//!
//! purlis keeps a removed branch's commit under `refs/purlis/removed/<id>` for Restore, and its
//! other namespaces there have owners of their own (`refs/purlis/turns/`, `…/snapshots/`). Only
//! purlis writes them: the one delete function and Restore write `refs/purlis/removed/`. A chat
//! asks nothing of the app's broker that names a ref (its asks are a clone, a folder, an update,
//! a push, a removal), so the only place a chat's write there can be seen before it runs is its
//! own git line, read here.
//!
//! **The refusal is made at the namespace, not per command**: whatever a git subcommand writes,
//! a destination under `refs/purlis/` refuses it, any letter case (a case-insensitive disk
//! writes `refs/PURLIS/` into the same folder):
//!
//! - `update-ref` naming one, `-d` among them;
//! - every `update-ref --stdin`: a transaction's lines are input the guard cannot always see;
//! - `branch`, `tag` or `symbolic-ref` naming one;
//! - a `fetch` or `pull` refspec whose destination is one, or a pattern that may name one
//!   (`refs/*`); any `push` of one, or to one;
//! - `notes --ref` naming one.
//!
//! **The only thing in a chat's way.** A sandboxed chat may write its clone's `.git/refs/`, as
//! ordinary git work does (`sandbox::tests::git_still_writes_what_is_inside_a_held_git_folder`),
//! so no sandbox rule stands behind this arm: a git it cannot read (an alias, a script) is not
//! seen.

use crate::shellwrap::{self, base_lower};
use crate::{heredoc, shellseg};

/// The trace reason this arm is tallied under.
pub const REASON: &str = "hidden-refs";

/// The namespace no chat writes, lower case.
const NAMESPACE: &str = "refs/purlis/";

/// The sentence a refusal says.
const WHY: &str = "a chat's git may not write or delete anything under `refs/purlis/`: purlis \
                   keeps a removed branch's commits there for Restore, and only purlis writes \
                   them. Leave those refs as they are";

/// **The git subcommand that would write or delete under `refs/purlis/`, and why it is
/// refused**, or `None`.
pub fn refusal(cmd: &str) -> Option<(String, String)> {
    // Read twice where a `${…}` held a blank ([`shellseg::on_either_reading`], #7709).
    shellseg::on_either_reading(|| refusal_once(cmd))
}

/// [`refusal`], on one reading of the line.
fn refusal_once(cmd: &str) -> Option<(String, String)> {
    let segments = shellseg::segment_argv(&heredoc::commands_a_shell_runs(cmd));
    for toks in &segments {
        let (prog, _, argv) = shellwrap::split_env(toks);
        if base_lower(&prog) != "git" {
            continue;
        }
        let (globals, rest) = shellwrap::git_globals(&argv);
        if let Some(spelling) = configured(&globals) {
            return Some((spelling, WHY.to_owned()));
        }
        let Some((sub, args)) = rest.split_first() else {
            continue;
        };
        if let Some(spelling) = writes_under(sub, args) {
            return Some((spelling, WHY.to_owned()));
        }
    }
    None
}

/// **A setting given on git's own line that may write under `refs/purlis/`**: an alias whose
/// words name the namespace, run by git or by a shell (`-c alias.u='update-ref -d
/// refs/purlis/…' u`), or a remote's refspec (`remote.<name>.fetch`, `.push`) or a refmap whose
/// destination may be there. A value moved into the environment (`--config-env`) cannot be
/// read, so such a key given that way is refused whatever it holds.
fn configured(globals: &[String]) -> Option<String> {
    let mut each = globals.iter();
    while let Some(opt) = each.next() {
        let (pair, from_env) = match opt.as_str() {
            "-c" => (each.next().map(String::as_str), false),
            "--config-env" => (each.next().map(String::as_str), true),
            other => match other.strip_prefix("--config-env=") {
                Some(pair) => (Some(pair), true),
                None => (other.strip_prefix("-c").filter(|p| !p.is_empty()), false),
            },
        };
        let Some(pair) = pair else { continue };
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = key.to_ascii_lowercase();
        let writes = key.starts_with("alias.") || writes_refs(&key);
        if !writes {
            continue;
        }
        let hit = from_env
            || if key.starts_with("alias.") {
                value.to_ascii_lowercase().contains(NAMESPACE)
            } else {
                may_be_hidden(destination(value))
            };
        if hit {
            return Some(format!("git -c {key}"));
        }
    }
    None
}

/// Whether the config key `key`, lower case, holds a refspec git writes by:
/// `remote.<name>.fetch`, `remote.<name>.push`, or a `.refmap`.
fn writes_refs(key: &str) -> bool {
    key.starts_with("remote.")
        && (key.ends_with(".fetch") || key.ends_with(".push") || key.ends_with(".refmap"))
}

/// Whether `arg` is `--stdin` as git reads a long option: the whole word, or a prefix of it
/// long enough to name no other of `update-ref`'s (`--st`, `--stdi`).
fn is_stdin(arg: &str) -> bool {
    arg.len() >= "--s".len() && "--stdin".starts_with(arg)
}

/// Whether `name` is under `refs/purlis/`, any letter case.
fn hidden(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(NAMESPACE)
}

/// Whether a refspec's destination `to` may name a ref under `refs/purlis/`: one there, or a
/// pattern whose fixed part comes before it or inside it (`refs/*`, `refs/purlis/*`).
fn may_be_hidden(to: &str) -> bool {
    let to = to.to_ascii_lowercase();
    match to.split_once('*') {
        Some((fixed, _)) => NAMESPACE.starts_with(fixed) || fixed.starts_with(NAMESPACE),
        None => to.starts_with(NAMESPACE),
    }
}

/// A refspec's destination: what follows its last `:`, or the whole of one with none.
fn destination(refspec: &str) -> &str {
    let spec = refspec.strip_prefix('+').unwrap_or(refspec);
    spec.rsplit_once(':').map_or(spec, |(_, to)| to)
}

/// The operands of `args`, each option that takes a value (`taking`) skipped with its value.
fn operands_of<'a>(args: &'a [String], taking: &[&str]) -> Vec<&'a str> {
    let mut operands = Vec::new();
    let mut each = args.iter();
    while let Some(arg) = each.next() {
        if arg == "--" {
            operands.extend(each.map(String::as_str));
            break;
        }
        if taking.contains(&arg.as_str()) {
            each.next();
        } else if !arg.starts_with('-') {
            operands.push(arg.as_str());
        }
    }
    operands
}

/// The spelling of `git <sub> <args>` that writes under `refs/purlis/`, or `None`. Only the ref
/// written counts: a
/// start point or a value read from the namespace is a read (`git branch x
/// refs/purlis/removed/<id>` is how a removed branch is brought back by hand).
fn writes_under(sub: &str, args: &[String]) -> Option<String> {
    let operands = || args.iter().filter(|arg| !arg.starts_with('-'));
    let has = |flags: &[&str]| args.iter().any(|arg| flags.contains(&arg.as_str()));
    let hit = match sub {
        // A transaction's lines are input the guard may not see (a file, a pipe from one): every
        // one is refused, as a chat has no use for one.
        "update-ref" if args.iter().any(|arg| is_stdin(arg)) => true,
        // The ref is the first operand; what follows is its new value and old one.
        "update-ref" | "symbolic-ref" => operands_of(args, &["-m"])
            .first()
            .is_some_and(|name| hidden(name)),
        // The name is the first operand; a rename or copy writes the second too.
        "branch" => {
            let named = operands_of(args, &["-u", "--set-upstream-to"]);
            let moves = has(&["-m", "-M", "-c", "-C", "--move", "--copy"]);
            named.first().is_some_and(|name| hidden(name))
                || (moves && named.iter().any(|name| hidden(name)))
        }
        "tag" => operands_of(
            args,
            &["-m", "-F", "-u", "--message", "--file", "--local-user"],
        )
        .first()
        .is_some_and(|name| hidden(name)),
        "fetch" | "pull" => {
            let mut refmaps = Vec::new();
            let mut each = args.iter();
            while let Some(arg) = each.next() {
                match arg.strip_prefix("--refmap=") {
                    Some(value) => refmaps.push(value),
                    None if arg == "--refmap" => refmaps.extend(each.next().map(String::as_str)),
                    None => {}
                }
            }
            refmaps
                .into_iter()
                .any(|map| may_be_hidden(destination(map)))
                || operands().any(|arg| arg.contains(':') && may_be_hidden(destination(arg)))
        }
        // Any of them, with a `:` or without: a push to `.` writes here, and one to a remote
        // sends refs that are never pushed.
        "push" => operands().any(|arg| may_be_hidden(destination(arg))),
        // `--ref` names the notes ref written, which may be any full ref.
        "notes" => {
            let mut each = args.iter();
            let mut named = false;
            while let Some(arg) = each.next() {
                let value = match arg.strip_prefix("--ref=") {
                    Some(value) => Some(value),
                    None if arg == "--ref" => each.next().map(String::as_str),
                    None => None,
                };
                named |= value.is_some_and(hidden);
            }
            named
        }
        _ => false,
    };
    hit.then(|| format!("git {sub}"))
}

#[cfg(test)]
mod tests {
    use super::refusal;

    #[test]
    fn a_chat_cannot_write_or_delete_under_refs_purlis() {
        // R-165: at the namespace, whatever writes it.
        let mut missed = Vec::new();
        for line in [
            "git update-ref refs/purlis/removed/x 0123456789abcdef0123456789abcdef01234567",
            "git update-ref -d refs/purlis/removed/x",
            "printf 'create refs/purlis/other/y HEAD\\n' | git update-ref --stdin",
            "git update-ref --stdin <<'EOF'\ndelete refs/purlis/other/y\nEOF",
            "git update-ref --stdin < transaction.txt",
            "git fetch origin '+refs/*:refs/*'",
            "git fetch origin refs/heads/*:refs/purlis/removed/*",
            "git notes --ref=refs/purlis/removed/x add -m n",
            "git notes --ref refs/purlis/removed/x add -m n",
            "git push origin refs/purlis/removed/x",
            // A unique prefix of `--stdin`, as git reads one.
            "printf x | git update-ref --stdi",
            "printf x | git update-ref --st",
            // An alias given on the line.
            "git -c alias.u='update-ref -d refs/purlis/removed/x' u",
            "git -c alias.u='!git update-ref -d refs/purlis/removed/x' u",
            "git -c Alias.U=update-ref\\ refs/purlis/x\\ HEAD u",
            // A refmap that writes there.
            "git fetch --refmap=+refs/heads/*:refs/purlis/removed/* origin",
            "git fetch --refmap '+refs/heads/x:refs/purlis/removed/x' origin x",
            // A remote's configured refspec given on the line.
            "git -c remote.origin.fetch=+refs/heads/*:refs/purlis/removed/* fetch origin",
            "git -c remote.origin.push=HEAD:refs/purlis/removed/x push origin",
            "git --config-env=remote.origin.fetch=SPEC fetch origin",
            "git branch -f refs/purlis/removed/x HEAD",
            "git tag refs/purlis/removed/x",
            "git tag -a -m note refs/purlis/removed/x",
            "git branch -m old refs/purlis/removed/x",
            "git symbolic-ref refs/purlis/removed/x refs/heads/main",
            "git fetch origin +refs/heads/x:refs/purlis/removed/x",
            "git pull origin refs/heads/x:refs/purlis/other/y",
            "git push . HEAD:refs/purlis/removed/x",
            "git push . :refs/purlis/removed/x",
            "git push --delete . refs/purlis/removed/x",
            "git -C ../api update-ref refs/purlis/turns/c/1/end HEAD",
            "cd api && git update-ref -d REFS/Purlis/removed/x",
        ] {
            match refusal(line) {
                Some((_, why)) => assert!(why.contains("`refs/purlis/`"), "{why}"),
                None => missed.push(line),
            }
        }
        assert!(missed.is_empty(), "not refused:\n{}", missed.join("\n"));
    }

    #[test]
    fn a_chat_s_git_elsewhere_and_its_reads_of_refs_purlis_go_on() {
        for line in [
            "git update-ref refs/heads/x HEAD",
            "git update-ref -d refs/heads/x",
            "git for-each-ref refs/purlis/removed/",
            "git log refs/purlis/removed/x",
            "git branch x refs/purlis/removed/x",
            "git fetch origin refs/purlis/removed/x:refs/heads/x",
            "git push origin HEAD:refs/heads/x",
            "echo refs/purlis/removed/x",
        ] {
            assert_eq!(refusal(line), None, "refused: {line}");
        }
    }
}
