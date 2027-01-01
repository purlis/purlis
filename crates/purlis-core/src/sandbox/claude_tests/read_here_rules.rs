// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a read-here folder adds to a Claude Code chat's rules (#9961): how much text, under which
//! spellings of the spool's path, and that the line the chat starts with carries them. Claude Code
//! hands its sandbox every denied path in one argument, and macOS holds a whole command line to
//! 1 MiB, so rules past that leave the chat unable to run any command.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::super::grant::Grants;
use super::super::{
    Access, At, Class, Decided, Denial, Form, Level, Machine, Reach, Words, claude, decide,
};
use super::{armed_with, compiled_at, glob_regex, holds, listed, machine, ruled, settings_in};
use crate::harness::Harness;
use crate::hoststart::read_here_in;

/// A project's folder of the spool and a chat's own in it, named as purlis names them.
const PROJECT: &str = "697f8e155389dc0f";
const OWN: &str = "002132051107251949758478187412345678901.822126afb01aea423923869abcbf4f5f";

/// Names in the spool, below it, that are not the chat's own folder nor above it.
fn others() -> Vec<String> {
    let another = "002132051107251949758478187412345678902.822126afb01aea423923869abcbf4f5f";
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

/// In a home on this Mac, with every spelling of its path written, a folder adds at most 64 KB,
/// whatever it is named: a letter costs a glob four characters, so the longest name holds one wherever
/// it may. It added about 228 KB, and the merge queue's macOS run could start no command at all.
#[test]
fn a_read_here_folder_adds_at_most_64_kb_to_a_chats_rules() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let before = compiled();
    let longest = super::super::longest_reads_here(&spool);
    let named = longest.file_name().expect("its name").len();
    assert_eq!(named, OWN.len(), "as long as a chat's folder is named");
    for folder in [spool.join(PROJECT).join(OWN), longest] {
        let after = before.spooling_reads_here(Some(&folder));
        let added = text_of(&after) - text_of(&before);
        assert!(added <= 64 * 1024, "{}: {added} bytes", folder.display());
    }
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

/// A path denied inside the chat's own folder stays denied to its Edit tool, with what is below it, in
/// whichever case the denial spells it: its rule was left out for the whole spool's, which the folder
/// takes out (#11065). The rest of the folder opens.
#[test]
fn a_path_denied_inside_the_chats_own_folder_stays_denied_to_its_edit_tool() {
    let root = tempfile::tempdir().expect("a project");
    let home = machine().home.expect("a home");
    let spool = read_here_in(&home.join("Library/Application Support"));
    let own = spool.join(PROJECT).join(OWN);
    let capitals = PathBuf::from(own.join("shouted").display().to_string().to_uppercase());
    let mut compiled = compiled_at(root.path(), None, &Grants::default());
    for path in [own.join("held"), capitals] {
        compiled.denied.paths.push(Denial {
            class: Class::LaterCode,
            path,
            access: Access::Write,
            named: None,
            reach: Reach::AndBelow,
            any_case: true,
        });
    }
    let before = claude::settings(&compiled).expect("compiles");
    let after = before.spooling_reads_here(Some(&own));
    for (settings, opens) in [(&before, false), (&after, true)] {
        let read: Vec<_> = ruled(settings, "Edit")
            .iter()
            .map(|glob| glob_regex(glob))
            .collect();
        for held in ["held", "held/below", "shouted", "shouted/below"] {
            assert!(
                holds(&read, &own.join(held)),
                "{held} is open, with a folder of its own: {opens}"
            );
        }
        for free in ["held-beside", "00000000000000000001.json"] {
            assert_eq!(!holds(&read, &own.join(free)), opens, "{free}");
        }
    }
}

/// Whatever printable character a name first differs from the chat's own in, and wherever it does,
/// a rule refuses it: a chat's folder is named in characters a glob's class can leave out alone.
#[test]
fn a_name_that_differs_in_any_printable_character_is_refused_wherever_it_differs() {
    let key = crate::skillspan::PromptSalt::of_key(&"7a".repeat(32)).expect("a key");
    let name = crate::secrets::readherespool::folder_name("01MAF3RGVMYR6TDJ5YJKMAM9QZ", &key)
        .expect("a name");
    let project =
        read_here_in(Path::new("/Users/someone/Library/Application Support")).join(PROJECT);
    let before = compiled();
    let after = before.spooling_reads_here(Some(&project.join(&name)));
    let had: std::collections::HashSet<String> = ruled(&before, "Edit").into_iter().collect();
    let added: Vec<String> = ruled(&after, "Edit")
        .into_iter()
        .filter(|glob| !had.contains(glob))
        .collect();
    let written = listed(&after, "denyWrite");
    assert!(
        added.iter().all(|glob| written.contains(glob)),
        "both lists"
    );

    let read: Vec<_> = added.iter().map(|glob| glob_regex(glob)).collect();
    let mut open = Vec::new();
    for at in 0..=name.len() {
        for c in (' '..='~').filter(|c| *c != '/') {
            if name[at..].starts_with(|own: char| own.eq_ignore_ascii_case(&c)) {
                continue;
            }
            let other = format!("{}{c}", &name[..at]);
            // Not names of their own: the folder itself, and the one above it.
            if other == "." {
                continue;
            }
            let path = project.join(&other).display().to_string();
            if !read.iter().any(|glob| glob.is_match(&path)) {
                open.push(other);
            }
        }
    }
    assert!(open.is_empty(), "beside {name}: {open:?}");
}

/// `glob` as the regex macOS holds a command to, once Claude Code has turned it into one. Its profile
/// compiler, asked on macOS 26, reads a class by bytes and writes the regex in lower case, **the ends of a
/// range too**: it turns a range that comes out backwards round, so `C-a` is `a-c`, which holds a `b`.
fn folded_regex(glob: &str) -> regex::bytes::Regex {
    let bytes = glob.to_ascii_lowercase().into_bytes();
    let mut regex = String::from("(?s-u)^");
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        if rest.starts_with(b"/**/") {
            regex.push_str("/(.*/)?");
            at += 4;
        } else if rest[0] == b'*' {
            regex.push_str("[^/]*");
            at += 1;
        } else if rest[0] == b'[' {
            let closes = rest.iter().position(|b| *b == b']').expect("it closes");
            // Claude Code's backslash before a dot is one more character of the class.
            regex.push_str(if rest[..closes].contains(&b'.') {
                r"[\\"
            } else {
                "["
            });
            let mut class = &rest[1..closes];
            while let Some(&first) = class.first() {
                let ranged = class.len() > 2 && class[1] == b'-';
                let last = if ranged { class[2] } else { first };
                class = &class[if ranged { 3 } else { 1 }..];
                let (low, high) = (first.min(last), first.max(last));
                regex.push_str(&format!(r"\x{low:02x}-\x{high:02x}"));
            }
            regex.push(']');
            at += closes + 1;
        } else {
            regex.push_str(&format!(r"\x{:02x}", rest[0]));
            at += 1;
        }
    }
    regex.push_str("(/.*)?$");
    regex::bytes::Regex::new(&regex).expect("a regex")
}

/// As macOS reads the globs, none matches the chat's own folder, whichever hex digits name it and the
/// project's, and every name beside it is matched still. Eighteen of them shut it, one for each letter
/// in its name, and the merge queue's macOS run could write no line.
#[test]
fn no_glob_shuts_the_chats_own_folder_as_macos_folds_a_class() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let before = compiled();
    let had = listed(&before, "denyWrite");
    for (project_name, own_name) in [
        (PROJECT, OWN),
        (
            "0123456789abcdef",
            "002132051107251949758478187412345678901.0123456789abcdeffedcba9876543210",
        ),
    ] {
        let project = spool.join(project_name);
        let after = before.spooling_reads_here(Some(&project.join(own_name)));
        let globs: Vec<String> = listed(&after, "denyWrite")
            .into_iter()
            .filter(|glob| !had.contains(glob) && glob.contains('['))
            .collect();
        assert!(globs.len() > own_name.len(), "{} globs", globs.len());
        let read: Vec<_> = globs.iter().map(|glob| folded_regex(glob)).collect();
        let folded = |path: &Path| path.display().to_string().to_ascii_lowercase();
        let line = folded(&project.join(own_name).join("00000000000000000001.json"));
        let shutting: Vec<&String> = read
            .iter()
            .zip(&globs)
            .filter(|(regex, _)| regex.is_match(line.as_bytes()))
            .map(|(_, glob)| glob)
            .collect();
        assert!(
            shutting.is_empty(),
            "{own_name} is shut by {}: {shutting:?}",
            shutting.len()
        );

        let mut open = Vec::new();
        for (dir, name) in [(&spool, project_name), (&project, own_name)] {
            let mut beside = vec!["\u{e9}".to_owned(), "\u{1f600}".to_owned()];
            for at in 0..=name.len() {
                let head = &name[..at];
                if at > 0 && at < name.len() {
                    beside.push(head.to_owned());
                }
                beside.extend(
                    (' '..='~')
                        .filter(|c| *c != '/')
                        .filter(|c| {
                            !name[at..].starts_with(|own: char| own.eq_ignore_ascii_case(c))
                        })
                        .map(|c| format!("{head}{c}"))
                        .filter(|other| other != "."),
                );
            }
            beside.retain(|other| {
                let path = folded(&dir.join(other));
                !read.iter().any(|regex| regex.is_match(path.as_bytes()))
            });
            open.extend(beside);
        }
        assert!(open.is_empty(), "beside {own_name}: {open:?}");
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

/// A line that gains nothing but a read-here folder, no socket, port or cache, carries its narrowed
/// rules too: the chat is told of no folder its rules shut.
#[test]
fn a_line_that_gains_only_a_read_here_folder_carries_its_narrowed_rules() {
    let home = machine().home.expect("a home");
    let spool = read_here_in(&home.join("Library/Application Support"));
    let own = spool.join(PROJECT).join(OWN);
    let compiled = compiled();
    let line = crate::harness::claude::reporting_on(
        armed_with(&compiled),
        &compiled,
        None,
        None,
        None,
        Some(&own),
    )
    .expect("a line");
    let whole = serde_json::json!(format!("Edit(/{})", spool.display()));
    let deny = settings_in(&line)["permissions"]["deny"].clone();
    let deny = deny.as_array().expect("a list");
    assert!(!deny.contains(&whole), "the whole spool is still shut");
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
/// starting: its line names no folder and leaves the whole spool denied. The deny rules its settings
/// carry after purlis's own, the project's and the persona's, count too. Binds the chat's ports.
#[test]
fn a_chat_whose_rules_would_be_too_long_is_given_no_read_here_folder() {
    for (padding, after, given) in [(768 * 1024, 0, false), (0, 768 * 1024, false), (0, 0, true)] {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("resolved");
        let (applied, root, home) = a_chat_with(padding, &base);
        let spool = read_here_in(&home.join("Library/Application Support"));
        let own = spool.join(PROJECT).join(OWN);
        let form = applied.form_in(Some(&root));
        let Form::ClaudeCode(settings) = form else {
            panic!("compiled for Claude Code");
        };
        let mut armed = armed_with(&settings);
        let mut blob = settings_in(&armed);
        let rule = serde_json::json!(format!("Read(//{})", "y".repeat(92)));
        blob["permissions"]["deny"]
            .as_array_mut()
            .expect("a list")
            .extend(std::iter::repeat_n(rule, after / 100));
        armed[1] = blob.to_string();
        let confinement = applied.confine().expect("started").expect("a proxy");
        let line = applied
            .line(
                Words {
                    program: "claude".to_owned(),
                    command: Vec::new(),
                    armed: armed.clone(),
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
        assert_eq!(
            named, given,
            "{padding} and {after} bytes more: its folder is named"
        );
        let whole = format!("Edit(/{})", spool.display());
        assert_eq!(
            line.args.iter().any(|word| word.contains(&whole)),
            !given,
            "{padding} and {after} bytes more: the whole spool is shut"
        );
        // Asked as the chat starts, before the folder is made.
        assert_eq!(
            applied.keeps_reads_here(Some(&spool), Some(&root), &armed, None),
            given,
            "{padding} and {after} bytes more"
        );
    }
}

/// Every path Claude Code hands its sandbox to deny, each once: the sandbox's own two lists, and the
/// Read and Edit rules, which it holds a command to as well.
fn denied_paths(settings: &claude::Settings) -> BTreeSet<String> {
    let mut paths: BTreeSet<String> = ["denyRead", "denyWrite"]
        .iter()
        .flat_map(|key| listed(settings, key))
        .collect();
    for tool in ["Read(", "Edit("] {
        let rules = settings
            .deny
            .iter()
            .filter_map(|rule| rule.strip_prefix(tool));
        // `//` before a path from the root, and none before one read against the chat's folder.
        paths.extend(
            rules
                .filter_map(|rule| rule.strip_suffix(')'))
                .map(|rule| rule.strip_prefix('/').unwrap_or(rule).to_owned()),
        );
    }
    paths
}

/// Whether `rule` is one for a spelling past ASCII: it has such a character, and is not a glob for the
/// names beside a read-here folder, whose class of them ends on U+FFFF.
fn is_past_ascii(rule: &str) -> bool {
    !rule.is_ascii() && !rule.contains('\u{ffff}')
}

/// `rule` with each character past ASCII that a disk takes for plain letters read as those letters, as
/// macOS's sandbox read `ſ` in the merge queue's run of 2026-12-28.
fn read_as_plain_letters(rule: &str) -> String {
    rule.chars()
        .map(|c| {
            let plain = crate::casefold::folded(c.encode_utf8(&mut [0; 4]));
            if !c.is_ascii() && plain.is_ascii() {
                plain
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// The most paths, and bytes of rules, a chat may come to in the test below.
const MOST_PATHS: usize = 2400;
const MOST_TEXT: usize = 480 * 1024;
/// The most of them that may be for a spelling past ASCII, in rules and in bytes.
const MOST_PAST_ASCII: usize = 100;
const MOST_PAST_ASCII_TEXT: usize = 8 * 1024;

/// #10736: what a chat's rules come to with a read-here folder, at the floor, where they are the most.
/// Claude Code writes several lines for each path into the one argument macOS holds to 1 MiB, so the
/// paths count as well as their text: with 5,026 of them, 873 KB in its four lists, the merge queue's
/// macOS run could start no command.
#[test]
fn a_chats_rules_stay_inside_what_macos_starts_a_command_with() {
    let dir = tempfile::tempdir().expect("a folder");
    let base = dir.path().canonicalize().expect("resolved");
    let (applied, root, home) = a_chat_with(0, &base);
    let Form::ClaudeCode(settings) = applied.form_in(Some(&root)) else {
        panic!("compiled for Claude Code");
    };
    let spool = read_here_in(&home.join("Library/Application Support"));
    let whole = settings.spooling_reads_here(Some(&spool.join(PROJECT).join(OWN)));
    let (paths, bytes) = (denied_paths(&whole).len(), whole.rule_text());
    let past: Vec<String> = whole
        .deny
        .iter()
        .cloned()
        .chain(listed(&whole, "denyRead"))
        .chain(listed(&whole, "denyWrite"))
        .filter(|rule| is_past_ascii(rule))
        .collect();
    let added: usize = past.iter().map(String::len).sum();
    assert!(paths <= MOST_PATHS, "{paths} paths");
    assert!(bytes <= MOST_TEXT, "{bytes} bytes");
    assert!(!past.is_empty(), "none is written");
    assert!(
        past.len() <= MOST_PAST_ASCII && added <= MOST_PAST_ASCII_TEXT,
        "past ASCII: {} rules, {added} bytes",
        past.len()
    );
}

/// #10736: whichever way a matcher reads a character past ASCII, no rule written for one shuts what a
/// chat works in: its own read-here folder, at either level, or a folder that only shares a name with
/// one on the way to a held file. `/**/purliſ` did, and macOS read it as `/**/purlis`.
#[test]
fn no_rule_for_a_spelling_past_ascii_shuts_a_chats_own_folders() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let own = spool.join(PROJECT).join(OWN);
    let root = tempfile::tempdir().expect("a project");
    for level in [Level::Full, Level::Floor] {
        let compiled = super::super::Compiled {
            level,
            ..compiled_at(root.path(), None, &Grants::default())
        };
        let after = claude::settings(&compiled)
            .expect("compiles")
            .spooling_reads_here(Some(&own));
        // A rule with no `/` first is read against the chat's folder, so it holds nothing outside it.
        let globs: Vec<String> = denied_paths(&after)
            .into_iter()
            .filter(|glob| is_past_ascii(glob) && glob.starts_with('/'))
            .collect();
        assert!(!globs.is_empty(), "{level:?}: none is written");
        let mut open = vec![
            own.clone(),
            own.join("00000000000000000001.json"),
            PathBuf::from("/Users/someone/work/purlis/checkout/tools/seatbelt-case.sh"),
            PathBuf::from("/Users/someone/work/workspaces/notes.md"),
            PathBuf::from("/Users/someone/work/config/settings.json"),
        ];
        if level == Level::Full {
            // Written there: another project's state folder and manifest, and a repository's hooks.
            for name in [".purlis/planted", "purlis.toml", ".git/hooks/pre-commit"] {
                open.push(Path::new("/tmp/one").join(name));
            }
        }
        for glob in globs {
            for read in [glob.clone(), read_as_plain_letters(&glob)] {
                let regex = glob_regex(&read);
                for path in &open {
                    let path = path.display().to_string();
                    assert!(!regex.is_match(&path), "{level:?}: {glob} shuts {path}");
                }
            }
        }
    }
}

/// #10736: each rule for a spelling past ASCII is a held name's own: read as plain letters, it is a rule
/// the chat has already, for the same tool and in the same folders.
#[test]
fn each_rule_for_a_spelling_past_ascii_is_a_plain_rule_the_chat_has() {
    let root = tempfile::tempdir().expect("a project");
    let plain = |rule: &str| claude::uncased(rule).to_ascii_lowercase();
    for level in [Level::Full, Level::Floor] {
        let compiled = super::super::Compiled {
            level,
            ..compiled_at(root.path(), None, &Grants::default())
        };
        let settings = claude::settings(&compiled).expect("compiles");
        let (past, others): (Vec<&String>, Vec<&String>) =
            settings.deny.iter().partition(|rule| is_past_ascii(rule));
        let others: BTreeSet<String> = others.into_iter().map(|rule| plain(rule)).collect();
        assert!(!past.is_empty(), "{level:?}: none is written");
        for rule in past {
            let read = plain(&read_as_plain_letters(rule));
            assert!(others.contains(&read), "{level:?}: {rule} reads as {read}");
        }
    }
}

/// What the app logs then: how long the rules would be, how long they may be, and what is lost.
#[test]
fn a_chat_with_no_room_for_a_read_here_folder_is_logged_in_plain_words() {
    assert_eq!(
        super::super::no_room_for_reads_here("01MAF3RGVMYR6TDJ5YJKMAM9QW", 800 * 1024 + 1),
        "purlis: chat 01MAF3RGVMYR6TDJ5YJKMAM9QW has no read-here folder, because its sandbox's rules \
         would be 801 KB with one and its commands may not start past 768 KB; a vault read it makes in \
         its own process while no app listens leaves no line. Said once for this project while purlis \
         runs"
    );
}

/// It is logged once for a project, whatever number of its chats start, and for each project.
#[test]
fn a_projects_chats_with_no_room_for_the_folder_are_logged_once() {
    let one = tempfile::tempdir().expect("a project");
    let two = tempfile::tempdir().expect("another");
    let new = |root: &Path| super::super::no_room_is_new_for(root);
    assert!(new(one.path()) && !new(one.path()));
    assert!(new(two.path()) && !new(two.path()));
}
