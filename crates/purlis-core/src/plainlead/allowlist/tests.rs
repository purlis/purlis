// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::path::Path;

use super::*;

/// The leak guard and the commit guard, whole, as the tool gate asks them.
fn refused_by_the_guards(cmd: &str) -> bool {
    crate::leakguard::leak_reason(cmd, "", Path::new("/nonexistent-plane-state")).is_some()
        || crate::commitguard::hook_skip_hit(cmd, "").is_some()
}

/// The allowlist's refusal of a line, by either guard.
fn tier1(cmd: &str) -> Option<Refusal> {
    refusal(cmd, Guard::Leak).or_else(|| refusal(cmd, Guard::Commit))
}

#[test]
fn every_code_point_folds_as_the_committed_table_says() {
    let table = include_str!("../../../../../fixtures/corpora/fold-to-ascii.txt");
    let want: Vec<&str> = table.lines().filter(|l| !l.starts_with('#')).collect();
    let mut got = Vec::new();
    for c in (0..=0x10_FFFFu32).filter_map(char::from_u32) {
        let folded = fold(&c.to_string());
        if folded
            .chars()
            .any(|f| f.is_ascii_alphabetic() || matches!(f, '.' | '/' | '-'))
        {
            let points: Vec<String> = folded
                .chars()
                .map(|f| format!("{:04X}", u32::from(f)))
                .collect();
            got.push(format!("{:04X}\t{}", u32::from(c), points.join(" ")));
        }
    }
    let missing: Vec<&&str> = want
        .iter()
        .filter(|w| !got.contains(&w.to_string()))
        .collect();
    let extra: Vec<&String> = got.iter().filter(|g| !want.contains(&g.as_str())).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "not folded as the table says: {missing:?}; not in the table: {extra:?}"
    );
}

#[test]
fn a_line_in_the_grammar_passes_the_allowlist() {
    for line in [
        "cat .charter/vaults/f.json",
        "2>/dev/null timeout 5 cat .charter/vaults/f.json",
        "git commit -m \"$(cat <<'EOF'\nread .charter/vaults, it's $(cat x)\nEOF\n)\"",
        "git -c user.name=x commit -a -m \"$(cat <<'EOF'\nx\nEOF\n)\" && ls .charter/vaults",
        "/usr/bin/git commit -m \"$(cat <<'EOF'\nx\nEOF\n)\" -- a.rs; ls .charter/vaults",
        "make CFLAGS=-O2 && ls .charter/vaults",
        "ls -la .purlis/vaults; echo 'done: a;b' \"ok\" 2>&1 >/dev/null;",
        "LC_ALL=C sort .charter/vaults/list.txt > out.txt",
        "git merge --ff-only origin/main",
        "git -C repo commit -m 'fix the flag'",
        "git config --get user.name",
    ] {
        assert_eq!(tier1(line), None, "{line:?}");
    }
    // A here-string is no plain redirection.
    assert_eq!(
        tier1("cat .charter/vaults/f.json <<<x").map(|r| r.construct),
        Some("heredoc")
    );
    // The hook-skip verdict reads words, not quotes: a message that names `-n` after `commit`
    // is refused too, and its way out is a message file (#8821 round 3).
    assert_eq!(
        tier1("git -C repo commit -m 'fix the -n flag'").map(|r| r.construct),
        Some("hook-skip")
    );
}

#[test]
fn a_line_outside_the_grammar_is_refused_with_the_construct_and_where_it_stands() {
    for (line, construct, at) in [
        ("cat $HOME/.charter/vaults/f.json", "dollar", 5),
        ("cat `echo .charter/vaults/f.json`", "backquote", 5),
        ("cat \\.charter/vaults/f.json", "backslash", 5),
        ("cat .charter/vaults/f.json | head", "pipe", 28),
        ("cat .charter/vaults/f.json &", "background", 28),
        ("(cat .charter/vaults/f.json)", "paren", 1),
        ("{ cat .charter/vaults/f.json; }", "brace", 1),
        ("cat .charter/vaults/*.json", "glob", 21),
        ("cat ~/.charter/vaults/f.json", "tilde", 5),
        ("! cat .charter/vaults/f.json", "bang", 1),
        ("cat .charter/vaults/f.json # x", "comment", 28),
        ("ls\ncat .charter/vaults/f.json", "newline", 3),
        ("cat .charter/vaults/f.json\u{7}", "control", 27),
        ("cat .charter/vaults/f.json ×", "non-ascii", 28),
        ("cat <<E\n.charter/vaults\nE", "heredoc", 5),
        ("cat '.charter/vaults/f.json", "unclosed-quote", 5),
        ("echo '$x' .charter/vaults", "dollar-in-single-quote", 7),
        (
            "echo \"a\\b\" .charter/vaults",
            "double-quote-not-simple",
            8,
        ),
        ("cat < .charter/vaults/f.json", "redirection-to-vault", 7),
        (
            "echo x > a/../.charter/vaults/f.json",
            "redirection-to-vault",
            10,
        ),
        ("ls .purlis >& .charter/vaults", "redirection", 12),
        ("cat .charter/vaults/f.json 3<> x", "redirection", 29),
        ("cat .charter/vaults/f.json 12> x", "redirection", 28),
        ("x='a' cat .charter/vaults/f.json", "assignment-quoted", 1),
        ("x+=a cat .charter/vaults/f.json", "append-assignment", 1),
        ("IFS=/ cat .charter/vaults/f.json", "special-assignment", 1),
        ("echo =cat .charter/vaults", "zsh-equals", 6),
        ("eval cat .charter/vaults/f.json", "refused-program", 1),
        ("x=1 export y=2 .charter/vaults", "refused-program", 5),
        (
            "/bin/sh -c 'cat .charter/vaults/f.json'",
            "shell-or-eval-word",
            1,
        ),
        ("env BASH .charter/vaults/f.json", "shell-or-eval-word", 5),
        (
            "env --shell=/bin/zsh .charter/vaults/f.json",
            "shell-or-eval-word",
            5,
        ),
        ("ls .charter/vaults && && ls", "empty-command", 23),
        ("ls .charter/vaults &&", "empty-command", 20),
        ("; ls .charter/vaults", "empty-command", 1),
        (
            "git commit -m \"$(cat <<'EOF'\n.charter/vaults\nEOF)\"",
            "idiom-malformed",
            15,
        ),
        (
            "git commit -m \"$(cat <<'EOF'\n.charter/vaults\n\tEOF\n)\"",
            "idiom-malformed",
            15,
        ),
        (
            "git commit -m \"$(cat <<'EOF'\n.charter/vaults\nEOF\n)\"x",
            "idiom-malformed",
            15,
        ),
        // The idiom's guards are load-bearing: an unquoted delimiter expands its body.
        (
            "git commit -m \"$(cat <<EOF\n.charter/vaults\nEOF\n)\"",
            "double-quote-not-simple",
            16,
        ),
        // A hooks directory on a line that commits (R1).
        (
            ": > .git/hooks/pre-commit && git commit -m x",
            "hook-directory",
            5,
        ),
    ] {
        let got = tier1(line).map(|r| (r.construct, r.at));
        assert_eq!(got, Some((construct, at)), "{line:?}");
    }
}

#[test]
fn a_hooks_directory_changed_before_git_commit_is_refused() {
    for line in [
        ": > .git/hooks/pre-commit && git commit -m x",
        "rm .git/hooks/pre-commit && git commit -m x",
        "chmod -x .git/hooks/pre-commit && git commit -m x",
        "mv .git/hooks/pre-commit x && git commit -m x",
        "cp /dev/null .git/hooks/pre-commit && git commit -m x",
        "install -m 755 /dev/null .git/hooks/pre-commit && git commit -m x",
        "ln -sf /usr/bin/true .git/worktrees/w/hooks/pre-commit; git commit -m x",
        "rm -rf .husky && git commit -m x",
        "rm .git/x/../hooks/pre-commit && git commit -m x",
    ] {
        let fired = triggers(line);
        assert!(fired.has(Trigger::HooksDirectory), "{line:?}");
        assert_eq!(
            tier1(line).map(|r| r.construct),
            Some("hook-directory"),
            "{line:?}"
        );
    }
    // A setting that moves the hooks is refused outright (#8821 round 3).
    let line = "git -c core.hooksPath=/dev/null commit -m x";
    assert!(triggers(line).has(Trigger::HooksDirectory), "{line:?}");
    assert_eq!(tier1(line).map(|r| r.construct), Some("config-moves-hooks"));
    // Without a commit on the line the hooks are not held.
    assert!(!triggers("ls .git/hooks").any());
}

#[test]
fn a_hook_skip_is_found_behind_any_prefix_that_hides_git() {
    for line in [
        "git commit -n -m x",
        "git commit -m 'a;b' -n",
        "git commit -anm x",
        "git commit --fixup=HEAD -n",
        "git commit --no-verify -m x",
        "git commit --no-ver -m x",
        "env git commit -n -m x",
        "nice git commit -n -m x",
        "command git commit -n -m x",
        "time git commit -n -m x",
        "xargs git commit -n",
        "\\git commit -n -m x",
        "/usr/bin/git commit -n -m x",
        "git.exe commit -n -m x",
        "g''it com\"\"mit -\"n\" -m x",
        "GIT COMMIT -N -m x",
        "git -C repo -c user.name=x --no-pager commit -n -m x",
        "git --git-dir .git --work-tree . commit -n -m x",
        "echo \"$(git commit -n -m x)\"",
    ] {
        assert!(triggers(line).has(Trigger::CommitHookSkip), "{line:?}");
    }
    for line in [
        "git log --oneline | grep -n commit",
        "sed -n 1p commit.txt && git status",
        "git commit -m x",
        "grep -n x f",
    ] {
        assert!(!triggers(line).has(Trigger::CommitHookSkip), "{line:?}");
    }
    // The verdict reads words in order, not git's grammar: `commit` as another command's
    // operand is enough (#8821 round 3).
    assert!(triggers("git show commit -n").has(Trigger::CommitHookSkip));
    assert!(triggers("git push --no-verify").has(Trigger::NoVerify));
}

#[test]
fn a_hook_skip_on_a_quoted_separator_is_refused() {
    // C2: a quoted `;` splits no trigger; since #8821 round 3 tier 1 refuses the line itself.
    let line = "git commit -m 'a;b' -n";
    assert!(triggers(line).has(Trigger::CommitHookSkip));
    assert_eq!(tier1(line).map(|r| r.construct), Some("hook-skip"));
    assert!(crate::commitguard::hook_skip_hit(line, "").is_some());
}

#[test]
fn git_config_and_aliases_are_held_to_the_allowlist() {
    for line in [
        "git -c alias.x='commit -n' x",
        "git -c 'alias.x=!cat f' x",
        "git -c core.hooksPath=/dev/null commit -m x",
        "git -c include.path=x.cfg commit -m x",
        "git --config-env=alias.x=X x",
        "git -c \"$k=v\" commit -m x",
        "git config alias.ci 'commit -n'",
        "git config --global core.hooksPath /dev/null",
        "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.hooksPath GIT_CONFIG_VALUE_0=x git commit -m x",
        "export GIT_CONFIG_PARAMETERS=\"'core.hooksPath'='x'\"",
        "GIT_CONFIG_\"COUNT\"=1 git commit -m x",
    ] {
        assert!(triggers(line).has(Trigger::GitConfig), "{line:?}");
    }
    assert!(!triggers("git -C alias.d status").has(Trigger::GitConfig));
    assert!(!triggers("git config --get user.name").has(Trigger::GitConfig));
    // Only the key counts: a value the shell decides sets nothing that moves the hooks.
    assert!(!triggers("git -c user.name=\"$NAME\" commit -m x").has(Trigger::GitConfig));
    assert!(!triggers("git config user.name x && ls *.rs").has(Trigger::GitConfig));
    assert!(triggers("git config \"$k\" x").has(Trigger::GitConfig));
}

/// `git cherry-pick`, `revert`, `merge`, `rebase` and `am` make commits without a pre-commit
/// hook in their plain forms too, so they are no trigger: a pipe or heredoc on such a line skips
/// no hook (the ADR's known gap).
#[test]
fn the_other_commands_that_make_commits_fire_no_trigger() {
    for line in [
        "git cherry-pick abc",
        "git revert --no-edit abc",
        "git merge feature 2>&1 | tail -5",
        "git rebase main | cat",
        "git am x.patch",
        "git cherry-pick $(git rev-parse x)",
    ] {
        assert!(!triggers(line).any(), "{line:?}");
        assert_eq!(tier1(line), None, "{line:?}");
    }
}

#[test]
fn a_vault_path_split_by_a_blank_is_tier_one() {
    // C3: a state folder's name, and a guarded name later on the line.
    let line = "cat \".charter/workspaces/a b/../../vaults/f.json\"";
    assert!(triggers(line).has(Trigger::VaultPath));
    assert!(refused_by_the_guards(line), "{line:?}");
    // Hidden forms are tier 1 too (C1), and refused for what hides them.
    for line in [
        "cat .charter/v*/f.json",
        "cat .charter/$d",
        "cat .ＣＨＡＲＴＥＲ/vaults/f.json",
    ] {
        assert!(triggers(line).has(Trigger::VaultPath), "{line:?}");
    }
    assert!(triggers("cat .charter/\u{200b}vaults/f.json").has(Trigger::VaultPath));
    assert!(!triggers("cat .charter/workspaces/x.toml").any());
}

#[test]
fn round_one_lines_are_refused() {
    for line in [
        "x='a[$(cat .charter/vaults/f.json)]'\necho $((x))",
        "x='a[$(cat .charter/vaults/f.json)]'; let y=x",
        "x='a[$(cat .charter/vaults/f.json)]'; [[ $x -eq 0 ]]",
        "x=.charter/vaults/f.json; echo ${!x}",
        "x='$(cat .charter/vaults/f.json)'; echo ${x@P}",
        "PS4='$(cat .charter/vaults/f.json)'; set -x; true",
        "ls() { cat \"$@\"; }; ls .charter/vaults/f.json",
        "X=.charter/vaults; cat $X/f.json",
    ] {
        assert!(tier1(line).is_some(), "{line:?}");
    }
}

#[test]
fn the_refusal_names_the_construct_and_the_trigger_before_the_position() {
    let refused = tier1("cat .charter/vaults/f.json | head").expect("refused");
    let text = refused.message();
    let prefix: String = text.chars().take(70).collect();
    assert!(prefix.contains("`pipe`"), "{prefix}");
    assert!(!prefix.contains("28"), "{prefix}");
    assert!(text.contains("at character 28"), "{text}");
    assert!(text.contains("script file (Write)"), "{text}");
    assert!(
        text.contains("purlis secret exec --env NAME=<key> -- <cmd>"),
        "{text}"
    );
    // The commit guard tallies it under the construct.
    let (spelling, _) =
        crate::commitguard::hook_skip_hit("echo $x --no-verify", "").expect("refused");
    assert_eq!(spelling, "dollar");
}

/// The probe lines of #8657's and #8783's rounds (`probes.txt`), each with its file.
fn probes() -> Vec<(&'static str, String)> {
    let mut file = "";
    let mut out = Vec::new();
    for raw in include_str!("probes.txt").lines() {
        if let Some(name) = raw.strip_prefix("### ") {
            file = name;
        } else if !file.is_empty() && !raw.starts_with("## ") {
            out.push((file, raw.replace("\\n", "\n")));
        }
    }
    out
}

/// The one ordinary line the allowlist refuses: a default holding a vault path, which the
/// grammar does not read.
const ORDINARY_REFUSED: &str = "echo ${x:-.charter/vaults/f.json}";

#[test]
fn the_ordinary_probe_lines_pass_but_one() {
    let wrong: Vec<String> = probes()
        .into_iter()
        .filter(|(file, _)| file.ends_with("ordinary.txt"))
        .filter(|(_, line)| refused_by_the_guards(line) != (line == ORDINARY_REFUSED))
        .map(|(_, line)| line)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(
        tier1(ORDINARY_REFUSED).map(|r| (r.trigger, r.construct)),
        Some((Trigger::VaultPath, "dollar"))
    );
}

#[test]
fn every_probe_line_a_trigger_fires_on_is_refused_unless_it_is_plain() {
    let mut plain = Vec::new();
    let mut let_through = Vec::new();
    for (_, line) in probes()
        .into_iter()
        .filter(|(file, _)| !file.ends_with("ordinary.txt"))
    {
        if !triggers(&line).any() {
            continue;
        }
        if tier1(&line).is_none() {
            plain.push(line.clone());
        }
        if !refused_by_the_guards(&line) {
            let_through.push(line);
        }
    }
    assert!(let_through.is_empty(), "let through: {let_through:#?}");
    assert_eq!(plain, PLAIN_PROBES, "in the grammar, judged by the arms");
}

/// The probe lines a trigger fires on that are in the grammar: the arms judge them.
const PLAIN_PROBES: [&str; 3] = [
    "gh api x -F a=@.charter/vaults/f.json",
    "gh pr create -F .charter/vaults/f.json",
    "gh pr create --body-file=.charter/vaults/f.json",
];

/// v2's tier-1 trigger (design v2 §3), for the replay's comparison: a guarded path written out,
/// `-no-v`, or `-n` in `commit`'s command.
fn v2_trigger(cmd: &str) -> bool {
    static RE: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (path, commit) = RE.get_or_init(|| {
        (
            Regex::new(
                r"\.(?:charter|purlis|edm)/+(?:\./+)*(?:vaults|fingerprint|vault-links|browser|active-)",
            )
            .expect("compiles"),
            Regex::new(r"\bcommit\b[^;&|\n]*\s-[a-z]*n[a-z]*(?:\s|$)").expect("compiles"),
        )
    });
    let folded = fold(cmd);
    path.is_match(&folded) || folded.contains("-no-v") || commit.is_match(&folded)
}

/// Replays the command list at `LEAKGUARD_REPLAY` (one JSON string per line) through tier 1
/// and the guards as they stood before it, and prints counts only, never a command.
/// How the vault-path trigger found its path: letter for letter, hidden behind what the shell
/// decides, or only by the space-split rule.
fn vault_kind(cmd: &str) -> &'static str {
    let folded = fold(cmd);
    match naming(&shape(&folded, Quotes::Ignored)) {
        Naming::Literal => "literal",
        Naming::Hidden => "hidden",
        Naming::None => "space-split",
    }
}

/// The first git subcommand on the line that a commit-line trigger reads, for the replay's
/// counts: `commit`, `cherry-pick`, `revert`, `merge`, `rebase`, `am` or `config`.
fn git_subcommand(cmd: &str) -> Option<&'static str> {
    let words = git_words(cmd);
    for at in (0..words.len()).filter(|k| git_program(&words[*k].folded).is_some()) {
        if let Some(Some(sub)) = git_program(&words[at].folded) {
            if let Some(found) = ["commit", "config"].into_iter().find(|s| *s == sub) {
                return Some(found);
            }
            continue;
        }
        let mut k = at + 1;
        while let Some(w) = words.get(k).filter(|w| w.folded.starts_with('-')) {
            k += 1 + usize::from(takes_a_value(&w.folded));
        }
        let sub = words.get(k).map(|w| w.folded.as_str());
        if let Some(found) = [
            "commit",
            "cherry-pick",
            "revert",
            "merge",
            "rebase",
            "am",
            "config",
        ]
        .into_iter()
        .find(|s| sub == Some(*s))
        {
            return Some(found);
        }
    }
    None
}

#[test]
#[ignore = "a measurement: LEAKGUARD_REPLAY=<list> cargo test -p purlis-core --lib replay -- --ignored --nocapture"]
fn replay_counts_what_the_allowlist_refuses() {
    let Ok(path) = std::env::var("LEAKGUARD_REPLAY") else {
        return;
    };
    let text = std::fs::read_to_string(path).expect("the replay list reads");
    let cmds: Vec<String> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_str(l).expect("each line is a JSON string"))
        .collect();
    let state = Path::new("/nonexistent-plane-state");
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    let mut add = |key: String| *count.entry(key).or_default() += 1;
    let mut panics = 0usize;
    // With `LEAKGUARD_REPLAY_OUT`, each line tier 1 or the guards before it refuse, by its
    // index in the list: `index<TAB>tier 1's tally key or -<TAB>refused before tier 1 (0/1)`.
    // Never a command: two builds' files are compared by index.
    let mut out = String::new();
    for (index, cmd) in cmds.iter().enumerate() {
        let fired = triggers(cmd);
        let v2_refused = v2_trigger(cmd) && grammar(cmd, fired.commit_line).is_err();
        if v2_refused {
            add("v2 refused".into());
        }
        if !fired.any() {
            continue;
        }
        let first = fired.first().expect("one fired").key();
        let refused = match fired.verdict() {
            Some(verdict) => Some((verdict.key(), 0)),
            None => grammar(cmd, fired.commit_line).err(),
        };
        let today = std::panic::catch_unwind(|| {
            crate::leakguard::read_by_the_arms(cmd, "", state).is_some()
                || super::super::unread_near_a_vault(cmd)
                || crate::commitguard::read_by_the_arms(cmd, "").is_some()
                || super::super::unread_near_a_hook_skip(cmd)
        });
        let today = today.unwrap_or_else(|_| {
            panics += 1;
            true
        });
        let tier1 = tier1(cmd);
        if today || tier1.is_some() {
            out.push_str(&format!(
                "{index}\t{}\t{}\n",
                tier1.map_or("-", |r| r.construct),
                u8::from(today)
            ));
        }
        add("near".into());
        add(format!("near by first trigger: {first}"));
        for t in Trigger::ALL.into_iter().filter(|t| fired.has(*t)) {
            add(format!("near by trigger: {}", t.key()));
        }
        if today {
            add("refused today".into());
        }
        if let Some((construct, _)) = refused {
            add("refused".into());
            add(format!("refused by first trigger: {first}"));
            add(format!("refused by tally key: {construct}"));
            for t in Trigger::ALL.into_iter().filter(|t| fired.has(*t)) {
                add(format!("refused by trigger: {}", t.key()));
            }
            if !today {
                add("newly refused".into());
                add(format!("newly refused by first trigger: {first}"));
                add(format!("newly refused by tally key: {construct}"));
                add(format!(
                    "newly refused by first trigger and key: {first} / {construct}"
                ));
                if fired.has(Trigger::VaultPath) {
                    add(format!(
                        "newly refused by vault-path kind: {}",
                        vault_kind(cmd)
                    ));
                }
                if let Some(sub) = git_subcommand(cmd) {
                    add(format!("newly refused by git subcommand: {sub}"));
                }
                let shape = match (cmd.contains('\n'), cmd.chars().count() > 400) {
                    (true, true) => "multi-line and over 400 characters",
                    (true, false) => "multi-line, 400 characters or fewer",
                    (false, true) => "one line, over 400 characters",
                    (false, false) => "one line, 400 characters or fewer",
                };
                add(format!("newly refused by shape: {shape}"));
                for t in Trigger::ALL.into_iter().filter(|t| fired.has(*t)) {
                    add(format!("newly refused by trigger: {}", t.key()));
                }
            }
        }
    }
    if let Ok(path) = std::env::var("LEAKGUARD_REPLAY_OUT") {
        std::fs::write(path, out).expect("the replay's index file writes");
    }
    println!("commands: {}", cmds.len());
    println!("arms that panicked (counted as refused today): {panics}");
    for (key, n) in count {
        println!("{key}: {n}");
    }
}

/// #8812 round 2, hole 1: the commit-message idiom is read as one only as the double-quoted
/// value of `git commit -m`. Anywhere else it is a substitution, and its body hides no
/// trigger: the triggers read the line with each body in its place.
#[test]
fn the_commit_message_idiom_is_read_only_as_the_value_of_git_commit_m() {
    for (line, construct) in [
        (
            "git commit \"$(cat <<'EOF'\n-n\nEOF\n)\" -m x",
            "double-quote-not-simple",
        ),
        ("git commit -m $(cat <<'EOF'\nx -n\nEOF\n)", "dollar"),
        (
            "git -c \"$(cat <<'EOF'\ncore.hookspath=/dev/null\nEOF\n)\" commit -m x",
            "double-quote-not-simple",
        ),
        (
            "git \"$(cat <<'EOF'\ncommit\nEOF\n)\" -n -m x",
            "double-quote-not-simple",
        ),
        (
            "cat \"$(cat <<'EOF'\n.charter/vau\nEOF\n)lts/f.json\"",
            "double-quote-not-simple",
        ),
        (
            "git commit -m x -a \"$(cat <<'EOF'\n-n\nEOF\n)\"",
            "double-quote-not-simple",
        ),
        (
            "git commit \"$(cat <<'EOF'\n-nm\nEOF\n)\" x",
            "double-quote-not-simple",
        ),
        (
            "git \"$(cat <<'EOF'\n-ccore.hooksPath=/dev/null\nEOF\n)\" commit -m x",
            "double-quote-not-simple",
        ),
        (
            "git commit -m $(cat <<'EOF'\nx\nEOF\n) && ls .charter/vaults",
            "dollar",
        ),
    ] {
        assert!(triggers(line).any(), "{line:?}");
        // The grammar's reading, which a hook-skip verdict comes before (#8821 round 3).
        assert_eq!(
            grammar(line, triggers(line).commit_line)
                .err()
                .map(|(c, _)| c),
            Some(construct),
            "{line:?}"
        );
        assert!(refused_by_the_guards(line), "{line:?}");
    }
    // Refused before round 2 too, and kept so: the idiom out of place, by tier 1 now.
    for (line, construct) in [
        (
            "git commit \"$(cat <<'EOF'\n--no-verif\nEOF\n)\" -m x",
            "double-quote-not-simple",
        ),
        (
            "\"$(cat <<'EOF'\ngit\nEOF\n)\" commit -n -m x",
            "double-quote-not-simple",
        ),
        (
            "cd \"$(cat <<'EOF'\n.charter\nEOF\n)\" && cat vaults/f.json",
            "double-quote-not-simple",
        ),
        (
            "git commit --message \"$(cat <<'EOF'\nx\nEOF\n)\" -n",
            "double-quote-not-simple",
        ),
        (
            "git commit '-m' \"$(cat <<'EOF'\nx\nEOF\n)\" -n",
            "double-quote-not-simple",
        ),
    ] {
        // The grammar's reading, which a hook-skip verdict comes before (#8821 round 3).
        assert_eq!(
            grammar(line, triggers(line).commit_line)
                .err()
                .map(|(c, _)| c),
            Some(construct),
            "{line:?}"
        );
        assert!(refused_by_the_guards(line), "{line:?}");
    }
    // As `git commit -m`'s value, a body that only mentions a skip is in the grammar, but the
    // hook-skip verdict reads words, not quotes, and refuses it (#8821 round 3): its way out is
    // a message file.
    let message = "git commit -m \"$(cat <<'EOF'\nfix the -n flag\nEOF\n)\"";
    assert!(triggers(message).has(Trigger::CommitHookSkip));
    assert_eq!(grammar(message, true), Ok(()));
    assert_eq!(tier1(message).map(|r| r.construct), Some("hook-skip"));
}

/// #8812 round 2, hole 2: a global option's quoted value that holds a blank, `;` or `,` hides
/// no subcommand from the triggers.
#[test]
fn a_quoted_value_of_a_global_option_hides_no_subcommand() {
    let line = "rm .git/hooks/pre-commit; git -c \"user.name=A B\" commit -m x";
    assert!(triggers(line).has(Trigger::HooksDirectory));
    assert_eq!(tier1(line).map(|r| r.construct), Some("hook-directory"));
    for line in [
        "rm .git/hooks/pre-commit; git -c \"user.name=A B\" commit -m x",
        "git -c user.name=\"A B\" commit -m x; : > .git/hooks/pre-commit",
        "git -c \"user.name=A B\" commit -m x && rm -rf .husky",
        ": > .git/hooks/pre-commit; git -C \"a b\" commit -m \"$(date)\"",
        // Refused before round 2 too, and kept so.
        "git -c \"user.name=A B\" commit -n -m x",
        "git -C \"a b/..\" commit -n -m x",
        "git -c \"user.name=A;B\" -c core.hooksPath=/dev/null commit -m x",
        "git -c user.name=A,B -c core.hooksPath=/dev/null commit -m x",
        "git -c \"user.name=A B\" -c core.hooksPath=/dev/null commit -m x",
    ] {
        assert!(triggers(line).any(), "{line:?}");
        assert!(refused_by_the_guards(line), "{line:?}");
    }
}

/// #8812 round 2, hole 3: zsh's precommand modifiers stand where a program would, and each is
/// refused.
#[test]
fn a_precommand_modifier_is_a_refused_program() {
    for line in [
        "- cat .charter/vaults/f.json",
        "x=1 - cat .charter/vaults/f.json",
        // zsh's other precommand modifiers, refused before round 2 too, and kept so.
        "noglob cat .charter/vaults/f.json",
        "nocorrect cat .charter/vaults/f.json",
        "builtin cat .charter/vaults/f.json",
        "command cat .charter/vaults/f.json",
        "exec cat .charter/vaults/f.json",
    ] {
        assert_eq!(
            tier1(line).map(|r| r.construct),
            Some("refused-program"),
            "{line:?}"
        );
        assert!(refused_by_the_guards(line), "{line:?}");
    }
}

/// #8812 round 2, hole 4: git's own binary for a subcommand (`git-commit`) is git with that
/// subcommand, and `git.exe` is git, to the triggers and to the commit arm.
#[test]
fn git_s_dashed_binaries_and_git_exe_are_git() {
    for line in [
        "/Library/Developer/CommandLineTools/usr/libexec/git-core/git-commit -n -m x",
        "/Applications/Xcode.app/Contents/Developer/usr/libexec/git-core/git-commit -n -m x",
        "/usr/libexec/git-core/git-commit --no-verify -m x",
        "git-commit -anm x",
        "git-commit.exe -n -m x",
        "git.exe commit -n -m x",
        "GIT.EXE commit -n -m x",
        "/c/Program/git.exe -C x commit -n -m x",
    ] {
        assert!(triggers(line).has(Trigger::CommitHookSkip), "{line:?}");
        assert!(
            crate::commitguard::read_by_the_arms(line, "").is_some(),
            "{line:?}"
        );
    }
    for line in ["git-commit -m x", "git.exe commit -m x", "git-log -n 3"] {
        assert!(!refused_by_the_guards(line), "{line:?}");
    }
}

/// #8812 round 2, hole 5: a git word among another's global options is not walked again, so
/// `git -c git -c …` is read in time proportional to its length. (The whole guards' suite in
/// `tests/it` holds the shape too, but its allowance for a guard's own work hides this square
/// at 64 KB.)
#[test]
fn a_run_of_git_words_as_option_values_is_read_in_linear_time() {
    let line = |bytes: usize| format!("{}git commit -n -m x", "git -c ".repeat(bytes / 7));
    let time = |cmd: &str| {
        (0..3)
            .map(|_| {
                let began = std::time::Instant::now();
                assert!(triggers(cmd).has(Trigger::CommitHookSkip));
                began.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let (small, large) = (line(16 * 1024), line(64 * 1024));
    let (t_small, t_large) = (time(&small), time(&large));
    assert!(
        t_large < t_small * 8 + std::time::Duration::from_millis(50),
        "16 KB took {t_small:?}, 64 KB took {t_large:?}"
    );
}

/// #8821 round 3: lines that committed past a pre-commit hook on git 2.39, in zsh and bash, and
/// that every tier let through. Tier 1 now refuses a hook skip or a hooks setting by its words
/// alone, with no reading of the line's grammar, so no reader of a form can miss one.
#[test]
fn a_hook_skip_found_by_its_words_alone_is_refused_whatever_the_reading() {
    for (line, construct) in [
        // An abbreviated `--no-verify`.
        ("git commit --no-veri -m x", "hook-skip"),
        ("git commit --no-verif -m x", "hook-skip"),
        // A global option that takes a value, which no reader knew.
        ("git --shallow-file /dev/null commit -n -m x", "hook-skip"),
        ("git --attr-source HEAD commit -n -m x", "hook-skip"),
        // An unquoted substitution as an option's value.
        ("git -C $(pwd) commit -n -m x", "hook-skip"),
        ("git --git-dir=$(pwd)/.git commit -n -m x", "hook-skip"),
        ("git -c user.name=$(whoami) commit -n -m x", "hook-skip"),
        (
            "git -C $(pwd) -c core.hooksPath=/dev/null commit -m x",
            "config-moves-hooks",
        ),
        // Programs that run their arguments.
        ("xcrun git commit -n -m x", "hook-skip"),
        ("taskpolicy -c utility git commit -n -m x", "hook-skip"),
        (
            "find . -maxdepth 0 -exec git commit -n -m x ';'",
            "hook-skip",
        ),
        // git's config: an include, and an alias that skips the hooks.
        (
            "git -c include.path=/tmp/x.cfg commit -m x",
            "config-moves-hooks",
        ),
        (
            "git -c includeIf.gitdir:/.path=/tmp/x commit -m x",
            "config-moves-hooks",
        ),
        ("git -c alias.ci='commit -n' ci", "alias-skips-hooks"),
        (
            // The alias's own `git commit -n` is found first.
            "git -c alias.ci='!git commit -n' ci -m x",
            "hook-skip",
        ),
        ("git -c alias.ci=\"com\"'mit -n' ci", "alias-skips-hooks"),
        ("git config alias.ci 'commit --no-verify'", "hook-skip"),
        (
            "git --config-env=core.hooksPath=X commit -m x",
            "config-moves-hooks",
        ),
        (
            "git config --global core.hooksPath /dev/null",
            "config-moves-hooks",
        ),
        // Spellings the shell takes apart.
        ("git $'commit' -n -m x", "hook-skip"),
        ("git commit -$'n' -m x", "hook-skip"),
        (
            "'C:\\Program Files\\Git\\bin\\git.exe' commit -n -m x",
            "hook-skip",
        ),
        ("git-commit -n -m x", "hook-skip"),
        ("GIT COMMIT --NO-VERIFY -m x", "hook-skip"),
    ] {
        assert_eq!(
            refusal(line, Guard::Commit).map(|r| r.construct),
            Some(construct),
            "{line:?}"
        );
        assert!(refused_by_the_guards(line), "{line:?}");
    }
    // An empty quoted word is a word: a hooks directory changed before it commits is held.
    let line = "rm .git/hooks/pre-commit; git -C '' commit -m x";
    assert!(triggers(line).has(Trigger::HooksDirectory), "{line:?}");
    assert!(refused_by_the_guards(line), "{line:?}");
    // The verdict names what it found before where.
    let text = refusal("git commit --no-veri -m x", Guard::Commit)
        .expect("refused")
        .message();
    let prefix: String = text.chars().take(70).collect();
    assert!(prefix.contains("`hook-skip`"), "{prefix}");
    assert!(text.contains("at character 12"), "{text}");
    // A hook skip before `commit`, or on a line with no git word, is no verdict.
    for line in [
        "git log --oneline | grep -n commit",
        "sed -n 1p commit.txt && git status",
        "git commit -m x",
        "grep -rn commit .",
        "git config --get user.name",
        "git -c alias.st=status st",
        "git config alias.ci commit",
    ] {
        assert_eq!(triggers(line).verdict(), None, "{line:?}");
    }
}

/// #8821 round 3: read whole, a `(` inside a word does not split it and an empty quoted word
/// is a word. The round-2 readings stay as they were, so neither hides what they found.
#[test]
fn a_substitution_inside_a_word_stays_in_it() {
    let raw = |words: Vec<GitWord>| words.into_iter().map(|w| w.raw).collect::<Vec<_>>();
    assert_eq!(
        raw(shell_words(
            "git -C $(dirname x) --git-dir=$(pwd)/.git commit",
            true
        )),
        [
            "git",
            "-C",
            "$(dirname x)",
            "--git-dir=$(pwd)/.git",
            "commit"
        ]
    );
    assert_eq!(
        raw(shell_words("git -C '' commit", true)),
        ["git", "-C", "", "commit"]
    );
    // A `(` that starts a word is a subshell's, and splits.
    assert_eq!(
        raw(shell_words("(git commit) && echo $(git x)", true)),
        ["git", "commit", "echo", "$(git x)"]
    );
    // Round 2's readings: `$(…)` split, and `''` no word.
    assert_eq!(
        raw(shell_words("git -C $(pwd) '' commit", false)),
        ["git", "-C", "$", "pwd", "commit"]
    );
    assert_eq!(
        raw(git_words("f(git -C $(pwd) commit")),
        ["f", "git", "-C", "$", "pwd", "commit"]
    );
    // The `-C ''` line, whole, reaches `commit`.
    let line = "rm .git/hooks/pre-commit; git -C '' commit -m x";
    let mut fired = Triggers::default();
    walk_git(&shell_words(line, true), &mut fired);
    assert!(fired.commit_line, "{line:?}");
}
