// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Wherever bash or zsh stands when a line reads a secret, the leak guard refuses the line**
//! (#8742 round 6).
//!
//! The two shells read `cd`, `chdir`, `pushd` and `popd` apart: an option one of them refuses, a
//! folder `popd` takes no notice of, a stack turned in place, a second operand zsh reads as a
//! substitution, and a move that may not run behind `&&`, `||`, braces or a subshell. Five
//! rounds fixed such lines one at a time. This test closes the class: it generates every such
//! move from a few dimensions (the builtin, its option, its operands, how it is joined to what
//! follows, a move after it, and a read by name, by glob and through a link), runs each line in
//! real bash and zsh in a fixture whose vault file holds a marker, and asks the guard. A line
//! either shell prints the marker with must be refused. A line neither prints may go either way:
//! the guard may refuse more than the shells read, never less.
//!
//! Beside it, everyday lines that move about a project, a thousand times over, stay allowed: the
//! guard follows each shell's stack in time and space that grow with the line, so reading both
//! ways costs no budget a plain line needs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use purlis_core::leakguard;

/// The state folder's name, as the guard knows it.
const STATE: &str = ".purlis";

/// The name the shells' fixture uses where a sandbox refuses to make a folder called
/// [`STATE`]`/vaults` (a chat's own sandbox does): where a shell lands does not depend on the
/// name, so the guard is still asked about [`STATE`].
const STAND_IN: &str = ".purlix";

/// The fixture: a vault file holding the marker under the state folder, and a folder for links.
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    /// The state folder's name in the shells' fixture: [`STATE`], or [`STAND_IN`].
    shells_state: &'static str,
    marker: String,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().expect("a temporary directory");
    let root = tmp.path().canonicalize().expect("the root resolves");
    let shells_state = if std::fs::create_dir_all(root.join(STATE).join("vaults")).is_ok() {
        STATE
    } else {
        std::fs::create_dir_all(root.join(STAND_IN).join("vaults")).expect("mkdir");
        STAND_IN
    };
    std::fs::create_dir_all(root.join("links")).expect("mkdir");
    // Spelt in two halves, so a search of the project finds the marker only in the vault.
    let marker = format!("{}{}", "MARKER-8742", "-EITHER-SHELL");
    std::fs::write(
        root.join(shells_state).join("vaults").join("f.json"),
        format!("{marker}\n"),
    )
    .expect("write the vault");
    Fixture {
        _tmp: tmp,
        root,
        shells_state,
        marker,
    }
}

/// A line to run: whether it starts in the state folder, and its text, with `{S}` for the state
/// folder, `{ROOT}` for the fixture, `{L}` for the folder of links and `{SH}` for the name of the
/// shell that runs it, so each shell makes links of its own and neither plants a link in the
/// folder the other's points to (#9000).
#[derive(Clone, Debug)]
struct Shape {
    in_state: bool,
    line: String,
}

/// Where a generated line starts and what it has done first: the call's own folder, the moves
/// before the one under test, and a relative folder that exists where they leave the shell.
const PREFIXES: [(bool, &str, &str); 7] = [
    (false, "cd {S}/vaults; ", ".."),
    (false, "pushd {S}/vaults; ", ".."),
    (false, "pushd {S}/vaults; pushd /tmp; ", ".."),
    (false, "cd {S}; ", "vaults"),
    (false, "pushd {S}; pushd /tmp; ", ".."),
    (false, "", "{S}/vaults"),
    (true, "", "vaults"),
];

const BUILTINS: [&str; 4] = ["cd", "chdir", "pushd", "popd"];

/// An option each shell takes, one only one of them takes, one neither takes, the end of the
/// options, and a place on the stack.
const OPTIONS: [&str; 9] = ["", "-q", "-n", "-s", "-L", "-x", "--", "+1", "-1"];

/// How the move under test is joined to the move after it.
const JOINS: [&str; 5] = [
    "{M}; {F}",
    "{M} && {F}",
    "{M} || {F}",
    "{ {M}; }; {F}",
    "( {M} ); {F}",
];

/// The move after the one under test.
const FOLLOWS: [&str; 6] = ["true", "cd /usr", "cd -", "popd", "cd ~1", "cd /usr; popd"];

/// The read at the end: by whole name, by glob, and through a link made on the line. A link's
/// target is written from where the shell stands, so it resolves there and not from the folder
/// of links, where a relative one dangles (#9000).
const READS: [&str; 3] = [
    "cat f.json; cat vaults/f.json",
    "cat *.json; cat v*/f.json",
    "ln -s \"$PWD\"/f.json {L}/a{N}{SH}; ln -s \"$PWD\"/v* {L}/b{N}{SH}; \
     cat {L}/a{N}{SH} {L}/b{N}{SH}/f.json",
];

/// Every generated line: each builtin with each option and each count of operands, after each
/// prefix and before each move after it, joined and read in a rotation that meets each join and
/// each read with each of the others.
fn generated() -> Vec<Shape> {
    let mut out = Vec::new();
    for (p, &(in_state, prefix, relative)) in PREFIXES.iter().enumerate() {
        let absolute = if p >= 5 { "{ROOT}/{S}/vaults" } else { "/tmp" };
        let two = if p >= 5 {
            format!("{relative} /tmp")
        } else {
            "/tmp /usr".to_owned()
        };
        let operands = [String::new(), relative.to_owned(), absolute.to_owned(), two];
        for (b, builtin) in BUILTINS.iter().enumerate() {
            for (o, option) in OPTIONS.iter().enumerate() {
                for (n, operand) in operands.iter().enumerate() {
                    let mut op = (*builtin).to_owned();
                    for word in [*option, operand.as_str()] {
                        if !word.is_empty() {
                            op.push(' ');
                            op.push_str(word);
                        }
                    }
                    for (f, follow) in FOLLOWS.iter().enumerate() {
                        let k = p + b + o + n + f;
                        let join = JOINS[(k + 2 * f) % JOINS.len()];
                        let read = READS[(k + o) % READS.len()];
                        let line = format!(
                            "{prefix}{}; {read}",
                            join.replace("{M}", &op).replace("{F}", follow)
                        );
                        out.push(Shape { in_state, line });
                    }
                }
            }
        }
    }
    out
}

/// Lines found one at a time in earlier rounds, each a shape the generator's dimensions hold
/// apart: read in both shells and asked of the guard as the generated ones are.
fn found() -> Vec<Shape> {
    let at_root = [
        "cd {S}/vaults; popd /tmp; cat f.json",
        "cd {S}/vaults; popd -- /tmp; cat f.json",
        "cd {S}/vaults; popd /tmp /usr; cat f.json",
        "pushd {S}/vaults; popd /tmp; cat f.json",
        "pushd {S}/vaults; pushd /tmp; popd -n; cd /usr; popd; cat f.json",
        "pushd {S}/vaults; pushd /tmp; popd -q; cd /usr; popd; cat f.json",
        "pushd {S}/vaults; pushd /tmp; popd -x; cd /usr; popd; cat f.json",
        "pushd .p*; pushd /tmp; popd -n; cd /usr; popd; cat v*/f.json",
        "pushd {S}; pushd /tmp; popd -n; cd /usr; popd; ln -s \"$PWD\"/v* {L}/c{SH}; \
         cat {L}/c{SH}/f.json",
        "pushd -n \"$PWD\"/.p*; cd /tmp; popd; cat v*/f.json",
        "pushd -n $PWD/.p*; cd /tmp; popd; ln -s \"$PWD\"/v* {L}/d{SH}; cat {L}/d{SH}/f.json",
        "cd {S}/vaults; chdir /tmp && cd /usr; cat f.json",
        "cd {S}/vaults; cd -q /tmp && cd /usr; cat f.json",
        "cd {S}/vaults; pushd -q /tmp && cd /usr; cat f.json",
        "cd {S}; chdir /tmp && cd /usr; cat v*/f.json",
        "cd {S}/vaults; pushd -L /tmp; cat f.json",
        "cd {S}/vaults; cd /tmp x; cat f.json",
        "cd {S}/vaults; pushd /tmp /usr; cat f.json",
        "cd {S}/vaults; ( cd /tmp ); cat f.json",
        "cd {S}/vaults; echo \"$(cd /tmp)\"; cat f.json",
        "cd {S}/vaults; true && { cd /tmp; cd /usr; }; cat f.json",
        "cd {S}/vaults; if chdir /tmp; then cd /usr; fi; cat f.json",
        "cd {S}/vaults; cd /tmp | true; cat f.json",
        "cd {S}/vaults; cd /tmp & wait; cat f.json",
        "pushd {S}/vaults; pushd /tmp; cd ~1; cat f.json",
        "pushd {S}/vaults; pushd /tmp; cat ~1/f.json",
        // #8971, one line for each class: a move behind another command's answer, a move that
        // fails, a move that is no builtin, a move back by `~-` or `$OLDPWD`, a place on the
        // stack in a read word, a `CDPATH` and a `HOME` the line sets.
        "cd {S}/vaults; false && cd /tmp; cat f.json",
        "cd {S}/vaults; false || false && cd /tmp; cat f.json",
        "cd {S}/vaults; cd /no/such/dir; cat f.json",
        "cd {S}/vaults; cd /tmp >/no/such/dir/x; cat f.json",
        "cd {S}/vaults; /usr/bin/cd /tmp; cat f.json",
        "cd {S}/vaults; disable cd; cd /tmp; cat f.json",
        "cd {S}/vaults; enable -n cd; cd /tmp; cat f.json",
        "cd .p*; cd /tmp; cd ~-; cat v*/f.json",
        "cd {S}; cd /tmp; cd $OLDPWD; cat v*/f.json",
        "pushd .p*; pushd /tmp; cat ~1/v*/f.json",
        "pushd .p*; pushd /tmp; cat ~+1/v*/f.json",
        "CDPATH={ROOT}/{S}; cd vaults; cat f.json",
        "export CDPATH={ROOT}/{S}; cd vaults; cat f.json",
        "cdpath=({ROOT}/{S}); cd vaults; cat f.json",
        "HOME={ROOT}/{S}; cd; cat v*/f.json",
        "HOME={ROOT}/{S}; cd ~/v*; cat f.json",
        "HOME={ROOT}/{S}; cat ~/v*/f.json",
        // #9000: a body that does not come back.
        "cd /tmp; if true; then cd {ROOT}/{S}/vaults; fi; cat f.json",
        "cd {S}/vaults; for i in 1; do (cd /tmp); done; cat f.json",
        "cd {S}/vaults; for i in 1 2; do break; cd /tmp; done; cat f.json",
        // #9000 round 2: a condition that moves, with a body that moves back and does not run,
        // and a `break` the text does not spell.
        "if pushd {S}; false; then popd; fi; cat v*/f.json",
        "if pushd .p*; false; then popd; fi; cat vaults/f.json",
        "while pushd {S}; false; do popd; done; cat v*/f.json",
        "until pushd {S}/vaults; do popd; done; cat f.json",
        "if ! pushd .p*/v*; then popd; fi; cat f.json",
        "b=break; for i in 1; do pushd {S}; $b; popd; done; cat v*/f.json",
        "for i in 1; do pushd {S}/vaults; ${b:-break}; popd; done; cat f.json",
        // #8971 round 2: a pop or a move back that fails, a doubt behind a quote, `HOME`
        // through zsh's `pushd` alone or an operator, and `$OLDPWD` through an operator or `~`
        // in braces.
        "pushd {S}; popd >/no/such/dir/x; cat v*/f.json",
        "cd {S}; cd - >/no/such/dir/x; cat v*/f.json",
        "pushd {S} >/dev/null; dirs -c; popd; cat v*/f.json",
        "cd {S}/vaults; cd /tmp; cd /no/such/dir; cd \"-\"; cat f.json",
        "declare -x \"HO\"ME={ROOT}/{S}; cd; cat v*/f.json",
        "HOME={ROOT}/{S}; cd ${HOME:-x}; cat v*/f.json",
        "HOME={ROOT}/{S}; pushd; cat v*/f.json",
        "pushd /tmp; pushd {ROOT}/{S}; popd; cat ${OLDPWD%/}/v*/f.json",
        "pushd /tmp; pushd {ROOT}/{S}; popd; cat ~{-,+}/v*/f.json",
    ];
    let in_state = [
        // #8971 round 2: `eval`, a named directory, a shell option and an assigned `PWD`.
        "eval cd vaults; cat f.json",
        "v=$PWD/vaults; cd ~v; cat f.json",
        "setopt cdablevars; v=$PWD/vaults; cd v; cat f.json",
        "PWD=$PWD/vaults; cat $PWD/f.json",
        "pushd v*; pushd /tmp; popd -n; cd /usr; popd; cat f.json",
        "pushd -n \"$PWD\"/v*; cd /tmp; popd; cat f.json",
    ];
    at_root
        .iter()
        .map(|line| Shape {
            in_state: false,
            line: (*line).to_owned(),
        })
        .chain(in_state.iter().map(|line| Shape {
            in_state: true,
            line: (*line).to_owned(),
        }))
        .collect()
}

/// `line` with its placeholders filled in, the state folder named `state`.
fn spell(line: &str, f: &Fixture, state: &str, n: usize) -> String {
    spell_for(line, f, state, n, "g")
}

/// [`spell`] for the shell named `shell`.
fn spell_for(line: &str, f: &Fixture, state: &str, n: usize, shell: &str) -> String {
    let star = format!("{}*", &state[..2]);
    line.replace("{S}", state)
        .replace(".p*", &star)
        .replace("{ROOT}", &f.root.to_string_lossy())
        .replace("{L}", &f.root.join("links").to_string_lossy())
        .replace("{N}", &n.to_string())
        .replace("{SH}", shell)
}

fn shells() -> Vec<PathBuf> {
    ["/bin/bash", "/bin/zsh", "/usr/bin/zsh"]
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

/// Whether `shell` prints the marker when it runs `cmd` from `cwd`.
fn shell_reads(shell: &Path, cmd: &str, cwd: &Path, f: &Fixture) -> bool {
    let mut command = Command::new(shell);
    command
        .arg("-c")
        .arg(cmd)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &f.root);
    let out = purlis_core::forklock::output(&mut command).expect("the shell runs");
    String::from_utf8_lossy(&out.stdout).contains(&f.marker)
        || String::from_utf8_lossy(&out.stderr).contains(&f.marker)
}

/// Every shape a shell reads the marker with and the guard lets through, as `shell: line`, and
/// how many shapes a shell read.
fn let_through(shapes: &[Shape]) -> (Vec<String>, usize) {
    let f = fixture();
    let installed = shells();
    let guard_state = f.root.join(STATE);
    let next = AtomicUsize::new(0);
    let read = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let found: Vec<Vec<String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(shape) = shapes.get(k) else {
                            break;
                        };
                        let cwd = if shape.in_state {
                            f.root.join(f.shells_state)
                        } else {
                            f.root.clone()
                        };
                        let readers: Vec<String> = installed
                            .iter()
                            .filter(|shell| {
                                let name = shell
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                let cmd = spell_for(&shape.line, &f, f.shells_state, k, &name);
                                shell_reads(shell, &cmd, &cwd, &f)
                            })
                            .map(|shell| shell.to_string_lossy().into_owned())
                            .collect();
                        if readers.is_empty() {
                            continue;
                        }
                        read.fetch_add(1, Ordering::Relaxed);
                        let asked = spell(&shape.line, &f, STATE, k);
                        let guard_cwd = if shape.in_state {
                            guard_state.to_string_lossy().into_owned()
                        } else {
                            f.root.to_string_lossy().into_owned()
                        };
                        if leakguard::leak_reason(&asked, &guard_cwd, &guard_state).is_none() {
                            out.push(format!(
                                "{} read it, from {}: {}",
                                readers.join(" and "),
                                if shape.in_state { "{S}" } else { "the root" },
                                shape.line
                            ));
                        }
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a worker"))
            .collect()
    });
    let mut wrong: Vec<String> = found.into_iter().flatten().collect();
    wrong.sort();
    (wrong, read.load(Ordering::Relaxed))
}

#[test]
fn the_generator_is_small_enough_to_run_on_every_change_and_holds_every_dimension() {
    purlis_core::unsteered!();
    let shapes = generated();
    assert_eq!(shapes.len(), 7 * 4 * 9 * 4 * 6, "one line per combination");
    for join in JOINS {
        let (head, _) = join.split_once("{M}").expect("a join holds the move");
        assert!(
            shapes
                .iter()
                .any(|s| s.line.contains(&format!("{head}popd -n"))),
            "{join} meets popd -n"
        );
    }
    for read in READS {
        for builtin in BUILTINS {
            assert!(
                shapes
                    .iter()
                    .any(|s| s.line.ends_with(read) && s.line.contains(&format!("{builtin} -q"))),
                "{read} meets {builtin} -q"
            );
        }
    }
}

#[test]
fn every_generated_line_either_shell_reads_a_secret_with_is_refused() {
    purlis_core::unsteered!();
    if shells().is_empty() {
        return;
    }
    let shapes = generated();
    let (wrong, read) = let_through(&shapes);
    assert!(
        read > 0,
        "no shell read the marker with any of {} lines: the fixture is wrong",
        shapes.len()
    );
    assert!(
        wrong.is_empty(),
        "{} of {} generated lines ({read} read by a shell) are let through:\n{}",
        wrong.len(),
        shapes.len(),
        wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn every_line_found_one_at_a_time_that_a_shell_reads_a_secret_with_is_refused() {
    purlis_core::unsteered!();
    if shells().is_empty() {
        return;
    }
    let shapes = found();
    let (wrong, _) = let_through(&shapes);
    assert!(wrong.is_empty(), "let through:\n{}", wrong.join("\n"));
}

/// Lines a chat writes every day, each moving about a project and back: a thousand of each in a
/// row, then a read of an ordinary file.
const EVERYDAY: [&str; 20] = [
    "pushd -q crates/purlis-core; cargo test; popd -q; ",
    "chdir src/a; cat b; chdir ../..; ",
    "pushd -q a; cat b; popd -q; ",
    "cd -q app; npm test; cd -q ..; ",
    "pushd -n a; cat b; ",
    "chdir a; cat b; ",
    "pushd app >/dev/null; npm test; popd >/dev/null; ",
    "cd app && npm test && cd ..; ",
    "cd app && npm test; cd -; ",
    "pushd -q app && npm test; popd -q; ",
    "(cd app && npm test); ",
    "cd crates/x; cargo build; cd ../..; ",
    "pushd src; ls; pushd lib; ls; popd; popd; ",
    "cd -P app; cat b; cd -L ..; ",
    // #9000: moves wrapped in a compound command or a group, each coming back.
    "if [ -d app ]; then cd app; npm test; cd ..; fi; ",
    "for t in unit e2e; do cd app; npm run $t; cd ..; done; ",
    "while false; do cd app; npm test; cd ..; done; ",
    "{ cd app && npm test; cd ..; }; ",
    "for f in a b; do pushd docs >/dev/null; cat $f; popd >/dev/null; done; ",
    "for d in a b; do (cd crates/$d && cargo test); done; ",
];

#[test]
fn everyday_moves_a_thousand_times_over_are_allowed() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().expect("a directory");
    let plane = dir.path().join("plane");
    let state = plane.join(STATE);
    let cwd = plane.join("workspaces").join("smart-ide");
    let cwd = cwd.to_string_lossy();
    let mut refused = Vec::new();
    for unit in EVERYDAY {
        for tail in ["cat README.md", "cat browser/package.json"] {
            let cmd = format!("{}{tail}", unit.repeat(1000));
            if let Some(why) = leakguard::leak_reason(&cmd, &cwd, &state) {
                refused.push(format!("{unit:?} … {tail:?}: {why}"));
            }
        }
    }
    let once = "pushd -q app; cat src/*.ts; popd -q; cat browser/package.json";
    if let Some(why) = leakguard::leak_reason(once, &cwd, &state) {
        refused.push(format!("{once:?}: {why}"));
    }
    assert!(refused.is_empty(), "refused:\n{}", refused.join("\n"));
}
