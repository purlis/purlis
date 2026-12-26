// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Every profile purlis compiles for a chat on Linux is judged as it reads** (#10414): the
//! wrap's indexed judging beside reading the profile's rules in turn, for every harness at both
//! levels, on the paths the profile itself names, the later-code names in the folders a chat
//! writes, near misses of each, and connections. Each run tries an even share of the paths; the
//! ignored test tries them all.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use purlis_linux_sandbox::profile::{FileOp, Kind, Op, Profile, Remote};
use purlis_session_protocol::hostlink::{LinkKey, Pinned};

use super::{Applied, Form, Machine, Os, PLANTED, claude_wrap, codex, for_start, opencode, real};
use crate::harness::Harness;

const FULL: &str =
    "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\", \"toolchains\"]\n";
const FLOOR: &str = "schema = 1\n";

/// The rule's own strings in `profile`, unquoted: its paths, and its patterns as written.
fn strings_in(profile: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = profile;
    while let Some(at) = rest.find('"') {
        let raw = rest[..at].ends_with('#');
        let mut said = String::new();
        let mut chars = rest[at + 1..].char_indices();
        let mut end = rest.len();
        while let Some((here, c)) = chars.next() {
            match c {
                '"' => {
                    end = at + 1 + here + 1;
                    break;
                }
                '\\' if !raw => said.extend(chars.next().map(|(_, c)| c)),
                c => said.push(c),
            }
        }
        out.insert(said);
        rest = &rest[end..];
    }
    out
}

/// A path the pattern `pattern` is about: its letters, each class by its first, each choice left
/// out. Not always one it matches, which is as good a path to try.
fn about(pattern: &str) -> String {
    let mut out = String::new();
    let mut chars = pattern.trim_start_matches('^').chars();
    let mut depth = 0;
    while let Some(c) = chars.next() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth > 0 => {}
            '\\' => out.extend(chars.next()),
            '[' => {
                let within: String = chars.by_ref().take_while(|c| *c != ']').collect();
                out.push(if within.starts_with('^') {
                    'n'
                } else {
                    within.chars().next().unwrap_or('n')
                });
            }
            '$' | '?' | '*' | '+' | '|' => {}
            '.' => out.push('n'),
            c => out.push(c),
        }
    }
    out
}

/// `path` and what is a letter, a name or a case away from it.
fn near(path: &str) -> [String; 6] {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    [
        path.to_owned(),
        format!("{path}/below/it"),
        format!("{path}x"),
        format!("{folder}/deeper/down/{name}"),
        format!("{folder}/{}", name.to_uppercase()),
        folder.to_owned(),
    ]
}

/// The paths tried against `profile`; with `all`, every later-code name in every folder it lets a
/// chat write.
fn paths_for(profile: &Profile, text: &str, all: bool) -> Vec<PathBuf> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for said in strings_in(text) {
        if said.starts_with('/') {
            out.extend(near(&said));
        } else if said.starts_with('^') {
            out.extend(near(&about(&said)));
        }
    }
    let mut folders: Vec<PathBuf> = profile.reach().written;
    folders.push("/srv/another".into());
    let mut names = BTreeSet::new();
    for (at, planted) in PLANTED.iter().enumerate() {
        let name = planted.path.replace("**", "any/depth");
        for (which, folder) in folders.iter().enumerate() {
            if all || which == at % folders.len() {
                names.extend(near(&format!("{}/{name}", folder.display())));
            }
        }
    }
    // And each name in a package, where most are free, and a package below each name.
    let mut nested = BTreeSet::new();
    for (at, planted) in PLANTED.iter().enumerate() {
        let name = planted.path.replace("**", "any/depth");
        for (which, folder) in folders.iter().enumerate() {
            if all || which == at % folders.len() {
                let folder = folder.display();
                nested.extend(near(&format!("{folder}/node_modules/p/{name}")));
                nested.extend(near(&format!("{folder}/{name}/node_modules/p")));
            }
        }
    }
    // A share of each spread evenly, so a run is seconds: the ignored test tries them all.
    let share = |paths: BTreeSet<String>, most: usize| {
        let step = if all { 1 } else { paths.len().div_ceil(most) };
        paths.into_iter().step_by(step.max(1)).map(PathBuf::from)
    };
    share(out, 90)
        .chain(share(names, 90))
        .chain(share(nested, 90))
        .collect()
}

/// Where the chat of each of [`compiled`]'s profiles works, in its project.
const CWD: &str = "workspaces/w/.worktrees/repo/branch";

/// Another project this machine remembers, among the packages the chat in `cwd` writes.
fn another_project(cwd: &Path) -> PathBuf {
    cwd.join("node_modules/other")
}

/// Every profile compiled on a Linux runner, each harness at each level, by what it is.
fn compiled() -> Vec<(String, String, tempfile::TempDir)> {
    let mut out = Vec::new();
    for (level, manifest) in [("full", FULL), ("floor", FLOOR)] {
        for harness in [Harness::ClaudeCode, Harness::Codex, Harness::Opencode] {
            let held = tempfile::tempdir().expect("a folder");
            let base = real(held.path());
            let (home, plane, tmp) = (base.join("home"), base.join("project"), base.join("tmp"));
            let config = home.join(".config");
            let cwd = plane.join(CWD);
            for made in [&config, &cwd, &tmp] {
                std::fs::create_dir_all(made).expect("a folder");
            }
            std::fs::write(plane.join("purlis.toml"), manifest).expect("the manifest");
            let desktop = Pinned {
                device: "01JA0DESKT0P00000000000000".into(),
                key: LinkKey::generate().expect("a key").public(),
            };
            crate::runnerlink::pair(&config, &desktop).expect("paired");
            let machine = Machine {
                env: crate::secrets::Env::of(&[(
                    crate::machine::HOME_VAR,
                    config.to_str().expect("a path"),
                )]),
                home: Some(home),
                os: Os::Linux,
            };
            super::KNOWN_HERE.with(|known| *known.borrow_mut() = vec![another_project(&cwd)]);
            let applied: Applied = for_start(harness, &plane, &machine, &|_| true)
                .expect("it starts")
                .expect("a sandbox in force");
            super::KNOWN_HERE.with(|known| known.borrow_mut().clear());
            let text = match applied.form() {
                Form::ClaudeWrapped(wrap) => {
                    claude_wrap::profile(wrap, &cwd, &tmp, &[4040], None, None)
                }
                Form::Codex(wrap) => codex::profile(wrap, &cwd, &tmp, &[4040], None),
                Form::Opencode(wrap) => opencode::profile(wrap, &cwd, &tmp, &[4040], None),
                Form::ClaudeCode(_) => panic!("Claude Code is wrapped on a runner"),
            }
            .expect("a profile");
            out.push((format!("{harness:?} {level}"), text, held));
        }
    }
    out
}

/// How many answers were compared for `text`, and how many of them allowed.
fn compared(what: &str, text: &str, all: bool) -> (usize, usize) {
    let profile = Profile::parse(text).expect("the Linux wrap reads it");
    let (mut answers, mut allowed) = (0, 0);
    let mut held = |path: &Path, ops: &[FileOp], kind: Kind| {
        for op in ops {
            let op = Op::File {
                what: *op,
                path,
                kind,
            };
            let plain = profile.allows_in_turn(&op);
            assert_eq!(profile.allows(&op), plain, "{what}: {op:?}");
            answers += 1;
            allowed += usize::from(plain);
        }
    };
    use FileOp::{Create, Mode, ReadData, ReadMetadata, Times, Unlink, WriteData};
    let others = [
        (Unlink, Kind::Symlink),
        (Mode, Kind::Regular),
        (Times, Kind::Directory),
        (ReadMetadata, Kind::Regular),
        (Create, Kind::Symlink),
    ];
    for (at, path) in paths_for(&profile, text, all).iter().enumerate() {
        held(path, &[ReadData, WriteData], Kind::Regular);
        held(path, &[Create], Kind::Directory);
        // And each path by one of the rest, in turn.
        let (op, kind) = others[at % others.len()];
        held(path, &[op], kind);
    }
    let sockets = strings_in(text);
    let mut ops = vec![Op::Connect(Remote::Unix(None))];
    for path in sockets.iter().filter(|it| it.starts_with('/')) {
        ops.push(Op::Connect(Remote::Unix(Some(Path::new(path)))));
        ops.push(Op::BindUnix(Path::new(path)));
    }
    for ip in [
        "127.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "192.0.2.7",
        "2001:db8::7",
    ] {
        for port in [22, 443, 4040] {
            for here in [false, true] {
                let ip = ip.parse().expect("an address");
                ops.push(Op::Connect(Remote::Ip { ip, port, here }));
            }
        }
    }
    for op in &ops {
        assert_eq!(
            profile.allows(op),
            profile.allows_in_turn(op),
            "{what}: {op:?}"
        );
    }
    (answers, allowed)
}

fn compare_every_profile(all: bool) {
    let compiled = compiled();
    let counts: Vec<(usize, usize)> = std::thread::scope(|scope| {
        let runs: Vec<_> = compiled
            .iter()
            .map(|(what, text, _)| scope.spawn(move || compared(what, text, all)))
            .collect();
        runs.into_iter()
            .map(|run| {
                run.join()
                    .unwrap_or_else(|why| std::panic::resume_unwind(why))
            })
            .collect()
    });
    for ((what, text, _), (answers, allowed)) in compiled.iter().zip(counts) {
        let rules = text.matches("\n(").count() + 1;
        println!("{what}: {rules} rules, {answers} answers the same, {allowed} of them allowed");
        assert!(
            allowed > 0 && allowed < answers,
            "{what}: {allowed} of {answers} allowed, so the comparison says little"
        );
    }
}

/// #10344: each harness's chat, at each level, holds the names of another project this machine
/// remembers, though it lies among packages, where the names are free.
#[test]
fn a_remembered_project_among_packages_keeps_its_names_in_every_harness() {
    for (what, text, held) in compiled() {
        let profile = Profile::parse(&text).expect("the Linux wrap reads it");
        let makes = |path: PathBuf| {
            profile.allows(&Op::File {
                what: FileOp::Create,
                path: &path,
                kind: Kind::Regular,
            })
        };
        let cwd = real(held.path()).join("project").join(CWD);
        let other = another_project(&cwd);
        assert!(makes(other.join("src/main.rs")), "{what}");
        assert!(
            makes(cwd.join("node_modules/p/.vscode/tasks.json")),
            "{what}"
        );
        assert!(!makes(other.join(".vscode/tasks.json")), "{what}");
    }
}

#[test]
fn every_profile_compiled_on_linux_is_judged_as_reading_its_rules_in_turn_does() {
    compare_every_profile(false);
}

/// All of it: each later-code name in each folder a chat writes. Long, and for a release build:
/// it reads each rule in turn for tens of thousands of paths, which is what #10414 took away.
#[test]
#[ignore = "long: run by hand, in a release build, when the judging or the compiler of the rules changes"]
fn every_name_in_every_folder_is_judged_as_reading_the_rules_in_turn_does() {
    compare_every_profile(true);
}
