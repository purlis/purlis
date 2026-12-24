// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What a read-here folder adds to a Claude Code chat's rules (#9961): how much text, under which
//! spellings of the spool's path, and that the line the chat starts with carries them. Claude Code
//! hands its sandbox every denied path in one argument, and macOS holds a whole command line to
//! 1 MiB, so rules past that leave the chat unable to run any command.

use std::path::{Path, PathBuf};

use super::super::grant::Grants;
use super::super::{At, Compiled, Decided, Form, Level, Machine, Words, claude, decide};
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
/// it may. It added about 228 KB, and the merge queue's macOS run could start no command at all. At the
/// floor, whose one entry becomes the names beside the way to the spool (#10395), at most 80 KB.
#[test]
fn a_read_here_folder_adds_at_most_64_kb_to_a_chats_rules_and_80_at_the_floor() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let longest = super::super::longest_reads_here(&spool);
    let named = longest.file_name().expect("its name").len();
    assert_eq!(named, OWN.len(), "as long as a chat's folder is named");
    for (before, most) in [(compiled(), 64 * 1024), (at_the_floor(), 80 * 1024)] {
        for folder in [spool.join(PROJECT).join(OWN), longest.clone()] {
            let after = before.spooling_reads_here(Some(&folder));
            let added = text_of(&after) - text_of(&before);
            assert!(added <= most, "{}: {added} bytes", folder.display());
        }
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

/// The floor's settings, which write every folder but what they deny.
fn at_the_floor() -> claude::Settings {
    let root = tempfile::tempdir().expect("a project");
    let compiled = Compiled {
        level: Level::Floor,
        ..compiled_at(root.path(), None, &Grants::default())
    };
    claude::settings(&compiled).expect("compiles")
}

/// The entries of `allowWrite` in `settings`, as macOS reads each: a path holds what is below it, and
/// so does a glob. None for the floor's one entry for every folder.
fn writes(settings: &claude::Settings) -> Vec<Option<regex::bytes::Regex>> {
    listed(settings, "allowWrite")
        .iter()
        .map(|entry| (entry != "/").then(|| folded_regex(entry)))
        .collect()
}

/// Whether one of `writes` lets a command write `path` itself, its mode and flags among what that is.
fn lets_write(writes: &[Option<regex::bytes::Regex>], path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    writes.iter().any(|entry| {
        entry
            .as_ref()
            .is_none_or(|regex| regex.is_match(path.as_bytes()))
    })
}

/// #10395: at the floor a chat's commands change neither the mode nor the flags of the spool, of the
/// project's folder in it, or of a folder above them, as at the full sandbox: no entry lets them write
/// one. A deny can't say so, since a glob holds what is below it, the chat's own folder with it.
#[test]
fn at_the_floor_the_spool_and_the_projects_folder_are_not_written_themselves() {
    for home in [
        "/Users/someone",
        "/Users/some_one-x.y",
        "/Users/a b+c@d",
        "/Users/Library",
    ] {
        let written = format!("{home}/Library/Application Support");
        let spool = read_here_in(Path::new(&written));
        let own = spool.join(PROJECT).join(OWN);
        let after = writes(&at_the_floor().spooling_reads_here(Some(&own)));
        for spelling in ["", "/System/Volumes/Data"] {
            let project = format!("{spelling}{}/{PROJECT}", spool.display());
            let open: Vec<&str> = Path::new(&project)
                .ancestors()
                .filter_map(Path::to_str)
                .filter(|path| lets_write(&after, path))
                .collect();
            assert!(open.is_empty(), "{home}: written themselves: {open:?}");
        }
        for path in [own.clone(), own.join("00000000000000000001.json")] {
            let path = path.display().to_string();
            assert!(lets_write(&after, &path), "{path} is shut");
        }
    }
}

/// #10395: and every other path stays the floor's to write: beside each folder on the way to the spool,
/// whatever letter or digit a name first differs from it in, and everywhere else.
#[test]
fn at_the_floor_every_path_beside_the_way_to_the_spool_is_still_written() {
    let home = "/Users/some_one-x.y";
    let spool = read_here_in(Path::new(&format!("{home}/Library/Application Support")));
    let after = writes(&at_the_floor().spooling_reads_here(Some(&spool.join(PROJECT).join(OWN))));
    let mut shut: Vec<String> = [
        "/private/tmp/x",
        "/tmp",
        "/dev/null",
        "/Volumes/usb/x",
        "/Users/Shared/x",
        "/System/Volumes/Data/private/x",
    ]
    .map(str::to_owned)
    .into_iter()
    .chain(
        [
            ".zshrc",
            "\u{e9}",
            "\u{1f600}/x",
            "Icon\r",
            "Lib",
            "Library2",
            "Library/Caches/x",
            "Library/Application",
            "Library/Application Support/other/x",
            "Library/Application Support/dev.purlis",
            "Library/Application Support/dev.purlis.app/logs/x",
            "Library/Application Support/dev.purlis.app/read-here2",
        ]
        .map(|name| format!("{home}/{name}")),
    )
    .filter(|path| !lets_write(&after, path))
    .collect();
    let mut dir = String::new();
    for name in spool.display().to_string().split('/').skip(1) {
        for at in 0..=name.len() {
            for c in ('0'..='9').chain('a'..='z').chain([' ', '.', '_', '-']) {
                let other = format!("{}{c}", &name[..at]);
                let its_own = name[at..].starts_with(|own: char| own.eq_ignore_ascii_case(&c));
                if its_own || other == "." {
                    continue;
                }
                let path = format!("{dir}/{other}");
                if !lets_write(&after, &path) {
                    shut.push(path);
                }
            }
        }
        dir = format!("{dir}/{name}");
    }
    assert!(shut.is_empty(), "{}: {shut:?}", shut.len());
}

/// #10395: a home whose name a glob could not leave out keeps the floor's one entry: every folder is
/// written, and the app puts the two back where it finds them changed.
#[test]
fn at_the_floor_a_way_no_glob_can_leave_out_keeps_every_folder_written() {
    for home in ["/Users/jos\u{e9}", "/Users/a[b]"] {
        let spool = read_here_in(Path::new(&format!("{home}/Library/Application Support")));
        let own = spool.join(PROJECT).join(OWN);
        let after = at_the_floor().spooling_reads_here(Some(&own));
        assert!(
            listed(&after, "allowWrite").contains(&"/".to_owned()),
            "{home}"
        );
    }
}

/// #10395: the full sandbox, which writes no such folder already, gains its own folder and no glob.
#[test]
fn at_the_full_sandbox_only_the_chats_own_folder_is_added_to_what_it_writes() {
    let spool = read_here_in(Path::new("/Users/someone/Library/Application Support"));
    let own = spool.join(PROJECT).join(OWN);
    let before = compiled();
    let had = listed(&before, "allowWrite");
    let gained: Vec<String> = listed(&before.spooling_reads_here(Some(&own)), "allowWrite")
        .into_iter()
        .filter(|entry| !had.contains(entry))
        .collect();
    assert!(
        !gained.is_empty() && gained.iter().all(|entry| entry.ends_with(OWN)),
        "{gained:?}"
    );
}
