// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether only the person and the system can change a program purlis runs with the person's
//! sign-in** (#11088): `kubectl`, and each program a kubeconfig signs in with. Asked before the
//! first run that reaches a cluster, and again before a link ([`crate::clusterpool::Kubectl`]).
//! The kubeconfig itself is judged the same way ([`trusted_to_read`]), since it names what is run.
//!
//! **Every place on the way is judged**: each link followed, the real file, and every folder from
//! `/` down to each, since whoever can write one of them chooses what runs.
//!
//! - Its owner is root or the person.
//! - Nobody else can write it. On macOS the `admin` group may, whoever its members are: they can
//!   become root there, and Homebrew's folders are theirs. Any other group's write is refused, and
//!   so is an access list that lets someone else write. On Linux every group's is refused, and an
//!   access list shows there as the group's own bits.
//!
//! A refusal names the exact place and the command that puts it right. A program that is missing
//! is no refusal: nothing runs, and whoever runs it says so.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};

/// macOS's `admin` group.
const ADMIN: u32 = 80;

/// The most links one program is reached through, as a system follows them.
const MOST_LINKS: usize = 40;

/// The rights of a macOS access list that let someone change a file or what a folder holds.
const WRITES: [&str; 10] = [
    "write",
    "append",
    "add_file",
    "add_subdirectory",
    "delete",
    "delete_child",
    "writeattr",
    "writeextattr",
    "writesecurity",
    "chown",
];

/// What a place is, no link followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Link,
    Folder,
    File,
    Other,
}

/// One place on the way to a program, no link followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    kind: Kind,
    uid: u32,
    gid: u32,
    mode: u32,
}

/// The disk, as [`judge`] asks it: this machine's ([`OnDisk`]), or a test's layout.
trait Look {
    fn seen(&self, place: &Path) -> io::Result<Seen>;
    fn target(&self, link: &Path) -> io::Result<PathBuf>;
    /// What `/bin/ls -lde` prints of `places`, in their order.
    fn lists(&self, places: &[PathBuf]) -> io::Result<String>;
    /// The person's own name, as an access list names them.
    fn me(&self) -> io::Result<String>;
}

/// What is trusted on this system.
#[derive(Debug, Clone, Copy)]
struct Rules<'a> {
    /// The person's user id.
    me: u32,
    macos: bool,
    /// The temporary folder a test's stand-in is in: it and the folders above it aren't judged,
    /// since on Linux everyone shares it.
    stand_in: Option<&'a Path>,
    to: To,
}

/// What purlis does with the file judged, as a refusal says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum To {
    Run,
    /// A kubeconfig: read, and it names what is run.
    Read,
}

impl To {
    fn word(self) -> &'static str {
        match self {
            To::Run => "run",
            To::Read => "read",
        }
    }

    /// `purlis runs <file> with your sign-in`, or `purlis reads <file>`.
    fn does(self, file: &Path) -> String {
        match self {
            To::Run => format!("purlis runs {} with your sign-in", file.display()),
            To::Read => format!("purlis reads {}", file.display()),
        }
    }
}

/// **Refuses unless only the person and the system can change each of `programs`**, with a
/// sentence naming the place and what puts it right.
pub fn trusted(programs: &[&Path]) -> Result<(), String> {
    judged_but_for(programs, None, To::Run)
}

/// **Refuses unless only the person and the system can change `file`**, one purlis reads that
/// names a program to run, and every folder on the way to it, judged as a program is.
pub fn trusted_to_read(file: &Path) -> Result<(), String> {
    judged_but_for(&[file], None, To::Read)
}

/// [`trusted_to_read`], for a test's own file, as [`trusted_in_a_test`].
#[cfg(any(test, feature = "test-support"))]
pub fn trusted_to_read_in_a_test(file: &Path) -> Result<(), String> {
    judged_but_for(
        &[file],
        std::env::temp_dir().canonicalize().ok().as_deref(),
        To::Read,
    )
}

/// [`trusted`], for a test's own programs: the temporary folder they are in isn't judged. Only a
/// test build has it, so no build that ships leaves a folder out.
#[cfg(any(test, feature = "test-support"))]
pub fn trusted_in_a_test(programs: &[&Path]) -> Result<(), String> {
    judged_but_for(
        programs,
        std::env::temp_dir().canonicalize().ok().as_deref(),
        To::Run,
    )
}

fn judged_but_for(programs: &[&Path], stand_in: Option<&Path>, to: To) -> Result<(), String> {
    judge(
        programs,
        &OnDisk,
        Rules {
            me: purlis_same_user::Uid::effective().as_raw(),
            macos: cfg!(target_os = "macos"),
            stand_in,
            to,
        },
    )
}

fn judge(programs: &[&Path], look: &dyn Look, rules: Rules<'_>) -> Result<(), String> {
    for program in programs {
        let mut places = Vec::new();
        match walk(program, look, rules, &mut places) {
            Ok(()) => {}
            Err(Stopped::Refused(why)) => return Err(why),
            Err(Stopped::Unread(place, why)) if why.kind() == io::ErrorKind::NotFound => {
                tracing::debug!("purlis: {} isn't there", place.display());
                continue;
            }
            Err(Stopped::Unread(place, why)) => {
                return Err(unread(program, &place, &why, rules.to));
            }
        }
        if rules.macos {
            lists_let_nobody_else_write(program, &places, look, rules)?;
        }
    }
    Ok(())
}

/// Why a walk to a program ended early.
enum Stopped {
    Refused(String),
    Unread(PathBuf, io::Error),
}

/// **From `/` to `program`'s real file, a part at a time**, each link followed where it is met,
/// so every folder a link leads through is judged too. Each place is kept in `places`.
fn walk(
    program: &Path,
    look: &dyn Look,
    rules: Rules<'_>,
    places: &mut Vec<(PathBuf, Seen)>,
) -> Result<(), Stopped> {
    if !program.is_absolute() {
        return Err(Stopped::Refused(format!(
            "purlis doesn't {} {}: it isn't named by its whole path.",
            rules.to.word(),
            program.display()
        )));
    }
    let mut visit = |place: &Path| {
        let seen = look
            .seen(place)
            .map_err(|why| Stopped::Unread(place.to_path_buf(), why))?;
        if !places.iter().any(|(one, _)| one == place) {
            judge_place(program, place, seen, rules).map_err(Stopped::Refused)?;
            places.push((place.to_path_buf(), seen));
        }
        Ok(seen)
    };
    let mut at = PathBuf::from("/");
    visit(&at)?;
    let mut left = parts(program);
    let mut links = 0;
    while let Some(part) = left.pop() {
        if part == OsStr::new("..") {
            at.pop();
            continue;
        }
        let place = at.join(&part);
        match visit(&place)?.kind {
            Kind::Folder => at = place,
            Kind::File if left.is_empty() => return Ok(()),
            Kind::Link => {
                links += 1;
                if links > MOST_LINKS {
                    break;
                }
                let target = look
                    .target(&place)
                    .map_err(|why| Stopped::Unread(place.clone(), why))?;
                if target.is_absolute() {
                    at = PathBuf::from("/");
                }
                left.extend(parts(&target));
            }
            Kind::File | Kind::Other => break,
        }
    }
    Err(Stopped::Refused(format!(
        "purlis doesn't {} {}: it doesn't lead to a file.",
        rules.to.word(),
        program.display()
    )))
}

/// `path`'s parts below `/`, the last first, so the next to follow is popped.
fn parts(path: &Path) -> Vec<OsString> {
    path.components()
        .rev()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_owned()),
            Component::ParentDir => Some(OsString::from("..")),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => None,
        })
        .collect()
}

/// Whether `place` is, or is above, the folder a test's stand-in is in.
fn exempt(place: &Path, rules: Rules<'_>) -> bool {
    rules
        .stand_in
        .is_some_and(|shared| shared.starts_with(place))
}

fn judge_place(program: &Path, place: &Path, seen: Seen, rules: Rules<'_>) -> Result<(), String> {
    if exempt(place, rules) {
        return Ok(());
    }
    if seen.uid != 0 && seen.uid != rules.me {
        let link = if seen.kind == Kind::Link { "-h " } else { "" };
        return Err(refused(
            program,
            place,
            "belongs to someone else on this machine",
            &format!("sudo chown {link}root {}", quoted(place)),
            rules.to,
        ));
    }
    // A link's own bits let nobody do anything: whoever can write its folder can replace it.
    if seen.kind == Kind::Link {
        return Ok(());
    }
    let everyone = seen.mode & 0o002 != 0;
    // A folder made to be shared, as `/tmp` is: it stays as it is, and the program moves.
    if everyone && seen.kind == Kind::Folder && seen.mode & 0o1000 != 0 {
        return Err(format!(
            "{} only when nobody else can change it, and {} is a folder everyone on this machine \
             shares. {} it in a folder that only you or the system can write, then check again.",
            rules.to.does(program),
            place.display(),
            match rules.to {
                To::Run => "Install",
                To::Read => "Keep",
            },
        ));
    }
    let group = seen.mode & 0o020 != 0 && !(rules.macos && seen.gid == ADMIN);
    let (what, bits) = match (group, everyone) {
        (false, false) => return Ok(()),
        (true, false) => ("can be written by its group", "g-w"),
        (false, true) => ("can be written by everyone on this machine", "o-w"),
        (true, true) => ("can be written by everyone on this machine", "go-w"),
    };
    let sudo = if seen.uid == rules.me { "" } else { "sudo " };
    Err(refused(
        program,
        place,
        what,
        &format!("{sudo}chmod {bits} {}", quoted(place)),
        rules.to,
    ))
}

/// Refuses where a macOS access list lets someone other than root, the person or the `admin`
/// group write one of `places`. An entry that denies is passed over: it takes rights away.
fn lists_let_nobody_else_write(
    program: &Path,
    places: &[(PathBuf, Seen)],
    look: &dyn Look,
    rules: Rules<'_>,
) -> Result<(), String> {
    let judged: Vec<(&PathBuf, &Seen)> = places
        .iter()
        .filter(|(place, _)| !exempt(place, rules))
        .map(|(place, seen)| (place, seen))
        .collect();
    let named: Vec<PathBuf> = judged.iter().map(|(place, _)| (*place).clone()).collect();
    let Some(last) = named.last() else {
        return Ok(());
    };
    // A name that spans lines can't be told apart from an entry of a list.
    if let Some(odd) = named
        .iter()
        .find(|place| place.to_string_lossy().chars().any(char::is_control))
    {
        return Err(format!(
            "purlis doesn't {} {}: the name of {} has a character that can't be shown.",
            rules.to.word(),
            crate::shown::short(&program.to_string_lossy()),
            crate::shown::short(&odd.to_string_lossy()),
        ));
    }
    let printed = look
        .lists(&named)
        .map_err(|why| unread(program, last, &why, rules.to))?;
    let mut at = None;
    let mut seen_of = 0;
    let mut mine = None;
    for line in printed.lines() {
        let Some(entry) = entry_of(line) else {
            at = judged.get(seen_of);
            seen_of += 1;
            // Each line has to be the place asked about, or nothing below it is known to be its.
            if !at.is_some_and(|(place, _)| line.contains(&*place.to_string_lossy())) {
                return Err(unread(program, last, &unlisted(), rules.to));
            }
            continue;
        };
        let Some(who) = lets_write(entry) else {
            continue;
        };
        if who == "user:root" || who == "group:admin" {
            continue;
        }
        let mine = match &mine {
            Some(mine) => mine,
            None => {
                let name = look
                    .me()
                    .map_err(|why| unread(program, last, &why, rules.to))?;
                mine.insert(format!("user:{name}"))
            }
        };
        if who == mine {
            continue;
        }
        let Some((place, seen)) = at else {
            return Err(unread(program, last, &unlisted(), rules.to));
        };
        let sudo = if seen.uid == rules.me { "" } else { "sudo " };
        let link = if seen.kind == Kind::Link { "-h " } else { "" };
        return Err(refused(
            program,
            place,
            &format!("has an access list that lets {who} write it"),
            &format!("{sudo}chmod {link}-N {}", quoted(place)),
            rules.to,
        ));
    }
    if seen_of != judged.len() {
        return Err(unread(program, last, &unlisted(), rules.to));
    }
    Ok(())
}

fn unlisted() -> io::Error {
    io::Error::other("its access list wasn't shown")
}

/// An access list's entry, as `ls -e` prints one: a space, its number, a colon and what it says.
fn entry_of(line: &str) -> Option<&str> {
    let (number, entry) = line.strip_prefix(' ')?.trim_start().split_once(": ")?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then_some(entry)
}

/// Who an access list's entry lets write, where it lets them.
fn lets_write(entry: &str) -> Option<&str> {
    let (who, rights) = entry.rsplit_once(" allow ")?;
    rights
        .split(',')
        .any(|right| WRITES.contains(&right.trim()))
        .then(|| who.strip_suffix(" inherited").unwrap_or(who))
}

fn quoted(place: &Path) -> String {
    crate::shellseg::shell_quote(&place.to_string_lossy())
}

fn refused(program: &Path, place: &Path, what: &str, fix: &str, to: To) -> String {
    format!(
        "{} only when nobody else can change it, and {} {what}. Run this, then check again: {fix}",
        to.does(program),
        place.display(),
    )
}

fn unread(program: &Path, place: &Path, why: &io::Error, to: To) -> String {
    format!(
        "purlis doesn't {} {}: it couldn't read who can change {} ({why}).",
        to.word(),
        program.display(),
        place.display(),
    )
}

/// This machine's own disk.
struct OnDisk;

impl Look for OnDisk {
    fn seen(&self, place: &Path) -> io::Result<Seen> {
        use std::os::unix::fs::MetadataExt;
        let seen = std::fs::symlink_metadata(place)?;
        let kind = if seen.is_symlink() {
            Kind::Link
        } else if seen.is_dir() {
            Kind::Folder
        } else if seen.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        Ok(Seen {
            kind,
            uid: seen.uid(),
            gid: seen.gid(),
            mode: seen.mode(),
        })
    }

    fn target(&self, link: &Path) -> io::Result<PathBuf> {
        std::fs::read_link(link)
    }

    fn lists(&self, places: &[PathBuf]) -> io::Result<String> {
        // `-f` keeps the order given.
        said("/bin/ls", |command| command.arg("-ldef").args(places))
    }

    fn me(&self) -> io::Result<String> {
        said("/usr/bin/id", |command| command.arg("-un")).map(|name| name.trim().to_owned())
    }
}

/// What one of the system's own programs prints, run in an empty environment.
fn said(
    program: &str,
    with: impl FnOnce(&mut std::process::Command) -> &mut std::process::Command,
) -> io::Result<String> {
    let mut command = std::process::Command::new(program);
    with(command.env_clear());
    let ran = crate::forklock::output(&mut command)?;
    if !ran.status.success() {
        return Err(io::Error::other(format!("{program} failed")));
    }
    String::from_utf8(ran.stdout).map_err(io::Error::other)
}

#[cfg(test)]
mod tests;
