// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a read-here folder adds to a Claude Code chat's rules (#9961): how much text, under which
//! spellings of the spool's path, and that the line the chat starts with carries them. Claude Code
//! hands its sandbox every denied path in one argument, and macOS holds a whole command line to
//! 1 MiB, so rules past that leave the chat unable to run any command.

use std::path::{Path, PathBuf};

use super::super::grant::Grants;
use super::super::{At, Decided, Form, Level, Machine, Words, claude, decide};
use super::{armed_with, compiled_at, glob_regex, holds, listed, machine, ruled, settings_in};
use crate::harness::Harness;
use crate::hoststart::read_here_in;

/// A project's folder of the spool and a chat's own in it, named as purlis names them.
const PROJECT: &str = "697f8e155389dc0f";
const OWN: &str = "01MAF3RGVMYR6TDJ5YJKMAM9QW.822126afb01aea423923869abcbf4f5f";

/// Names in the spool, below it, that are not the chat's own folder nor above it.
fn others() -> Vec<String> {
    let another = "01MAF3RGVMYR6TDJ5YJKMAM9QX.822126afb01aea423923869abcbf4f5f";
    vec![
        "planted".to_owned(),
        ".hidden".to_owned(),
        "\u{e9}".to_owned(),
        PROJECT[..15].to_owned(),
        format!("{PROJECT}0"),
        "697f8e155389dc0e/x".to_owned(),
        format!("{PROJECT}/planted"),
        format!("{PROJECT}/.hidden"),
        format!("{PROJECT}/\u{e9}"),
        format!("{PROJECT}/{another}"),
        format!("{PROJECT}/{another}/00000000000000000001.json"),
        format!("{PROJECT}/{}", &OWN[..OWN.len() - 1]),
        format!("{PROJECT}/{OWN}0"),
    ]
}

/// The text of every rule and path Claude Code hands its sandbox, in bytes.
fn text_of(settings: &claude::Settings) -> usize {
    let lists = ["allowRead", "allowWrite", "denyRead", "denyWrite"];
    let paths = lists.iter().flat_map(|key| listed(settings, key));
    settings
        .deny
        .iter()
        .cloned()
        .chain(paths)
        .map(|it| it.len())
        .sum()
}

fn compiled() -> claude::Settings {
    let root = tempfile::tempdir().expect("a project");
    claude::settings(&compiled_at(root.path(), None, &Grants::default())).expect("compiles")
}

/// Every other name below `spool` is held by `denyWrite` alone and by the Edit rules alone, and the
/// chat's own folder by neither.
fn only_its_own_is_open(after: &claude::Settings, spool: &Path) {
    for (list, globs) in [
        ("denyWrite", listed(after, "denyWrite")),
        ("the Edit rules", ruled(after, "Edit")),
    ] {
        let read: Vec<_> = globs.iter().map(|glob| glob_regex(glob)).collect();
        for other in others() {
            let shut = spool.join(other);
            assert!(holds(&read, &shut), "{list}: {} is open", shut.display());
        }
        let own = spool.join(PROJECT).join(OWN);
        for open in [own.join("00000000000000000001.json"), own] {
            assert!(!holds(&read, &open), "{list}: {} is shut", open.display());
        }
    }
}

/// In a home on this Mac, with every spelling of its path written, a folder adds at most 64 KB. It
/// added about 228 KB, and the merge queue's macOS run could start no command at all.
#[test]
fn a_read_here_folder_adds_at_most_64_kb_to_a_chats_rules() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let before = compiled();
    let after = before.spooling_reads_here(Some(&spool.join(PROJECT).join(OWN)));
    let added = text_of(&after) - text_of(&before);
    assert!(added <= 64 * 1024, "{added} bytes");
}

/// The chat's own folder opens, and every other name of the spool stays refused, under every
/// spelling of the path to it: as written, across the data volume's firmlink, by the volume's own
/// name, and in another case.
#[test]
fn every_other_name_of_the_spool_is_refused_under_every_spelling_of_its_path() {
    let written = "/Users/someone/Library/Application Support";
    let spool = read_here_in(Path::new(written));
    let after = compiled().spooling_reads_here(Some(&spool.join(PROJECT).join(OWN)));
    for spelling in [
        written.to_owned(),
        format!("/System/Volumes/Data{written}"),
        format!("/Volumes/Macintosh HD{written}"),
        written.to_uppercase(),
    ] {
        only_its_own_is_open(&after, &read_here_in(Path::new(&spelling)));
    }
}

/// Where the app's data folder is a link to a folder of another name, the kernel names the spool by
/// that one: the same names are refused under both.
#[cfg(unix)]
#[test]
fn a_spool_reached_through_a_link_is_refused_by_the_name_it_leads_to_as_well() {
    let dir = tempfile::tempdir().expect("a folder");
    let base = dir.path().canonicalize().expect("resolved");
    let (support, kept) = (base.join("support"), base.join("kept"));
    std::fs::create_dir_all(&support).expect("a folder");
    std::fs::create_dir_all(kept.join("read-here")).expect("a folder");
    let spool = read_here_in(&support);
    std::os::unix::fs::symlink(&kept, spool.parent().expect("the data folder")).expect("a link");
    let after = compiled().spooling_reads_here(Some(&spool.join(PROJECT).join(OWN)));
    only_its_own_is_open(&after, &spool);
    only_its_own_is_open(&after, &kept.join("read-here"));
}

/// The line a chat starts with carries those rules and no others: the rules that shut the whole
/// spool are gone from it, the ones on its hook socket's folder are all there, and so is a rule of
/// the person's own that follows the compiled ones.
#[test]
fn the_line_carries_the_narrowed_rules_and_every_other_one() {
    let home = machine().home.expect("a home");
    let spool = read_here_in(&home.join("Library/Application Support"));
    let own = spool.join(PROJECT).join(OWN);
    let compiled = compiled();
    let whole = format!("Edit(/{})", spool.display());
    assert!(compiled.deny.contains(&whole), "it starts out shut");

    let sockets = tempfile::tempdir().expect("a folder");
    let socket = sockets.path().join("hooks.sock");
    let persons = "Read(//somewhere/of/the/persons)".to_owned();
    let mut armed = armed_with(&compiled);
    let mut blob = settings_in(&armed);
    blob["permissions"]["deny"]
        .as_array_mut()
        .expect("a list")
        .push(persons.clone().into());
    armed[1] = blob.to_string();

    let line = crate::harness::claude::reporting_on(
        armed,
        &compiled,
        Some(&socket),
        None,
        None,
        Some(&own),
    )
    .expect("a line");
    let mut carried: Vec<String> = settings_in(&line)["permissions"]["deny"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|rule| rule.as_str().expect("a rule").to_owned())
        .collect();
    let mut wanted = compiled
        .reporting_on(Some(&socket))
        .spooling_reads_here(Some(&own))
        .deny;
    wanted.push(persons);
    carried.sort();
    wanted.sort();
    let missing: Vec<_> = wanted.iter().filter(|it| !carried.contains(it)).collect();
    let left: Vec<_> = carried.iter().filter(|it| !wanted.contains(it)).collect();
    assert!(
        missing.is_empty() && left.is_empty(),
        "missing: {missing:?}\nleft: {left:?}"
    );
}

/// A sandboxed chat at the floor in a home of its own, whose rules already hold `padding` more
/// bytes, with its project and its home.
fn a_chat_with(padding: usize, base: &Path) -> (super::super::Applied, PathBuf, PathBuf) {
    let (root, home) = (base.join("project"), base.join("home"));
    for folder in [&root, &home] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    std::fs::write(
        root.join(crate::names::PLANE_MANIFEST.write),
        "schema = 1\n",
    )
    .expect("the manifest");
    let on_this_mac = Machine {
        home: Some(home.clone()),
        ..machine()
    };
    let decided = decide(
        Harness::ClaudeCode,
        &root,
        &on_this_mac,
        &|_| true,
        None,
        None,
    );
    let Ok(Some(Decided::Sandboxed(mut applied))) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    assert_eq!(applied.level(), Level::Floor);
    applied.answered(include_str!(
        "../../../../../tests/fixtures/harness-versions/claude.txt"
    ));
    let Form::ClaudeCode(settings) = &mut *applied.form else {
        panic!("compiled for Claude Code");
    };
    let rule = format!("Edit(//{})", "x".repeat(92));
    settings
        .deny
        .extend(std::iter::repeat_n(rule, padding / 100));
    (*applied, root, home)
}

/// A chat whose rules with the folder would pass 768 KB is given none, so its commands go on
/// starting: its line names no folder and leaves the whole spool denied. Binds the chat's ports.
#[test]
fn a_chat_whose_rules_would_be_too_long_is_given_no_read_here_folder() {
    for (padding, given) in [(768 * 1024, false), (0, true)] {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("resolved");
        let (applied, root, home) = a_chat_with(padding, &base);
        let spool = read_here_in(&home.join("Library/Application Support"));
        let own = spool.join(PROJECT).join(OWN);
        let form = applied.form_in(Some(&root));
        let Form::ClaudeCode(settings) = form else {
            panic!("compiled for Claude Code");
        };
        let confinement = applied.confine().expect("started").expect("a proxy");
        let line = applied
            .line(
                Words {
                    program: "claude".to_owned(),
                    command: Vec::new(),
                    armed: armed_with(&settings),
                    charters: Vec::new(),
                },
                &At {
                    cwd: Some(&root),
                    read_here: Some(&own),
                    confinement: Some(&confinement),
                    ..At::default()
                },
            )
            .expect("a line");
        let named = line
            .env
            .iter()
            .any(|(key, _)| key == crate::hookwire::READ_HERE_ENV);
        assert_eq!(named, given, "{padding} bytes more: its folder is named");
        let whole = format!("Edit(/{})", spool.display());
        assert_eq!(
            line.args.iter().any(|word| word.contains(&whole)),
            !given,
            "{padding} bytes more: the whole spool is shut"
        );
        // Asked as the chat starts, before the folder is made.
        assert_eq!(
            applied.keeps_reads_here(Some(&spool), Some(&root)),
            given,
            "{padding} bytes more"
        );
    }
}

/// What the app logs then: how long the rules would be, how long they may be, and what is lost.
#[test]
fn a_chat_with_no_room_for_a_read_here_folder_is_logged_in_plain_words() {
    assert_eq!(
        super::super::no_room_for_reads_here(800 * 1024 + 1),
        "purlis: this chat has no read-here folder, because its sandbox's rules would be 801 KB with \
         one and its commands may not start past 768 KB; a vault read it makes in its own process \
         while no app listens leaves no line"
    );
}
