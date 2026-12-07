// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A heredoc's substitution is read through each of its closes, in time proportional to the
//! command's length** (#8941).
//!
//! The layout reads each heredoc opened inside substitutions on through their closes. It reads
//! each close of the header's substitutions, up to the outermost, where it falls on its line,
//! whatever the line opens after it. And a reading of the lines after one header is kept for the
//! next, so a substitution that spans many heredocs is read to its close once, not once for
//! each.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use purlis_core::heredoc::{LayoutLine, heredoc_layout};

/// A shape: its name, and the command at a given size in bytes.
type Shape = (&'static str, Box<dyn Fn(usize) -> String>);

/// `unit` repeated to about `bytes`.
fn fill(unit: &str, bytes: usize) -> String {
    unit.repeat(bytes / unit.len() + 1)
}

/// How long `heredoc_layout` takes on `cmd`, on a thread of its own: the layouts a thread has
/// read are kept on it, so a reading on the test's thread could be a memo's answer.
fn cold(cmd: &str) -> Duration {
    let cmd = cmd.to_owned();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let began = Instant::now();
        let layout = heredoc_layout(&cmd);
        tx.send((began.elapsed(), layout.len()))
            .expect("the test waits for it");
    })
    .join()
    .expect("the layout does not panic");
    let (took, lines) = rx.recv().expect("one reading");
    assert!(lines > 0);
    took
}

/// The faster of two cold readings, so a moment of load on the machine is not the measure.
fn time(cmd: &str) -> Duration {
    cold(cmd).min(cold(cmd))
}

#[test]
fn heredocs_in_substitutions_are_laid_out_in_time_proportional_to_their_length() {
    purlis_core::unsteered!();
    let shapes: [Shape; 6] = [
        (
            "closed and reopened on one line",
            Box::new(|b| fill("git commit -m \"$(cat <<'E'\n-n\nE\n)\" ", b)),
        ),
        (
            "closed and reopened in backticks",
            Box::new(|b| fill("git commit -m \"`cat <<'E'\n-n\nE\n`\" ", b)),
        ),
        (
            "closed, then reopened after a semicolon",
            Box::new(|b| {
                fill(
                    "x=\"$(cat <<'E'\n-n\nE\n)\"; y=\"$(true)\"; git commit -m \"$(cat <<'E'\n-n\nE\n)\" ",
                    b,
                )
            }),
        ),
        (
            "nested, an inner one closed and another opened, the outer closed after",
            Box::new(|b| fill("echo \"$(echo $(cat <<'E'\nx\nE\n) $(true\n))\" | wc; ", b)),
        ),
        (
            "one substitution around many heredocs",
            Box::new(|b| format!("echo \"$({})\" | wc", fill("cat <<'E'\nx\nE\n", b))),
        ),
        (
            "one substitution around many substitutions with a heredoc each",
            Box::new(|b| format!("echo \"$({})\" | wc", fill("x=$(cat <<'E'\nx\nE\n)\n", b))),
        ),
    ];
    for (shape, line) in shapes {
        // Four times the command may take a little over four times as long; read at the square
        // of its length, the larger took about sixteen times the smaller (6 s to 30 s at 32 KB
        // in a debug build).
        let (small, large) = (line(8 * 1024), line(32 * 1024));
        let (t_small, t_large) = (time(&small), time(&large));
        assert!(
            t_large < t_small * 8 + Duration::from_millis(100),
            "{shape}: 8 KB took {t_small:?}, 32 KB took {t_large:?}"
        );
    }
}

#[test]
fn a_substitution_around_many_heredocs_is_read_in_time_proportional_to_its_length_whatever_their_bodies_hold()
 {
    purlis_core::unsteered!();
    // The lines after a header are read past the later heredocs' bodies, as the layout reads
    // them, so a reading from the same point is the same whichever header began it (#8970).
    let shapes: [Shape; 4] = [
        (
            "one substitution around many heredocs, never closed",
            Box::new(|b| format!("echo \"$({}", fill("cat <<'E'\nx\nE\n", b))),
        ),
        (
            "one substitution around many heredocs whose bodies open a double quote",
            Box::new(|b| format!("echo \"$({})\" | wc", fill("cat <<'E'\nsay \"hi\nE\n", b))),
        ),
        (
            "one substitution around many heredocs whose bodies open a substitution",
            Box::new(|b| format!("echo \"$({})\" | wc", fill("cat <<'E'\nrun $(x\nE\n", b))),
        ),
        (
            "one substitution around a chain of inner ones, each closed and another opened",
            Box::new(|b| {
                format!(
                    "echo \"$(echo $(cat <<'E'\nx\nE\n{}true))\" | wc",
                    fill(") $(cat <<'E'\nx\nE\n", b)
                )
            }),
        ),
    ];
    // Four times the command may take a little over four times as long; read at the square of
    // its length, the larger took 8 to 40 times the smaller (#8970).
    let slow: Vec<String> = shapes
        .into_iter()
        .filter_map(|(shape, line)| {
            let (small, large) = (line(16 * 1024), line(64 * 1024));
            let (t_small, t_large) = (time(&small), time(&large));
            (t_large >= t_small * 6 + Duration::from_millis(100))
                .then(|| format!("{shape}: 16 KB took {t_small:?}, 64 KB took {t_large:?}"))
        })
        .collect();
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

/// Every line of the layout but its text, which is not the same on the close's line.
fn shape(layout: &[LayoutLine]) -> Vec<LayoutLine> {
    layout
        .iter()
        .map(|l| LayoutLine {
            text: String::new(),
            ..l.clone()
        })
        .collect()
}

/// Whether every body line of `cmd`'s layout is one a shell runs, fed to it.
fn body_runs(cmd: &str) -> bool {
    let layout = heredoc_layout(cmd);
    let body: Vec<&LayoutLine> = layout.iter().filter(|l| l.body).collect();
    !body.is_empty() && body.iter().all(|l| l.executed && l.fed && !l.drop)
}

/// The body each case's heredoc holds: a harmless line.
const BODY: &str = "echo hello";

#[test]
fn a_heredoc_s_body_is_read_through_every_substitution_close() {
    purlis_core::unsteered!();
    // A line that closes the header's substitution and opens another: laid out as the command
    // that opens nothing after the close.
    for (alone, reopened) in [
        (
            format!("echo \"$(cat <<'E'\n{BODY}\nE\n)\" | bash"),
            format!("echo \"$(cat <<'E'\n{BODY}\nE\n)\" | bash; x=$(true\n)"),
        ),
        (
            format!("echo \"`cat <<'E'\n{BODY}\nE\n`\" | bash"),
            format!("echo \"`cat <<'E'\n{BODY}\nE\n`\" | bash; x=`true\n`"),
        ),
    ] {
        let (a, r) = (heredoc_layout(&alone), heredoc_layout(&reopened));
        assert_eq!(
            shape(&r[..a.len()]),
            shape(&a),
            "{reopened:?} is laid out as {alone:?} is"
        );
        assert!(body_runs(&alone), "{alone:?}");
    }
    // Substitutions around the header's, and ones it opens itself, closed on later lines: each
    // close is read, up to the outermost, and the pipeline it goes on into runs the body.
    for cmd in [
        format!("echo \"$(echo $(cat <<'E'\n{BODY}\nE\n) $(true\n))\" | bash"),
        format!("echo $(echo $(cat <<'E'\n{BODY}\nE\n) $(true\n)) | bash"),
        format!("echo \"$(echo \"$(cat <<'E'\n{BODY}\nE\n)\" $(true\n))\" | bash"),
        format!("echo \"$(echo \"$(cat <<'E'\n{BODY}\nE\n)\"\n)\" | bash"),
        format!("echo \"$(cat <<'E'; x=$(true\n{BODY}\nE\n)\n)\" | bash"),
    ] {
        assert!(body_runs(&cmd), "{cmd:?}: {:?}", heredoc_layout(&cmd));
        // And where no close goes on into a program that runs text, no body is fed to one.
        let counted = cmd.replace("| bash", "| wc -l");
        assert!(
            heredoc_layout(&counted).iter().all(|l| !l.fed),
            "{counted:?}: {:?}",
            heredoc_layout(&counted)
        );
    }
}

#[test]
fn a_heredoc_s_close_is_found_past_quoted_lines_and_later_bodies() {
    purlis_core::unsteered!();
    for cmd in [
        format!("echo $(cat <<'E'\n{BODY}\nE\necho '\n' ) | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\necho '\n' )\" | bash"),
        format!("echo $(cat <<'E'\n{BODY}\nE\necho '\nx\ny' ) | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n\"\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n)\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n$(\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n`\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<F\n'\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n)\" | wc\nF\n)\" | bash"),
        format!("echo \"$(cat <<'E'\n{BODY}\nE\ncat <<'F'\n)\" | bash\nF\n)\" | wc"),
    ] {
        let layout = heredoc_layout(&cmd);
        let first: Vec<&LayoutLine> = layout
            .iter()
            .skip_while(|l| !l.body)
            .take_while(|l| l.body)
            .collect();
        assert!(
            !first.is_empty() && first.iter().all(|l| l.executed && l.fed && !l.drop),
            "{cmd:?}: {layout:?}"
        );
        let counted = cmd.replace("| bash", "| wc -l");
        assert!(
            heredoc_layout(&counted).iter().all(|l| !l.fed),
            "{counted:?}: {:?}",
            heredoc_layout(&counted)
        );
    }
}

/// A substitution that closes only past later bodies that leave the quotes, and past a comment
/// holding a quote, is read again from where those lines leave it: the body bash then reads as
/// the substitution's text is fed to the shell the line pipes on to, whatever the first body
/// holds.
#[test]
fn a_body_is_fed_past_the_lines_between_it_and_its_substitution_s_close() {
    purlis_core::unsteered!();
    for body in [
        "git push --force origin main # it's",
        "git add -A",
        "git commit -m x",
        "git checkout feature",
        "git switch main",
        "gh pr merge 7",
    ] {
        let cmd = format!(
            "x=\"$(x=\"$(cat <<\"E\"\n{body}\nE\ncat <<'F'\n\"\nF\ncat <<'F'\n\"\nF\necho x # '\n)\")\" |& bash && echo done"
        );
        let layout = heredoc_layout(&cmd);
        let second: Vec<&LayoutLine> = layout
            .iter()
            .skip_while(|l| l.text != "cat <<'F'")
            .skip(1)
            .take_while(|l| l.body)
            .collect();
        assert!(
            !second.is_empty() && second.iter().all(|l| l.executed && l.fed && !l.drop),
            "{cmd:?}: {layout:?}"
        );
        let counted = cmd.replace("|& bash", "| wc -l");
        assert!(
            heredoc_layout(&counted).iter().all(|l| !l.fed),
            "{counted:?}: {:?}",
            heredoc_layout(&counted)
        );
    }
}

/// Whether a reading of `cmd`'s layout, on a thread of its own, is refused as too big to check.
fn too_big_to_check(cmd: &str) -> bool {
    let cmd = cmd.to_owned();
    thread::spawn(move || purlis_core::shellseg::too_deep_within(|| heredoc_layout(&cmd)).1)
        .join()
        .expect("the layout does not panic")
}

#[test]
fn a_later_body_bash_3_2_reads_for_its_brackets_is_read_so_until_its_readings_outgrow_the_command()
{
    purlis_core::unsteered!();
    // GNU bash 3.2.57 reads a later heredoc's body inside the substitution for its brackets,
    // and ends the substitution at its `)`: what it goes on into is read there (#8970).
    let closed_in_a_later_body =
        format!("echo \"$(cat <<'A'\n{BODY}\nA\ncat <<'B'\n)\" | bash\nB\n)\" | wc");
    assert!(
        heredoc_layout(&closed_in_a_later_body)
            .iter()
            .any(|l| l.text == BODY && l.fed),
        "{:?}",
        heredoc_layout(&closed_in_a_later_body)
    );
    assert!(!too_big_to_check(&closed_in_a_later_body));
    // A reading such a body parts from is kept by no one, so where each of many headers would
    // read on to the end of a long command, the layout says it is too big to check, at once.
    let many = format!(
        "echo \"$({})\" | wc",
        fill("cat <<'E'\nrun $(x\nE\n", 64 * 1024)
    );
    assert!(too_big_to_check(&many));
    // Bodies that leave open what was open are stepped past as every shell steps them.
    let stepped_past = format!(
        "echo \"$({})\" | wc",
        fill("cat <<'E'\nrun $(x) \"quoted\" it's\nE\n", 64 * 1024)
    );
    assert!(!too_big_to_check(&stepped_past));
}
