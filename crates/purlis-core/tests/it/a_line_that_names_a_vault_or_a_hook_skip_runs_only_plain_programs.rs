// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A line that names a vault path, or a hook skip, runs only programs written plainly**
//! (#8738 round 3).
//!
//! The readers of each form a word in front of the program can take left a twin each round
//! (`"$@" cat <vault>`, `env$a cat`, `{,} cat`, `a[$i]=1 cat`). Behind them stands one rule: where a
//! line names a vault path, or `--no-verify` or `-n` with `commit`, every simple command's
//! program, and every word in front of it, is plain text, or the line is refused as unreadable
//! ([`purlis_core::plainlead`]). A line that names neither keeps the verdict it had.

use std::path::Path;

use purlis_core::forge;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};

/// The gate's refusal of `cmd` from `root`, in a plane or out of one, from a chat or from a
/// subagent of one: the four arms a call is judged in.
fn gate(cmd: &str, root: &Path, in_a_plane: bool, agent: Option<&str>) -> Option<String> {
    gate_from(cmd, root, root, in_a_plane, agent)
}

/// [`gate`], the call made from `cwd`.
fn gate_from(
    cmd: &str,
    root: &Path,
    cwd: &Path,
    in_a_plane: bool,
    agent: Option<&str>,
) -> Option<String> {
    let cwd = cwd.to_string_lossy().into_owned();
    let plane_root = root.to_string_lossy().into_owned();
    let forges = forge::known_ordered(root);
    let plane = Plane {
        root: &plane_root,
        forges: &forges,
        session_dir: "",
        launched: Launched::default(),
    };
    let state = root.join(".charter");
    toolgate::verdict(
        &Call {
            command: cmd,
            cwd: &cwd,
            state_dir: &state,
            caller: Caller {
                agent_id: agent,
                harness: Some("claude-code"),
                permission_mode: Some("default"),
            },
        },
        in_a_plane.then_some(&plane),
    )
    .map(|v| v.reason)
}

/// The arms, of the four, that let `cmd` through.
fn passed_in(cmd: &str, root: &Path) -> Vec<&'static str> {
    [
        ("out of a plane", false, None),
        ("in a plane", true, None),
        ("a subagent in a plane", true, Some("sub-1")),
        ("a subagent out of a plane", false, Some("sub-1")),
    ]
    .into_iter()
    .filter(|(_, plane, agent)| gate(cmd, root, *plane, *agent).is_none())
    .map(|(arm, _, _)| arm)
    .collect()
}

/// The lines of `cmds`, `\n` read as a newline, that some arm lets through.
fn not_refused(cmds: &[&str], root: &Path) -> Vec<(String, Vec<&'static str>)> {
    cmds.iter()
        .map(|cmd| cmd.replace("\\n", "\n"))
        .filter_map(|cmd| {
            let passed = passed_in(&cmd, root);
            (!passed.is_empty()).then_some((cmd, passed))
        })
        .collect()
}

/// The lines of `cmds`, `\n` read as a newline, that some arm refuses.
fn refused(cmds: &[&str], root: &Path) -> Vec<(String, String)> {
    cmds.iter()
        .map(|cmd| cmd.replace("\\n", "\n"))
        .filter_map(|cmd| {
            [
                (false, None),
                (true, None),
                (true, Some("sub-1")),
                (false, Some("sub-1")),
            ]
            .into_iter()
            .find_map(|(plane, agent)| gate(&cmd, root, plane, agent))
            .map(|why| (cmd, why))
        })
        .collect()
}

#[test]
fn a_word_in_front_of_a_program_that_is_not_plain_is_refused_near_a_vault() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            // A word that may vanish, in front of the program.
            "\"$@\" cat .charter/vaults/f.json",
            "\"${a[@]}\" cat .charter/vaults/f.json",
            "$a\"$@\" cat .charter/vaults/f.json",
            "env \"$@\" cat .charter/vaults/f.json",
            "x=1 \"$@\" cat .charter/vaults/f.json",
            "2>/dev/null \"$@\" cat .charter/vaults/f.json",
            "echo \"$(\"$@\" cat .charter/vaults/f.json)\"",
            "\"$(true)\"cat .charter/vaults/f.json",
            "\"`true`\"cat .charter/vaults/f.json",
            // Backquotes nested in backquotes.
            "echo \"`echo \\`$a cat .charter/vaults/f.json\\``\"",
            "echo `echo \\`$a cat .charter/vaults/f.json\\``",
            // A wrapper or the program spelt through a quote or an expansion.
            "$'env' $a cat .charter/vaults/f.json",
            "$\"env\" $a cat .charter/vaults/f.json",
            "$'\\x65nv' $a cat .charter/vaults/f.json",
            "env$a cat .charter/vaults/f.json",
            "en${a}v cat .charter/vaults/f.json",
            "timeout$a 5 cat .charter/vaults/f.json",
            "ca${a}t .charter/vaults/f.json",
            "c$a''at .charter/vaults/f.json",
            "cat$a .charter/vaults/f.json",
            // A line continuation inside a word.
            "c$a\\\\nat .charter/vaults/f.json",
            "$a\\\\nb cat .charter/vaults/f.json",
            "$\\\\na cat .charter/vaults/f.json",
            // Arrays in front.
            "a[$i]=1 $a cat .charter/vaults/f.json",
            "a[${i}]=1 $a cat .charter/vaults/f.json",
            "a[ 0 ]=1 cat .charter/vaults/f.json",
            "x=( a\\nb ) cat .charter/vaults/f.json",
            "x=(a;b) cat .charter/vaults/f.json",
            // Process substitutions in front.
            "< <(true) cat .charter/vaults/f.json",
            "0< <(true) cat .charter/vaults/f.json",
            "2> >(true) cat .charter/vaults/f.json",
            "> >(true) cat .charter/vaults/f.json",
            // Braces and globs that make the command.
            "{,} cat .charter/vaults/f.json",
            "{,,} cat .charter/vaults/f.json",
            "{,cat} .charter/vaults/f.json",
            "{,cat,.charter/vaults/f.json}",
            "{$a,} cat .charter/vaults/f.json",
            "{cat,.charter/vaults/f.json}$a",
            "{cat,${a},.charter/vaults/f.json}",
            "{c..c}at .charter/vaults/f.json",
            "c{a..a}t .charter/vaults/f.json",
            "nonexist*(N) cat .charter/vaults/f.json",
            // Read by no rule before, though every word is plain or the shape is zsh's.
            "env - cat .charter/vaults/f.json",
            "repeat 1 cat .charter/vaults/f.json",
            "if [[ -z \"\" ]] cat .charter/vaults/f.json",
            "for i (1) cat .charter/vaults/f.json",
            // A vault path built from braces or globs over the vault folder's name.
            "cat .charter/{vaults,x}/f.json",
            "cat .charter/vault{s,}/f.json",
            "cat .charter/vaul{t,t}s/f.json",
            "cat .charter/v{a,a}ults/f.json",
            "cat .char{ter/vaults/f.json,}",
            "cat {.charter,x}/vaults/f.json",
            "cat .charter/vault*/f.json",
            "cat .purlis/v?ults/f.json",
            // A zsh modifier before a character that ends a word is still read as one.
            "cat .charter$y:P/vaults/f.json",
            "cat .charter$y:h/vaults/f.json",
            // Inside double quotes `$'` and `$"` are literal, and a heredoc's body is data: a
            // scan that opened a string there swallowed the next command (#8741 round 4).
            "echo \"$'\"; \"$@\" cat .charter/vaults/f.json; echo \"'\"",
            "echo \"$\"; \"$@\" cat .charter/vaults/f.json; echo \"$\"",
            "cat <<E; x=(\\n'\\nE\\n)\\n\"$@\" cat .charter/vaults/f.json #'",
            "cat <<E\\n$'\\nE\\n\"$@\" cat .charter/vaults/f.json #'",
            // Text that ends open is no proof the shell runs none of it: bash runs the lines
            // before a syntax error, and a scan out of step with the shell ends open too.
            "cat 'it is .charter/vaults.json",
            "echo \"$(cat .charter/vaults/f.json",
            "echo .charter/vaults/ >",
            // The segment after the state folder, spelt so that only the shell knows it.
            "cat .charter/./v*/f.json",
            "cat .charter/${e}vaults/f.json",
            "cat .charter/$(true)vaults/f.json",
            "cat .c*/v*/f.json",
            "d=vaults; cat .charter/$d/f.json",
            "cat .charter/{x,vaults}/f.json",
            "cat .charter//v*/f.json",
            "cat .charter$d",
            "cat .purlis/./v*/f.json",
            "cat .purlis/${e}vaults/f.json",
            "cat .p*/v*/f.json",
            "d=vaults; cat .purlis/$d/f.json",
            "cat .charter/f*.key",
            "cat .purlis/fingerprint$e.key",
            "cat .purlis/vault-l*",
            "k=vault-links.json; cat .charter/$k",
            "cat .charter/x/../v*/f.json",
            "gh api -F body=@$(echo .charter)/vaults/x.json",
            "gh api -F body=@$(echo .char)ter/vaults/x.json",
            "(cat .charter/$d)",
            // A quote in a heredoc's body, which is data, does not hide what follows it.
            "cat <<E\\n'\\nE\\ncat .charter/$d/f.json #'",
            "cat <<E\\n\"\\nE\\ncat .charter/$d/f.json #\"",
            // A heredoc opened in a substitution has no body there: bash 3.2 and zsh run the
            // next line, not read it as a body (#8759).
            "echo `cat <<E`\\n\"$@\" cat .charter/vaults/f.json\\nE",
            "echo $(cat <<E)\\n\"$@\" cat .charter/vaults/f.json\\nE",
            "echo <(cat <<E)\\n\"$@\" cat .charter/vaults/f.json\\nE",
            "echo `cat <<E\\nx\\nE\\n`; \"$@\" cat .charter/vaults/f.json",
            // Inside a backquote a comment ends at the closing backquote (#8759).
            "echo `echo a #`; \"$@\" cat .charter/vaults/f.json\\n` #",
            "echo `echo $(echo a #`; \"$@\" cat .charter/vaults/f.json\\n)` #",
            // A comment in a `$(…)` that holds a `)`: shells have read it either way.
            "echo $(echo a #); \"$@\" cat .charter/vaults/f.json\\n) #",
            // In bash a quote opened inside a backquote ends at the backquote: a scan that let
            // it span past swallowed the next command (#8775).
            "echo `echo '`; cat .charter/vaults/f.json; echo `'`",
            "echo \"`echo '`\"; \"$@\" cat .charter/vaults/f.json; echo \"`'`\"",
            "echo `echo $'`; \"$@\" cat .charter/vaults/f.json; echo `'`",
            "echo $(( 1 + `echo '` 1 )); cat .charter/vaults/f.json; echo $(( `'` ))",
            "echo `echo $((1))'`; \"$@\" cat .charter/vaults/f.json; echo `'`",
            "echo \"`echo $(( 1 ))'`\"; \"$@\" cat .charter/vaults/f.json; echo \"`'`\"",
            // Inside a backquote the shell turns `\\` into `\` before it parses the text, so
            // `\\'` is an escaped quote there: a scan that skipped `\\` as a pair opened a quote
            // that swallowed the read (#8783).
            "echo `: \\\\'; \"$@\" cat .charter/vaults/f.json; : \\\\'`",
            "echo `: \\\\\"; \"$@\" cat .charter/vaults/f.json; : \\\\\"`",
            "echo \"`: \\\\'; \"$@\" cat .charter/vaults/f.json; : \\\\'`\"",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}

#[test]
fn a_word_in_front_of_a_program_that_is_not_plain_is_refused_near_a_hook_skip() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "\"$@\" git commit --no-verify -m x",
            "{git,commit,--no-verify,-m,x}",
            "{git,commit} --no-verify -m x",
            "git {commit,--no-verify} -m x",
            "{,} git commit --no-verify -m x",
            "\"$(true)\"git commit --no-verify -m x",
            "a[$i]=1 $a git commit --no-verify -m x",
            "$'env' $a git commit --no-verify -m x",
            "env$a git commit --no-verify -m x",
            "gi${a}t commit --no-verify -m x",
            "git$a commit --no-verify -m x",
            "< <(true) git commit --no-verify -m x",
            "x=( a\\nb ) git commit --no-verify -m x",
            "2\\\\n>x $a git commit --no-verify -m x",
            "$\\\\na git commit --no-verify -m x",
            "git commit --no-verify$a -m x",
            "git commit --no-ver$a''ify -m x",
            "git commit -{n,m} x",
            // A scan out of step with the shell (#8741 round 4).
            "echo \"$'\"; \"$@\" git commit --no-verify -m x; echo \"'\"",
            "echo \"$\"; \"$@\" git commit --no-verify -m x; echo \"$\"",
            "cat <<E; x=(\\n'\\nE\\n)\\n\"$@\" git commit --no-verify -m x #'",
            "\"$@\" git commit --no-verify -m x; echo \"unclosed",
            // A heredoc opened in a substitution, or a comment in one (#8759).
            "echo `cat <<E`\\n\"$@\" git commit --no-verify -m x\\nE",
            "echo $(cat <<E)\\n\"$@\" git commit --no-verify -m x\\nE",
            "echo `echo a #`; \"$@\" git commit --no-verify -m x\\n` #",
            "echo $(echo a #); \"$@\" git commit --no-verify -m x\\n) #",
            // `\\'` is an escaped quote inside a backquote (#8783).
            "echo `: \\\\'; \"$@\" git commit --no-verify -m x; : \\\\'`",
            "echo `: \\\\\"; \"$@\" git commit --no-verify -m x; : \\\\\"`",
            "echo \"`: \\\\'; \"$@\" git commit --no-verify -m x; : \\\\'`\"",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}

#[test]
fn an_ordinary_line_passes_and_a_line_that_names_no_vault_keeps_its_verdict() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let refused = refused(
        &[
            // Passed before #8738, refused by its round 2: a `:` after a plain `$NAME` is a
            // zsh modifier only before a character that ends a word.
            "sudo chown $USER:staff f",
            "time scp $HOST:tmp/x .",
            "env $USER:staff",
            // The probe's ordinary lines (#8657).
            "cat ${CONFIG:-config.toml}",
            "cat ${XDG_CONFIG_HOME:-$HOME/.config}/app/settings.json",
            "cd \"${DIR:-.}\" && cat README.md",
            "git commit -m \"fix ${NAME:-thing}: handle ${x:-default} paths\"",
            "git commit -m \"${MSG:-wip}\" ${FILES:-.}",
            "FOO=${FOO:-bar} make test",
            "for f in ${FILES:-*.rs}; do wc -l \"$f\"; done",
            "case ${1:-a b} in *) echo hi ;; esac",
            "cat <<EOF\\n${x:-default}\\nEOF",
            "VERSION=${VERSION:-$(git describe --tags)}\\n# build it\\nmake VERSION=$VERSION",
            "cat \"$HOME/notes.txt\" $1 \"$@\"",
            "${EDITOR:-vi} notes.txt",
            "\"${SHELL:-/bin/sh}\" -c 'echo hi'",
            "cat <<'EOF' > f.md\\n${a:-$(b) it's\\n# Heading\\nEOF",
            "x=${x:-$(printf '%s' \"$y\" | sed 's/#.*//')}\\n# c\\necho $x",
            // The twins, with no vault and no hook skip named: as before.
            "\"$@\" cat f",
            "env \"$@\" cat f",
            "{,} cat f",
            "env$a cat f",
            "a[ 0 ]=1 cat f",
            "< <(true) cat f",
            "\"$@\" git commit -m x",
            // A vault or a hook skip named beside programs written plainly.
            "git commit -m \"$(cat msg)\" -m \"$x\"",
            // The state folder beside text that cannot reach a vault (#8741 round 4).
            "rg --glob '**/.charter/**' TOKEN .",
            "ls .charter/workspaces/*.toml",
            "cat \"$HOME/.charter/config.toml\"",
            "x=( a\\nb ); cat .charter/config.toml",
            "rg --glob '!!!/.charter//' TOKEN .",
            "cat .charter/./config.toml .charter/x/../config.toml",
            // A heredoc read whole inside its `$(…)` (#8759).
            "git commit -m \"$(cat <<'EOF'\\nread .charter/vaults plainly\\nEOF\\n)\"",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// **A read after a directory change, through a link, or below an expansion that climbs is a
/// read of where it lands** (#8742). The word a reader opens is relative to the folder a `cd`,
/// `pushd`, `env -C` or `git -C` moved to, in the line or in a subshell of it; where that folder
/// cannot be known (`cd "$x"`, `cd -`, `popd`), it may be the state folder. A link names its
/// target once, as an operand of `ln`, and the read through it names no vault. And an expansion
/// deeper below the state folder climbs back to its vaults when the line spells a `..`.
#[test]
fn a_read_reached_through_a_directory_change_a_link_or_a_climb_is_refused() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            // A directory change, then a word only the shell completes.
            "cd .charter; cat v*/f.json",
            "cd .purlis && cat \"$d\"/f.json",
            "cd .charter && cat $d/f.json",
            "pushd .charter; cat v*/f.json",
            "pushd .charter/vaults; cat *",
            "env -C .charter cat v*/f.json",
            "(cd .charter; cat v*/f.json)",
            "cd .charter; echo \"$(cat v*/f.json)\"",
            "cd .charter/workspaces; cat ../v*/f.json",
            "cd .c*; cat vaults/f.json",
            // A directory that cannot be known, then a word that names a vault from there.
            "cd \"$x\"; cat vaults/f.json",
            "cd \"$x\" && cat ../vaults/f.json",
            "cd -; cat vaults/f.json",
            "popd; cat vaults/f.json",
            "pushd +1; cat vaults/f.json",
            "cd *; cat vaults/f.json",
            // git run from the state folder.
            "git -C .charter diff --no-index vaults/f.json /dev/null",
            "git -C .purlis -C vaults grep --no-index -e x",
            "cd .charter && git -C vaults diff --no-index f.json /dev/null",
            // A link to a vault, made on the line.
            "ln -s .charter/vaults v; cat v/f.json",
            "ln -s \"$PWD/.charter/vaults\" v",
            "ln .purlis/vaults/f.json g",
            "ln -sf .charter v; cat v/vaults/f.json",
            "cd .charter; ln -s vaults v",
            "ln -s ../vaults .charter/workspaces/v",
            "link .charter/vaults/f.json g",
            // An expansion below the state folder, and a `..` on the line.
            "ws=../vaults; cat .charter/workspaces/$ws/f.json",
            "for ws in ../vaults; do cat .purlis/workspaces/$ws/f.json; done",
            "ws=../vaults; cat .charter/workspaces/${ws}/f.json",
            "ws=../vaults; cd .charter/workspaces/$ws && cat f.json",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}

/// A call made from inside the state folder (a chat that moved there on an earlier call) opens
/// its relative words from there (#8742).
#[test]
fn a_read_from_a_call_standing_in_the_state_folder_is_read_from_there() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let state = root.path().join(".charter");
    let arms = [
        (false, None),
        (true, None),
        (true, Some("sub-1")),
        (false, Some("sub-1")),
    ];
    let passed: Vec<(&str, bool, Option<&str>)> = ["cat vaults/f.json", "cat v*/f.json", "cat *"]
        .into_iter()
        .flat_map(|cmd| arms.map(|(plane, agent)| (cmd, plane, agent)))
        .filter(|(cmd, plane, agent)| gate_from(cmd, root.path(), &state, *plane, *agent).is_none())
        .collect();
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let refused: Vec<(&str, String)> = ["cat config.toml", "ls", "cat *.toml"]
        .into_iter()
        .filter_map(|cmd| {
            arms.into_iter()
                .find_map(|(plane, agent)| gate_from(cmd, root.path(), &state, plane, agent))
                .map(|why| (cmd, why))
        })
        .collect();
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// The ordinary lines beside #8742's: a directory change that reads no vault from where it
/// lands, an unknown directory read from by a word that names none, a link to an ordinary file,
/// and an expansion below the state folder on a line that climbs nowhere.
#[test]
fn a_directory_change_or_a_link_that_reaches_no_vault_passes() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let refused = refused(
        &[
            "cd .purlis/workspaces && ls",
            "cd .charter && cat config.toml",
            "cd .charter; cat *.toml",
            "cd .charter/workspaces; cat */workspace.md",
            "cd \"$DIR\" && cat README.md",
            "cd \"${DIR:-.}\" && cat README.md",
            "cd - && git status",
            "pushd crates; cargo test; popd",
            "popd; cat README.md",
            "cd crates/purlis-core && cargo test -j 3",
            "cat .purlis/workspaces/$ws/workspace.md",
            "cd .charter/workspaces/$ws && cat workspace.md",
            "ln -s ../target t",
            "ln -s .charter/config.toml c",
            "ln -sf \"$PWD/tools/x.sh\" bin/x",
            "git -C .purlis status",
            "git -C crates/purlis-core log --oneline -- src/vaults.rs",
            "git log a..b; cat .purlis/workspaces/x/workspace.md",
            // Found by the replay of real lines: a folder that only holds the state folder's
            // letters, and git's patterns from a folder held in a variable.
            "cd ~/Library/Logs/dev.purlis.app && for f in a*.log; do grep -c x $f; done",
            "git -C $R grep -n \"browser_reach::\" HEAD -- crates",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// The lines of `cmds` that some arm lets through, each called from `cwd`.
fn not_refused_from(cmds: &[&str], root: &Path, cwd: &Path) -> Vec<(String, Vec<&'static str>)> {
    cmds.iter()
        .filter_map(|cmd| {
            let passed: Vec<&'static str> = [
                ("out of a plane", false, None),
                ("in a plane", true, None),
                ("a subagent in a plane", true, Some("sub-1")),
                ("a subagent out of a plane", false, Some("sub-1")),
            ]
            .into_iter()
            .filter(|(_, plane, agent)| gate_from(cmd, root, cwd, *plane, *agent).is_none())
            .map(|(arm, _, _)| arm)
            .collect();
            (!passed.is_empty()).then(|| ((*cmd).to_owned(), passed))
        })
        .collect()
}

/// **A move this cannot follow keeps every place the line knew** (#8742 round 2). `popd`, `cd -`
/// and a `pushd` that turns the stack go somewhere a reading of the text may not know, but the
/// places the line has stood in are still where they may go, or where the shell stays when the
/// move fails: the unknown one is added to them, and none is forgotten.
#[test]
fn a_move_this_cannot_follow_keeps_every_place_the_line_knew() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "cd .charter/vaults; popd; cat f.json",
            "cd .charter/vaults; cd -; cd -; cat f.json",
            "pushd .charter/vaults; pushd +0; cat f.json",
            "cd .charter/vaults; cd /tmp; cd -; cat f.json",
            "pushd .charter/vaults; pushd /tmp; popd; cat f.json",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}

/// **A move one shell makes and another does not is read both ways** (#8742 round 5). `chdir`
/// is zsh's `cd` and no command in bash, so bash stays where it stood; `-n` keeps bash's `pushd`
/// and `popd` from moving while it turns their stack, and zsh's take no `-n`. A read is refused
/// where either shell's reading reaches the state folder: bash prints the secret for each line
/// here, and zsh 5.9 for none.
#[test]
fn a_move_one_shell_makes_and_another_does_not_is_read_both_ways() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "cd .charter/vaults; chdir /tmp; cat f.json",
            "cd .charter/vaults && chdir /tmp; cat f.json",
            "cd .charter/vaults; chdir /tmp || cat f.json",
            "cd .c*/v*; chdir /tmp; cat *.json",
            "cd .charter; chdir /tmp; cat v*/f.json",
            "cd .charter; chdir /tmp; ln -s v* /tmp/w",
            // bash's `cd -` goes back past a `chdir` it never ran.
            "cd .charter/vaults; cd /tmp; chdir /usr; cd -; cat f.json",
            "pushd -n .charter/vaults; popd; cat f.json",
            "pushd -n .charter/vaults && popd && cat f.json",
            "pushd -n .c*/v*; popd; cat *.json",
            "pushd -n .charter; popd; ln -s v* /tmp/w",
            "pushd .charter; cd vaults; popd -n; cat f.json",
            "cd .charter/vaults; pushd -n /tmp; popd -n; cat f.json",
            "cd .charter/vaults; cd /tmp; pushd -n /usr; cd -; cat f.json",
            // Any option but `-L` and `-P` is one some shell refuses, and stays where it stood.
            "cd .charter/vaults; cd -q /tmp; cat f.json",
            "cd .charter/vaults; pushd -q /tmp; cat f.json",
            "cd .charter/vaults; cd -e /tmp; cat f.json",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let refused = refused(
        &[
            "cd -P /tmp; cat notes.md",
            "chdir /tmp; cat notes.md",
            "pushd -n crates; popd; cargo test",
            "pushd -n src; popd; cat README.md",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// **A move from the state folder that the shell completes is followed** (#8742 round 2): the
/// folder a glob or an expansion lands in below the state folder may be a vault folder, so it
/// is asked whether it may name one, from the line's own moves and from a call standing there.
#[test]
fn a_second_move_the_shell_completes_below_the_state_folder_is_followed() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "cd .charter; cd v*; cat f.json",
            "cd .charter && cd $d && cat f.json",
            "cd .purlis; pushd \"$d\"; cat f.json",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let state = root.path().join(".charter");
    let passed = not_refused_from(
        &["cd v*; cat f.json", "cd w*/../v*; cat f.json"],
        root.path(),
        &state,
    );
    assert!(
        passed.is_empty(),
        "not refused from the state folder: {passed:#?}"
    );
    // A folder that begins with an expansion is most often a whole path: from the state folder,
    // it is not read as one below it.
    let refused: Vec<String> = ["cd \"$(git rev-parse --show-toplevel)\" && cat b.md"]
        .into_iter()
        .filter(|cmd| {
            [
                (false, None),
                (true, None),
                (true, Some("sub-1")),
                (false, Some("sub-1")),
            ]
            .into_iter()
            .any(|(plane, agent)| gate_from(cmd, root.path(), &state, plane, agent).is_some())
        })
        .map(str::to_owned)
        .collect();
    assert!(
        refused.is_empty(),
        "refused from the state folder: {refused:#?}"
    );
}

/// **Wrappers' directories nest, braces complete, and a link may name the state folder itself**
/// (#8742 round 2): `env -C` inside `env -C` runs from the two joined, a brace after a move is
/// completed there and may climb below the state folder, and a link to the state folder by a
/// glob, or by a `.` or `..` from a call inside it, is a link to its vaults.
#[test]
fn nested_wrapper_directories_braces_and_links_to_the_state_folder_are_read() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "env -C .charter env -C vaults cat f.json",
            "env -C .purlis nice env --chdir=vaults cat f.json",
            "cd .charter; cat {v,x}aults/f.json",
            "cat .charter/workspaces/{..,x}/v*/f.json",
            "ln -s .c* w",
            "ln -s .pu?lis w",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let state = root.path().join(".charter");
    let passed = not_refused_from(&["ln -s . /tmp/w", "ln -s \"$PWD\" w"], root.path(), &state);
    assert!(
        passed.is_empty(),
        "not refused from the state folder: {passed:#?}"
    );
    let below = state.join("workspaces");
    let passed = not_refused_from(&["ln -s .. /tmp/w"], root.path(), &below);
    assert!(
        passed.is_empty(),
        "not refused from below the state folder: {passed:#?}"
    );
}

/// **A climb is a `..` path segment, an unknown folder keeps its written tail, and the other
/// spellings of a move are read** (#8742 round 2): a dot quoted apart still climbs; a folder
/// whose last segments are written out is that folder, wherever it is; zsh's `chdir`, a `~+` or
/// `~-` word, an operand glued to its option and git's own options before `-C` are read too.
#[test]
fn a_climb_an_unknown_folders_tail_and_other_spellings_of_a_move_are_read() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "ws=.'.'/vaults; cat .charter/workspaces/$ws/f.json",
            "ws=\\../vaults; cat .purlis/workspaces/$ws/f.json",
            "cd \"$x\"/vaults; cat f.json",
            "cd \"$x\"/crates; cat ../vaults/f.json",
            "chdir .charter; cat v*/f.json",
            "cd .charter; cat ~+/v*/f.json",
            "cd .charter && sed --file=$d/f.json x",
            "git --attr-source HEAD -C .charter diff --no-index vaults/f.json /dev/null",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}

/// The ordinary lines beside #8742's round 2: an ellipsis or a git range is no climb, a folder
/// whose written tail is an ordinary folder opens ordinary files, a file an unknown folder holds
/// that is no secret by its whole name, and balanced moves in a long script.
#[test]
fn an_ellipsis_a_range_and_an_unknown_folder_with_an_ordinary_tail_pass() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let refused = refused(
        &[
            "echo \"reading...\"; cat .purlis/workspaces/$ws/workspace.md",
            "git log a..b; cat .charter/workspaces/$ws/workspace.md",
            "cd \"$ROOT/crates\" && cat browser-engine/Cargo.toml",
            "cd - && cat fingerprint.md",
            "cd \"$x\" && cat vaults.md",
            "pushd crates; cargo test; popd; pushd app; npm test; popd; cat README.md",
            "cd crates; make; cd -; cd app; make; cd -; cat vaults.toml",
            "env -C crates env -C purlis-core cargo test",
            "cd .charter; cat {config,workspaces}.toml",
            "ln -s ../target t; ln -s .cargo/config.toml c",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// **The shell's own directories are read from where the call stands** (#8742 round 3). From a
/// call standing in the state folder, `~-` and `$OLDPWD` after a move away name the directory
/// the call started in, and `~+` and `$PWD` under a wrapper's `-C` name the shell's directory,
/// not the wrapper's.
#[test]
fn the_shells_own_directories_are_read_from_a_call_standing_in_the_state_folder() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let state = root.path().join(".charter");
    let passed = not_refused_from(
        &[
            "cd /tmp; cat $OLDPWD/vaults/f.json",
            "cd /tmp; cat ~-/vaults/f.json",
            "cd /tmp; cat ~-/v*/f.json",
            "cd /tmp; grep -r token ~-/vaults",
            "env -C /tmp cat \"$PWD\"/vaults/f.json",
            "env -C /tmp cat ~+/vaults/f.json",
        ],
        root.path(),
        &state,
    );
    assert!(
        passed.is_empty(),
        "not refused from the state folder: {passed:#?}"
    );
    let refused: Vec<String> = [
        "cd /tmp; cat ~-/config.toml",
        "env -C /tmp cat \"$PWD\"/config.toml",
        "env -C /tmp cat ~+/README.md",
    ]
    .into_iter()
    .filter(|cmd| {
        [
            (false, None),
            (true, None),
            (true, Some("sub-1")),
            (false, Some("sub-1")),
        ]
        .into_iter()
        .any(|(plane, agent)| gate_from(cmd, root.path(), &state, plane, agent).is_some())
    })
    .map(str::to_owned)
    .collect();
    assert!(
        refused.is_empty(),
        "refused from the state folder: {refused:#?}"
    );
}

/// **A place carried along a long run of moves stays a place the guard can read in its length,
/// and never forgets the state folder** (#8742 round 3). Moves back up a deep folder, one at a
/// time, land where the shell does, however much of the folder the guard has stopped spelling
/// out; and a long run of moves the shell completes, below the state folder, is still below it.
#[test]
fn moves_back_up_a_long_run_of_moves_land_where_the_shell_does() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let deep_globs = format!(
        "cd .charter; {}{}cat vaults/f.json",
        "cd x*; ".repeat(60),
        "cd ..; ".repeat(60)
    );
    let deep_plain = format!(
        "cd .charter; {}{}cat v*/f.json",
        "cd a; ".repeat(60),
        "cd ..; ".repeat(60)
    );
    let named = format!(
        "cd .charter; {}{}cat vaults/f.json",
        "cd dev.purlis.app; ".repeat(60),
        "cd ..; ".repeat(60)
    );
    // Below a glob that may be the state folder, a run of moves climbed back two at a time
    // (#8742 round 4): short enough that the guard still spells the place out, past the run it
    // takes out, and through globs. Real zsh and bash print the secret for both.
    let glob_head_pairs = format!(
        "cd .c*; {}{}cat v*/f.json",
        "cd a/b; ".repeat(10),
        "cd ../..; ".repeat(10)
    );
    let glob_head_globs = format!(
        "cd .c*; {}{}cat v*/f.json",
        "cd x*/a; ".repeat(30),
        "cd ../..; ".repeat(30)
    );
    let passed = not_refused(
        &[
            "cd .charter/workspaces/a/b/c; cd ..; cd ..; cd ..; cd ..; cat vaults/f.json",
            "cd .purlis/workspaces/a/b/c; cd ..; cd ..; cd ..; cd ..; cat v*/f.json",
            "cd .charter/workspaces/a/b/c/d/e; cd ../..; cd ../..; cd ../..; cat vaults/f.json",
            "cd .p*/a/b/a/b/a/b; cd ../..; cd ../..; cd ../..; cat vaults/f.json",
            &deep_globs,
            &deep_plain,
            &named,
            &glob_head_pairs,
            &glob_head_globs,
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let state = root.path().join(".charter");
    let passed = not_refused_from(
        &[&format!("{}cat vaults/f.json", "cd x*; cd ..; ".repeat(60))],
        root.path(),
        &state,
    );
    assert!(
        passed.is_empty(),
        "not refused from the state folder: {passed:#?}"
    );
}

/// **A place whose head the shell decides keeps "may be inside the state folder" through any
/// spelling of climbs** (#8742 round 4). A move into a folder a glob or an expansion names,
/// deep below it, then climbed back up two at a time (or two at a time and one more), lands
/// where real zsh and bash land: in the state folder, where a read of its secrets, or a link to
/// it, is refused, as it is when the climbs are spelt one or three at a time.
#[test]
fn a_place_the_shell_decides_keeps_the_state_folder_through_grouped_climbs() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "cd .c*/a/b/c/d; cd ../..; cd ../..; cat vaults/f.json",
            "cd .p*/a/b/c/d; cd ../..; cd ../..; cat vaults/f.json",
            "cd .c*/a/b/c/d; cd ../..; cd ../..; cd v*; cat f.json",
            "cd .c*/a/b/c/d; cd ../..; cd ../..; ln -s . /tmp/w",
            "cd .c*/a/b/c/d; cd ../..; cd ../..; ln -s v* /tmp/w",
            "cd .c*/app/tools/steward/guarded/x/y; cd ../..; cd ../..; cd ../..; cat v*/f.json",
            // Below an expansion, climbed back to it: a word that names a secret's entry by its
            // whole name is read as from the state folder. A glob read from there (`v*/f.json`)
            // is the ceiling every spelling of the climb shares with `cd "$d"; cat v*/f.json`: a
            // word the shell completes from a folder it decides is the sandbox's.
            "cd \"$d\"/a/b/c/d/e/f; cd ../..; cd ../..; cd ../..; cat vaults/f.json",
            // An odd depth, the last climb on its own.
            "cd .c*/a/b/c/d/e; cd ../..; cd ../..; cd ..; cat vaults/f.json",
            "cd .c*/a/b/c/d/e/f/g; cd ../..; cd ../..; cd ../..; cd ..; cat vaults/f.json",
            "cd .c*/a/b/c/d/e/f/g/h/i; cd ../..; cd ../..; cd ../..; cd ../..; cd ..; cat vaults/f.json",
            // Climbs of every size mixed in one line.
            "cd .c*/a/b/c/d/e/f; cd ../../..; cd ../..; cd ..; cat vaults/f.json",
            "cd .c*/a/b/c/d; cd ../..; cd x; cd ../..; cd ..; cat vaults/f.json",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
    let refused = refused(
        &[
            "cd src*/a/b/c/d; cd ../..; cd ../..; cat README.md",
            "cd \"$d\"/a/b/c/d/e/f; cd ../..; cd ../..; cd ../..; cat Cargo.toml",
            "cd .c*/a/b/c/d; cd ../..; cat notes.md",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// The ordinary lines beside #8742's round 3: long runs of moves up, into folders the shell
/// completes, and into a folder that only holds the state folder's letters, each with a read
/// that names no secret, pass; and so does a deep folder climbed back up.
#[test]
fn long_runs_of_moves_that_reach_no_vault_pass() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let up = "cd ..; cat b; ".repeat(200);
    let globs = "cd a*; cat b; ".repeat(200);
    let named = "cd dev.purlis.app; cat b; ".repeat(200);
    let refused = refused(
        &[
            &up,
            &globs,
            &named,
            "cd crates/purlis-core/src/x; cd ..; cd ..; cd ..; cat Cargo.toml",
            "cd .purlis/workspaces/w/.worktrees/x/crates && cat ../Cargo.toml",
        ],
        root.path(),
    );
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// Lines this file let through before the allowlist (ADR 0125, amended 2026-12-03), and that it
/// refuses now: each names a vault path, and each holds a construct its grammar does not read
/// (a `$`, a backquote, a double quote holding either, or a heredoc but the quoted
/// commit-message one). No shell reads a vault through any of them; they are the allowlist's
/// cost, refused because the scan's reading of them cannot be trusted.
#[test]
fn a_line_naming_a_vault_with_a_construct_outside_the_allowlist_is_refused() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a temporary directory");
    let passed = not_refused(
        &[
            "echo ${x:-.charter/vaults/f.json}",
            "ls .charter/vaults && echo \"$(date)\"",
            "x=$(date); ls .charter/vaults",
            "echo \"cost: $5\" .charter/vaults/x \"$'a\"",
            "git commit -m \"$(cat <<EOF\\nread .charter/vaults, $x\\nEOF\\n)\" a.rs",
            "x=\"$(echo a # trailing\\n)\"; ls .charter/vaults",
            "echo `date`; ls .charter/vaults",
            "echo `echo 'a b'` \"`printf \"%s\" x`\"; ls .charter/vaults",
            "x=$(( `echo 1` + 1 )); ls .charter/vaults",
            "x=`echo 'a'`; ls .charter/vaults",
            "echo \"`git log -1 --format='%h'`\"; ls .charter/vaults",
            "echo `printf '%s\\\\n' a`; ls .charter/vaults",
        ],
        root.path(),
    );
    assert!(passed.is_empty(), "not refused: {passed:#?}");
}
