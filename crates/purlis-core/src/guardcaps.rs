// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The caps a command meets before any guard reads it (#1355).
//!
//! A harness gives a `PreToolUse` hook a fixed time, and whether it lets the tool call through
//! when that time runs out is the harness's choice. Every guard's cost is meant to grow with the
//! command's length, but reviews kept finding shapes whose cost grew much faster: substitutions
//! nested inside quotes inside substitutions, chains of wrapper programs. So the command is
//! measured first, each cap in time linear in its length, and refused with one sentence when it
//! is past one:
//!
//! - **Its size**, [`MAX_COMMAND_BYTES`]. Chosen so an ASCII pull request body at a forge's
//!   largest (GitHub's 65,536 characters) still fits in a heredoc, with room to spare. A body
//!   in a script that takes more bytes a character is longer than that, and its route out is a
//!   file: `--body-file`, `git commit -F`.
//! - **How deeply its substitutions nest**, [`MAX_NESTING`], as
//!   [`shellseg::substitution_depth`] reads it. Reading a line's substitutions costs its length
//!   times this, so bounding it is what keeps the reading linear. A string a guard derives from
//!   the command and reads in turn is held to it too: a reading that meets one nested deeper
//!   fails closed ([`shellseg::too_deep_within`]).
//! - **How many wrapper programs stand in front of one program**, [`MAX_LAYERS`]: `env`,
//!   `nice`, `eval`, a shell's `-c` and the rest, each a layer a guard reads through to find the
//!   program. Counted in command position, segment by segment, so a word in quoted prose is
//!   never a layer.
//!
//! The caps are the cheap first line. The hook's time budget is the backstop behind them: a
//! shape that slips past every cap and is still slow is refused when the budget runs out, never
//! timed out by the harness (`purlis-cli`'s `guard.rs`).
//!
//! The caps refuse; they never allow. A command inside them is read by every guard as before.

use crate::{shellseg, shellwrap};

/// The trace reason a command refused here is tallied under.
pub const REASON: &str = "too-big-to-check";

/// The longest command, in bytes, a guard reads.
///
/// Measured (#1355): a 65,536-character ASCII pull request body in a quoted heredoc is under
/// 70 KB, so this holds an ASCII body at a forge's largest with room to spare. A body in a
/// script of two, three or four bytes a character is not held at that length, and the refusal
/// names the route out, a file the forge CLI reads (`--body-file`). Every guard's cost is
/// linear in the size up to here, and `every_guard_reads_a_hostile_command_in_linear_time`
/// holds the whole verdict on the slowest shapes known to its length, and, in an optimised
/// build each night, at this size and at the nesting cap well inside the hook's budget.
pub const MAX_COMMAND_BYTES: usize = 128 * 1024;

/// The deepest substitutions may nest. A commit message in `"$(cat <<'EOF'` is one level; the
/// deepest any of this repository's 3,000 latest commit messages reaches in a heredoc is 3
/// (measured for #1355), so 8 leaves room for a real command and none for a crafted one. It is
/// also as far out as [`shellseg::joined_segments`] hands a token, which is what keeps that
/// reading linear for any string; a reading that would have to go further fails closed.
pub const MAX_NESTING: usize = 8;

/// The most wrapper programs one program is run through — the cap the guards already held per
/// segment ([`shellwrap::split_env_chdir`]'s layers, #1286), with `eval` and a shell's `-c`
/// counted as layers too, applied before any guard parses the command.
pub const MAX_LAYERS: usize = 64;

/// How many commands deep the release floor reads a command inside a command: a shell's
/// script, an alias's expansion, the words fed to a shell's stdin (#866).
pub const MAX_COMMAND_DEPTH: usize = 16;

/// Whether one segment runs its program through more than [`MAX_LAYERS`] layers: the wrappers
/// [`shellwrap::split_env_chdir`] reads through, then `eval` or a shell's `-c`, then the
/// wrappers after that, each standing where the program would. Only words in command position
/// count, so prose a command carries in quotes is one word and never a layer.
///
/// Each round reads the words the wrappers left ([`shellwrap::Invocation::argv`]), never an
/// index into `segment`: `env -S` unpacks one word into several, so what the walk took is no
/// count of the segment's words (#9251).
///
/// Linear in the segment: every round takes one layer at least, and it stops past the cap.
fn too_many_layers(segment: &[String]) -> bool {
    let mut layers = 0usize;
    let mut words = segment.to_vec();
    loop {
        let mut it = shellwrap::split_env_chdir(&words);
        layers += it.layers.len();
        if it.too_deep || layers > MAX_LAYERS {
            return true;
        }
        let base = shellwrap::base_lower(&it.prog);
        let past = if base == "eval" {
            // bash and zsh take a leading `--` as the end of `eval`'s options, as the readers
            // do (#9236).
            1 + usize::from(it.argv.get(1).is_some_and(|w| w == "--"))
        } else if shellwrap::is_string_shell(&base) {
            // The shell's own options as the readers walk them, a value an option takes
            // included (`-o pipefail`, `--rcfile rc`), and among them a `-c`, alone or in a
            // cluster (`-lc`).
            let (runs_a_string, operand) = shellwrap::shell_options_end(&it.argv, false);
            if !runs_a_string {
                return false;
            }
            operand
        } else {
            return false;
        };
        layers += 1;
        if layers > MAX_LAYERS {
            return true;
        }
        it.argv.drain(..past.min(it.argv.len()));
        words = it.argv;
    }
}

/// The sentence a command nested too deeply to read is refused with.
pub fn too_deep_refusal() -> String {
    format!(
        "this command's substitutions are too deeply nested for purlis to check in time (the \
         most it reads is {MAX_NESTING} levels), so split it into smaller commands, or pass \
         long text with `--body-file` / `git commit -F <file>`."
    )
}

/// The sentence a command is refused with where a part of it has no end purlis can find for
/// certain, so what follows it cannot be read (#8657 round 3).
pub fn unreadable_refusal() -> String {
    format!(
        "purlis cannot tell for certain where a `${{…}}` or a `$(…)` in this command ends (a \
         `case` inside `$(…)`, a comment the shells read differently, or `${{…}}` nested past \
         {MAX_NESTING} levels), so it cannot check what runs after it. Put that part in a \
         command of its own, or write the script to a file and run the file."
    )
}

/// Why `cmd` is too big for the guards to read in time, or `None` when it is inside every cap.
pub fn refusal(cmd: &str) -> Option<String> {
    if cmd.len() > MAX_COMMAND_BYTES {
        return Some(format!(
            "this command is too long for purlis to check in time ({} bytes; the most it reads \
             is {MAX_COMMAND_BYTES}), so split it into smaller commands, or put the long text \
             in a file and pass the file: a pull request or issue body with `--body-file`, a \
             commit message with `git commit -F`.",
            cmd.len()
        ));
    }
    let (segments, depth) = shellseg::segments_and_depth(cmd);
    if depth > MAX_NESTING {
        return Some(too_deep_refusal());
    }
    if segments.iter().any(|segment| too_many_layers(segment)) {
        return Some(format!(
            "this command runs its program through more than {MAX_LAYERS} wrapper programs \
             (`env`, `nice`, `eval`, a shell's `-c` and the like), which is too deeply nested \
             for purlis to check in time, so split it into smaller commands."
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_heredoc_is_one_level_deep() {
        let cmd = "git commit -m \"$(cat <<'EOF'\nIt's done (see #1).\nEOF\n)\"";
        assert!(
            shellseg::substitution_depth(cmd) <= 4,
            "{}",
            shellseg::substitution_depth(cmd)
        );
        assert_eq!(refusal(cmd), None);
    }

    #[test]
    fn depth_counts_substitutions_open_at_once_and_not_ones_in_a_row() {
        assert_eq!(shellseg::substitution_depth("echo $(a $(b <(c)))"), 3);
        assert_eq!(shellseg::substitution_depth("echo $(a) $(b) $(c)"), 1);
        assert_eq!(shellseg::substitution_depth("echo '$(a $(b))'"), 0);
    }

    /// Words split from a line: what [`too_many_layers`] is handed for one segment.
    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn layers_are_counted_in_command_position_and_only_there() {
        let at_the_cap = format!("{}ls", "env ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&at_the_cap)));
        let past_it = format!("env {at_the_cap}");
        assert!(too_many_layers(&words(&past_it)));
        // `eval` and a shell's `-c`, in any cluster, are layers as a wrapper is.
        let mixed = format!("{}ls", "eval nice bash -lc ".repeat(MAX_LAYERS / 3 + 1));
        assert!(too_many_layers(&words(&mixed)));
        // Words that are not where a program stands are not layers.
        let prose = format!("echo {}", "env nice eval bash -c ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&prose)));
    }

    #[test]
    fn an_evals_end_of_options_and_a_shells_option_values_are_read_past() {
        // #9256: `eval --` runs what follows it, as every reader takes it since #9236.
        let ends = format!("{}ls", "eval -- ".repeat(MAX_LAYERS + 1));
        assert!(too_many_layers(&words(&ends)));
        // An option's value is no program: `-o pipefail`, `-O extglob`, `--rcfile rc`.
        for shell in [
            "bash -o pipefail -c ",
            "bash -euo pipefail -c ",
            "bash -O extglob -c ",
        ] {
            let deep = format!("{}ls", shell.repeat(MAX_LAYERS + 1));
            assert!(too_many_layers(&words(&deep)), "{shell}");
        }
        let rc = format!("{}ls", "bash --rcfile rc -c ".repeat(MAX_LAYERS + 1));
        assert!(too_many_layers(&words(&rc)));
        // At the cap, still inside it; and a dangling option takes no word that is not there.
        let at_the_cap = format!("{}ls", "bash -o pipefail -c ".repeat(MAX_LAYERS));
        assert!(!too_many_layers(&words(&at_the_cap)));
        assert!(!too_many_layers(&words("bash -c -o")));
        assert!(!too_many_layers(&words("eval --")));
    }
}

/// `env -S` unpacks a word into more words in front of the program (#9251): the layers it
/// packs are counted, and no reading of them runs past the segment's end.
#[cfg(test)]
mod split_string_tests {
    use super::*;
    use proptest::prelude::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn a_shell_packed_into_env_s_is_one_layer_and_the_reading_stops_at_the_segment_s_end() {
        assert!(!too_many_layers(&owned(&["env", "-S", "sh -c"])));
        assert!(!too_many_layers(&owned(&["env", "-S", "bash -lc", "ls"])));
    }

    #[test]
    fn layers_packed_into_env_s_count_toward_the_cap() {
        let packed = "eval ".repeat(MAX_LAYERS);
        assert!(too_many_layers(&owned(&["env", "-S", &packed, "ls"])));
        let under = "eval ".repeat(MAX_LAYERS - 2);
        assert!(!too_many_layers(&owned(&["env", "-S", &under, "ls"])));
    }

    /// The words a segment with `env -S` in it may hold: wrappers, shells with `-c`, packed
    /// strings that hold more of them, and plain words.
    fn word() -> impl Strategy<Value = String> {
        prop::sample::select(vec![
            "env",
            "-S",
            "-iS",
            "-S-i",
            "sh -c",
            "bash -lc",
            "sh",
            "-c",
            "-lc",
            "eval",
            "eval eval",
            "nice",
            "env -S",
            "env -S sh\\_-c",
            "-S sh -c",
            "zsh -c x",
            "x",
            "ls",
            "-i",
            "--",
            "a=b",
            "nice -n 1",
            "timeout 5",
            "'sh -c'",
            "",
        ])
        .prop_map(str::to_owned)
    }

    proptest! {
        #[test]
        fn no_segment_with_env_s_makes_the_layer_count_panic(
            words in prop::collection::vec(word(), 0..12)
        ) {
            let _ = too_many_layers(&words);
            let _ = refusal(&words.join(" "));
        }
    }
}
