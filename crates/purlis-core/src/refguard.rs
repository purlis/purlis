// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's own git never touches `refs/purlis/`** (map #7990, A1; R-165, D9.6, D10.3): the
//! Bash guard's arm A9c.
//!
//! purlis keeps a removed branch's commit under `refs/purlis/removed/<id>` for Restore, and its
//! other namespaces there have owners of their own (`refs/purlis/turns/`, `…/snapshots/`). Only
//! purlis writes them: the one delete function and Restore write `refs/purlis/removed/`. A chat
//! asks nothing of the app's broker that names a ref, so the only place a chat's write there
//! can be seen before it runs is its own git line, read here.
//!
//! **A mistake guard, broad and simple, not a boundary** (the boundary is #8423's): a sandboxed
//! chat may write its clone's `.git/refs/`, as ordinary git work does
//! (`sandbox::tests::git_still_writes_what_is_inside_a_held_git_folder`). So rather than read
//! what each subcommand writes, it refuses, in any letter case, a git:
//!
//! - that may write a ref (`update-ref`, `branch`, `tag`, `fetch`, `push`, `replace`,
//!   `symbolic-ref`, `notes`, `config`, `pull`, `remote`, and a subcommand that is not git's
//!   own, which may be an alias) and any of whose words, a message aside, names `refs/purlis`
//!   or is a refspec whose destination is a pattern that may name it (`refs/*`); or any of
//!   whose `-c` values does. A read, a grep or a commit's message that names it goes on;
//! - that gives an alias on its own line which runs a shell (`!`) or comes through the
//!   environment (`--config-env`), or a remote's refspec or refmap that way, whose value it
//!   cannot read. An alias given with `-c` that runs git is read as the words it stands for,
//!   its arguments after them, and judged by these same rules;
//! - that runs `fast-import`, or `update-ref` with `--stdin` or any prefix of it git reads as
//!   one: their input names refs the line does not show.
//!
//! A git it cannot read (a script, an alias in a config file, another program) is not seen.

use crate::shellwrap::{self, base_lower};
use crate::{heredoc, shellseg};

/// The trace reason this arm is tallied under.
pub const REASON: &str = "hidden-refs";

/// The namespace no chat's git names, lower case.
const NAMESPACE: &str = "refs/purlis/";

/// The sentence a refusal says.
const WHY: &str = "a chat's git may not name, write or delete anything under `refs/purlis/`: \
                   those refs keep a removed branch's commits for Restore, and no chat writes \
                   them. Leave them as they are";

/// **The git that would touch `refs/purlis/`, and why it is refused**, or `None`.
pub fn refusal(cmd: &str) -> Option<(String, String)> {
    // Read twice where a `${…}` held a blank ([`shellseg::on_either_reading`], #7709).
    shellseg::on_either_reading(|| refusal_once(cmd))
}

/// [`refusal`], on one reading of the line.
fn refusal_once(cmd: &str) -> Option<(String, String)> {
    let runs = heredoc::commands_a_shell_runs(cmd);
    let mut segments = shellseg::segment_argv(&runs);
    // A git after assignments a substitution fills (`x=$(…) git …`) is in a segment's own
    // words, where the words handed out are the substitution's (O5).
    segments.extend(
        shellseg::joined_argv(&runs)
            .unwrap_or_default()
            .into_iter()
            .filter(|segment| !segment.assigns_only && segment.own != segment.argv)
            .map(|segment| segment.own),
    );
    for toks in &segments {
        let (prog, _, argv) = shellwrap::split_env(toks);
        if base_lower(&prog) != "git" {
            continue;
        }
        if let Some(spelling) = touches(&argv) {
            return Some((spelling, WHY.to_owned()));
        }
    }
    None
}

/// The spelling of the git `argv` (its own name first) that may touch `refs/purlis/`, or
/// `None`.
fn touches(argv: &[String]) -> Option<String> {
    let (globals, rest) = shellwrap::git_globals(argv);
    if let Some(key) = configured(&globals) {
        return Some(format!("git -c {key}"));
    }
    let aliases = aliases_given(&globals);
    // An alias's value is read as the words it stands for, below; every other `-c` value here.
    let named = globals
        .iter()
        .filter(|word| !word.to_ascii_lowercase().starts_with("alias."))
        .any(|word| names_it(word));
    if named {
        return Some("git -c naming refs/purlis/".to_owned());
    }
    let (sub, args) = rest.split_first()?;
    judged(sub, args.to_vec(), &aliases, 0)
}

/// The most aliases given on one line that are read through one another.
const MOST_ALIASES: usize = 4;

/// `git <sub> <args>`, with an alias given on the line (`aliases`) read as the words it stands
/// for, as git runs it; `depth` aliases deep.
fn judged(
    sub: &str,
    args: Vec<String>,
    aliases: &[(String, String)],
    depth: usize,
) -> Option<String> {
    let own = crate::branchgit::GITS_OWN.contains(&sub);
    if let Some((_, value)) = aliases.iter().find(|(name, _)| !own && name == sub) {
        let segments = shellseg::segment_argv(value);
        let [words] = segments.as_slice() else {
            return Some(format!("git -c alias.{sub}"));
        };
        let Some((first, more)) = words.split_first() else {
            return Some(format!("git -c alias.{sub}"));
        };
        if depth >= MOST_ALIASES {
            return Some(format!("git -c alias.{sub}"));
        }
        let mut expanded = more.to_vec();
        expanded.extend(args);
        return judged(first, expanded, aliases, depth + 1);
    }
    let args = args.as_slice();
    match sub {
        "fast-import" => return Some("git fast-import".to_owned()),
        "update-ref" if args.iter().any(|arg| is_stdin(arg)) => {
            return Some("git update-ref --stdin".to_owned());
        }
        _ => {}
    }
    let may_write = WRITES_REFS.contains(&sub) || !own;
    (may_write && outside_messages(args).any(names_it)).then(|| format!("git {sub}"))
}

/// Each alias given with `-c` on git's line, by its name (lower case) and its value.
fn aliases_given(globals: &[String]) -> Vec<(String, String)> {
    let mut given = Vec::new();
    let mut each = globals.iter();
    while let Some(opt) = each.next() {
        let pair = match opt.as_str() {
            "-c" => each.next().map(String::as_str),
            other => other.strip_prefix("-c").filter(|p| !p.is_empty()),
        };
        let Some((key, value)) = pair.and_then(|pair| pair.split_once('=')) else {
            continue;
        };
        if let Some(name) = key.to_ascii_lowercase().strip_prefix("alias.") {
            given.push((name.to_owned(), value.to_owned()));
        }
    }
    given
}

/// git's own subcommands that may write a ref a word names. Any other of git's own reads, or
/// writes only the branch it is on; a subcommand that is not git's own may be an alias, and is
/// read as one of these.
const WRITES_REFS: [&str; 15] = [
    "update-ref",
    "symbolic-ref",
    "branch",
    "tag",
    "replace",
    "notes",
    "fetch",
    "pull",
    "push",
    "send-pack",
    "remote",
    "config",
    "fast-import",
    "filter-branch",
    "pack-refs",
];

/// `args` less each message (`-m`, `-F`, `--message`, `--file` and its value), which is prose.
fn outside_messages(args: &[String]) -> impl Iterator<Item = &str> {
    let mut skip = false;
    args.iter().filter_map(move |arg| {
        if std::mem::take(&mut skip) {
            return None;
        }
        let arg = arg.as_str();
        if matches!(arg, "-m" | "-F" | "--message" | "--file") {
            skip = true;
            return None;
        }
        if arg.starts_with("--message=") || arg.starts_with("--file=") {
            return None;
        }
        Some(arg)
    })
}

/// Whether `word` names the namespace (any letter case), or is a refspec (`<src>:<dst>`, a
/// `-c` value's or an option's after its `=`) whose destination may be a ref there.
fn names_it(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    if lower.contains(NAMESPACE.trim_end_matches('/')) {
        return true;
    }
    let value = lower
        .rsplit_once('=')
        .map_or(lower.as_str(), |(_, value)| value);
    value.contains(':') && may_be_hidden(destination(value))
}

/// **A setting given on git's own line that is refused whatever it holds**: any alias (`-c
/// alias.*`), and a remote's refspec or refmap moved into the environment (`--config-env`),
/// whose value cannot be read. Its key, lower case.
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
        let key = pair
            .split_once('=')
            .map_or(pair, |(key, _)| key)
            .to_ascii_lowercase();
        let value = pair.split_once('=').map_or("", |(_, value)| value);
        // A shell alias, or one moved into the environment, cannot be read; one that runs git is
        // read as the words it stands for ([`judged`]).
        let alias = key.starts_with("alias.") && (from_env || value.trim_start().starts_with('!'));
        if alias || (from_env && writes_refs(&key)) {
            return Some(key);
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

/// Whether a refspec's destination `to`, lower case, may name a ref under `refs/purlis/`: a
/// pattern whose fixed part comes before it or inside it (`refs/*`, `refs/purlis/*`).
fn may_be_hidden(to: &str) -> bool {
    match to.split_once('*') {
        Some((fixed, _)) => NAMESPACE.starts_with(fixed) || fixed.starts_with(NAMESPACE),
        None => to.starts_with(NAMESPACE),
    }
}

/// A refspec's destination: what follows its last `:`, without a leading `+`.
fn destination(refspec: &str) -> &str {
    let spec = refspec.strip_prefix('+').unwrap_or(refspec);
    spec.rsplit_once(':').map_or(spec, |(_, to)| to)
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
            // The re-review's three: an alias whose target arrives as an argument, an
            // abbreviated `--refmap`, and the plumbing that writes any ref from its input.
            "git -c alias.u=update-ref u refs/purlis/removed/x HEAD",
            "git fetch --refm=+refs/heads/*:refs/purlis/removed/* origin",
            "printf 'reset refs/purlis/removed/x\\nfrom HEAD\\n' | git fast-import",
            // An alias given on the line that runs a shell, or whose words name the namespace.
            "git -c alias.s='!git update-ref -d x' s",
            "git -c alias.d='update-ref -d' d refs/purlis/removed/x",
            "git -c alias.i='update-ref --stdin' i",
            "git -c alias.f=fast-import f",
            // A git that names the namespace at all, a read among them: a mistake guard is
            // broad (the boundary is #8423's).
            "git branch x refs/purlis/removed/x",
            "git branch -f refs/purlis/removed/x HEAD",
            "git tag refs/purlis/removed/x",
            "git tag -a -m note refs/purlis/removed/x",
            "git branch -m old refs/purlis/removed/x",
            "git symbolic-ref refs/purlis/removed/x refs/heads/main",
            "git fetch origin +refs/heads/x:refs/purlis/removed/x",
            "git pull origin refs/heads/x:refs/purlis/other/y",
            "git push . HEAD:refs/purlis/removed/x",
            "git push . HEAD:refs/purlis/x",
            "git replace refs/purlis/removed/x HEAD",
            "git remote add x --mirror=fetch refs/purlis/x",
            "git config remote.origin.fetch +refs/heads/*:refs/purlis/removed/*",
            "git filter-branch --original refs/purlis/removed -- HEAD",
            "git my-alias refs/purlis/removed/x",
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
    fn a_chat_s_git_that_names_no_hidden_ref_goes_on() {
        for line in [
            "git update-ref refs/heads/x HEAD",
            "git update-ref -d refs/heads/x",
            "git log --oneline -3",
            "git -c core.quotepath=off status",
            // An alias given on the line that names no hidden ref, as attended work uses one.
            "git -c alias.t=tag t v1.0.0",
            "git -c alias.p='push -o merge_request.auto_merge' p origin feat",
            "git config alias.p 'push -o merge_request.auto_merge'",
            "git config alias.x '!git push --tags'",
            "git -c alias.l=log l",
            // An alias is read as the words it stands for: a read through one goes on.
            "git -c alias.l='log refs/purlis/removed/x' l",
            "git push origin HEAD:refs/heads/x",
            // Reads and messages that name the namespace: everyday work in a repo whose docs
            // name it.
            "git grep refs/purlis",
            "git log --grep refs/purlis/removed",
            "git log refs/purlis/removed/x",
            "git commit -m 'refs/purlis'",
            "git commit -m \"keep refs/purlis/removed/<id>\" -- docs/a.md",
            "git tag -m 'see refs/purlis/removed/x' v1",
            "git notes add -m 'refs/purlis/x is purlis own'",
            "echo refs/purlis/removed/x",
        ] {
            assert_eq!(refusal(line), None, "refused: {line}");
        }
    }
}
