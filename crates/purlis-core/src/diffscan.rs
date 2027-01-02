// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The scan of an agent's commit before it is made (SQ-16): every line the commit ADDS, in any
//! repository a chat commits to, asked [`crate::secretshape::leaks`] — the same scanner a plane
//! save and a repo save use, with the rule a diff of code needs: vendor credential shapes and
//! personal data, and not the credential-assignment rule that refuses `password: String`.
//!
//! **What is read is the index being committed**, from inside git's own `pre-commit` hook
//! ([`crate::githooks`]), so `git commit -a` and `git commit <paths>` — which stage into a
//! temporary index git names in `GIT_INDEX_FILE` — are scanned as what they commit.
//!
//! **Only added lines.** A value already in the history, or one this commit removes, is not
//! something this commit publishes. A file whose bytes are binary has no lines and is not read;
//! **a text file git only shows as binary** — a `binary` or `-diff` attribute, a diff driver that
//! says `binary`, a lowered `core.bigFileThreshold` — is read as the text it is (SQ-7,
//! [`shown_as_binary`]), and so is text in UTF-16, which git shows as binary for its zero bytes.
//!
//! **Each line as written, and as it reads** (#1304): a string can spell a character as an
//! escape (`\u0041` is `A`), so each added line is also asked with its escapes decoded
//! ([`crate::secretshape::escaped_leaks`]) — no parse, so a file of any name and one that
//! would not parse are read alike. What is found that way is masked, fingerprinted and
//! allowlisted by the value it spells, so an entry names a value however it is spelled. One
//! value read both ways is named once, by the value it spells, unless the allowlist lets one
//! reading through and not the other; and lines that end in a backslash are read joined to the
//! next, as a TOML `"""` string reads them (#1315) — an added line with the unchanged lines it
//! joins or that join it too, read from git's context lines and, past them, from the file as
//! it would be published (#1346).
//!
//! **What is shown is masked** ([`crate::secretshape::masked`]): the kind, where it is, and a
//! short head of the value. Never the value.
//!
//! # What is let through (SQ-17)
//!
//! [`checked`] is [`staged`] filtered through the allowlist ([`crate::scanallow`]): charter's
//! own entries, and the repository's file as it is at `HEAD`. It also says whether the commit
//! changes that file, which a chat's commit may not.
//!
//! # Before a push (SQ-7)
//!
//! [`pushed`] is the same scan over what a push would send: every commit git's `pre-push`
//! names that the remote does not already have, each commit's added lines, filtered through the
//! same allowlist. It catches a commit that never passed a chat's `pre-commit`: one the operator
//! made in an unarmed terminal, or one `cherry-pick`, `rebase` or `am` made (ADR 0074, V26b).
//! It reads what a merge's own resolution adds, and each commit's and annotated tag's message
//! (SQ-7). A save's own push is scanned the same way before it pushes
//! ([`crate::planegit::push_head`]).

use std::path::Path;

use crate::scanallow::{self, Allowlist, Entry, Seen};
use crate::secretshape;
use crate::worktree::git;

/// One thing a staged commit would publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file, as git names it from the top of the work tree.
    pub path: String,
    /// The 1-based line in the new version of the file.
    pub line: usize,
    /// The rule that found it, by the id an allowlist entry names it with.
    pub rule: &'static str,
    /// What it looks like.
    pub kind: &'static str,
    /// The value, masked.
    pub masked: String,
    /// The value's fingerprint ([`scanallow::fingerprint`]), which an entry can name it by.
    pub fingerprint: String,
}

/// A staged commit, scanned and filtered through its allowlist.
#[derive(Debug, Clone, Default)]
pub struct Scan {
    /// What the commit is refused for.
    pub refused: Vec<Finding>,
    /// What an entry let through, and the entry.
    pub allowed: Vec<(Finding, Entry)>,
    /// Entries of the repository's allowlist that allow nothing, and why.
    pub problems: Vec<String>,
    /// Whether the commit changes the allowlist file itself, which only a commit made outside a
    /// chat may.
    pub changes_the_allowlist: bool,
    /// **Whether the commit stages a project file whose `[sandbox]`, `[chat_env]`, `[dispatch]`,
    /// `[policy]` or `[merge_lineage]` tables differ from that file in the working tree** (#1464,
    /// Q308a, #10506), wherever the project sits in the repository. A chat's `pre-commit` refuses it, as a brokered write is
    /// refused ([`crate::brokered::runs_under_differs`]). **A staged or working file that cannot
    /// be read, or one staged as anything but a regular file, is refused too.** Committing the
    /// file as it stands in the working tree is not this. Like every arm of the hooks, a guard
    /// against mistakes (ADR 0074).
    pub stages_what_a_chat_runs_under: bool,
}

/// [`staged`], filtered through charter's own entries and the repository's allowlist as it is at
/// `HEAD` — never the working tree's or the index's, so an entry written and not yet committed
/// allows nothing ([`crate::scanallow`]).
pub fn checked(repo: &Path) -> Result<Scan, String> {
    let found = staged_read(repo)?;
    let at_head = |args: &[&str]| git::run_in_hook(repo, args, git::READ).ok();
    let changed = at_head(&[
        "-c",
        "core.quotePath=false",
        "diff",
        "--cached",
        "--no-renames",
        "--name-only",
        "-z",
    ])
    .filter(|run| run.code == Some(0))
    .ok_or("git could not name the files the commit changes")?;
    let mut scan = through_the_allowlist(repo, found);
    let names = String::from_utf8_lossy(&changed.out);
    scan.changes_the_allowlist = names.split('\0').any(scanallow::is_the_file);
    scan.stages_what_a_chat_runs_under = names
        .split('\0')
        .filter(|name| is_a_project_file(name))
        .any(|name| staged_runs_under_differs(repo, name));
    Ok(scan)
}

/// Where a finding in the message of the commit being made is said to be.
pub const MESSAGE: &str = "the commit message";

/// What `message`, the message a commit in `repo` is about to be made with, holds that looks
/// like a credential, filtered through the allowlist as [`checked`] filters (#1133). A chat's
/// own `commit-msg` and a brokered commit ask it; the staged diff is [`checked`]'s.
///
/// **Credentials only**, as at push ([`in_message`]), and **the whole message**, comments
/// included, as git may store it. git cuts at its scissors line only under `commit -v` or
/// `--cleanup=scissors`; under `--cleanup=verbatim` or `whitespace` what is below it is
/// committed, and a hook cannot tell which ran. So below that line one thing only is let
/// through: a credential the repository already holds, at `HEAD` or in the index, in a file the
/// commit changes ([`held_by_the_change`]). That is what the diff `commit -v` puts there shows,
/// and the staged diff is [`checked`]'s; anything else below the line is read.
pub fn message_checked(repo: &Path, message: &str) -> Scan {
    let mut found = in_message(MESSAGE, message);
    if !found.found.is_empty()
        && let Some(cut) = scissors_line(message, || comment_mark(repo))
        && found.found.iter().any(|finding| finding.line > cut)
    {
        let held = held_by_the_change(repo);
        // A diff shows a key's lines with a mark in front, and maybe not all of them, so a key
        // there is one the repository holds when each run of material shown is one it holds.
        let shown: std::collections::HashSet<usize> = secretshape::private_keys(message)
            .iter()
            .filter(|key| {
                let mut runs = key.runs().peekable();
                runs.peek().is_some() && runs.all(|run| held.contains(&run))
            })
            .map(|key| *key.lines.start())
            .collect();
        found.drop_where(|finding| {
            finding.line > cut
                && (held.contains(&finding.fingerprint)
                    || (finding.rule == secretshape::PRIVATE_KEY && shown.contains(&finding.line)))
        });
    }
    through_the_allowlist(repo, found)
}

/// The number of `message`'s first scissors line, as [`in_message`] numbers lines: git's
/// comment mark, a space, and git's cut line. The mark is one character that is neither a
/// letter, a digit nor a space, as `core.commentChar=auto` picks one, or the mark `configured`
/// names, of however many characters (`core.commentString`). `configured` is asked only when a
/// line with another mark in front of the cut is met.
fn scissors_line(message: &str, configured: impl FnOnce() -> Option<String>) -> Option<usize> {
    const CUT: &str = " ------------------------ >8 ------------------------";
    let mark_set = std::cell::OnceCell::new();
    let mut configured = Some(configured);
    message
        .lines()
        .position(|line| {
            line.strip_suffix(CUT).is_some_and(|mark| {
                let mut chars = mark.chars();
                let one = chars
                    .next()
                    .is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace())
                    && chars.next().is_none();
                one || (!mark.is_empty()
                    && mark_set
                        .get_or_init(|| configured.take().and_then(|ask| ask()))
                        .as_deref()
                        == Some(mark))
            })
        })
        .map(|at| at + 1)
}

/// The comment mark git is set to in `repo` (`core.commentChar` or `core.commentString`,
/// whichever it reads last), or `None` when it is unset, `auto`, or git cannot say: then only
/// a one-character mark cuts, and what is below any other is read.
fn comment_mark(repo: &Path) -> Option<String> {
    let run = git::run_in_hook(
        repo,
        &[
            "config",
            "--get-regexp",
            "-z",
            r"^core\.comment(char|string)$",
        ],
        git::READ,
    )
    .ok()
    .filter(|run| run.code == Some(0))?;
    let out = String::from_utf8(run.out).ok()?;
    let last = out.split('\0').rfind(|entry| !entry.is_empty())?;
    let (_, value) = last.split_once('\n')?;
    (!value.is_empty() && value != "auto").then(|| value.to_owned())
}

/// The fingerprints of every credential in the files the commit being made in `repo` changes,
/// as `HEAD` has them and as the index has them: what the diff `commit -v` shows can hold. Empty
/// when git cannot say, so nothing is let through.
fn held_by_the_change(repo: &Path) -> std::collections::HashSet<String> {
    let mut held = std::collections::HashSet::new();
    let Some(changed) = git::run_in_hook(
        repo,
        &[
            "-c",
            "core.quotePath=false",
            "diff",
            "--cached",
            "--no-renames",
            "--name-only",
            "-z",
        ],
        git::READ,
    )
    .ok()
    .filter(|run| run.code == Some(0)) else {
        return held;
    };
    let names = String::from_utf8_lossy(&changed.out).into_owned();
    for name in names.split('\0').filter(|name| !name.is_empty()) {
        for commit in ["HEAD", ""] {
            let Ok(text) = new_text_in(repo, commit, name) else {
                continue;
            };
            // A file past the project save's limit is not read for what it holds: it lets
            // nothing through.
            if text.len() as u64 > PROBE_MOST {
                continue;
            }
            held.extend(
                secretshape::private_keys(&text)
                    .iter()
                    .flat_map(|key| key.runs().collect::<Vec<_>>()),
            );
            for line in text.lines() {
                held.extend(
                    on_line(line)
                        .into_iter()
                        .map(|(_, value, _)| scanallow::fingerprint(&value)),
                );
            }
        }
    }
    held
}

/// Whether `name`, as git names a file from the top of the work tree, is the project's file or
/// its local settings beside it, under any name purlis reads them by, compared case-folded as
/// [`crate::brokered::guard`] compares them.
///
/// **Matched on the last part of the path**, as [`crate::brokered::guard`] matches a part: a
/// project may be a folder inside a larger repository, and git names its file from the top
/// of the work tree (`ops/purlis.toml`). A file of that name anywhere in the repository is
/// held to the same rule.
fn is_a_project_file(name: &str) -> bool {
    let last = crate::casefold::folded(name.rsplit('/').next().unwrap_or(name));
    [crate::names::PLANE_MANIFEST, crate::names::LOCAL_SETTINGS]
        .iter()
        .flat_map(|one| std::iter::once(one.write).chain(one.reads.iter().copied()))
        .any(|file| crate::casefold::folded(file) == last)
}

/// **Whether the staged `name` holds other tables a chat runs under
/// ([`crate::brokered::runs_under_differs`]) than the file in the working tree** of `repo`,
/// or either cannot be read: [`Scan`]'s [`Scan::stages_what_a_chat_runs_under`]. It fails closed: a staged blob git does not show,
/// a working file that is there and does not read, or a text that is not UTF-8 refuses. **So
/// does a file staged as anything but a regular file** (a link, a submodule, a conflict's
/// several entries), and a working file that is not one.
fn staged_runs_under_differs(repo: &Path, name: &str) -> bool {
    let asked = |args: &[&str]| {
        git::run_in_hook(repo, args, git::READ)
            .ok()
            .filter(|run| run.code == Some(0))
    };
    // What the index holds under the name: none where the commit deletes the file, else one
    // entry, of a regular file's mode.
    let Some(listed) = asked(&[
        "ls-files",
        "--stage",
        "-z",
        "--",
        &format!(":(literal){name}"),
    ]) else {
        return true;
    };
    let entries: Vec<&[u8]> = listed
        .out
        .split(|byte| *byte == 0)
        .filter(|entry| !entry.is_empty())
        .collect();
    let staged: Option<Vec<u8>> = match entries.as_slice() {
        [] => None,
        [entry] if entry.starts_with(b"100644 ") || entry.starts_with(b"100755 ") => {
            match asked(&["show", &format!(":{name}")]) {
                Some(run) => Some(run.out),
                None => return true,
            }
        }
        _ => return true,
    };
    let path = repo.join(name);
    let working: Option<Vec<u8>> = match std::fs::symlink_metadata(&path) {
        Err(none) if none.kind() == std::io::ErrorKind::NotFound => None,
        Ok(there) if there.is_file() => match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(_) => return true,
        },
        _ => return true,
    };
    if staged == working {
        return false;
    }
    fn text(bytes: Option<&[u8]>) -> Result<Option<&str>, std::str::Utf8Error> {
        bytes.map(std::str::from_utf8).transpose()
    }
    match (text(staged.as_deref()), text(working.as_deref())) {
        (Ok(staged), Ok(working)) => crate::brokered::runs_under_differs(staged, working),
        _ => true,
    }
}

/// `found`, split into what is refused and what an entry lets through: charter's own entries
/// and the repository's allowlist as it is at `HEAD`.
fn through_the_allowlist(repo: &Path, found: Read) -> Scan {
    through(allowlist_at(repo, "HEAD").unwrap_or_default(), found)
}

/// The repository's allowlist as it is at `HEAD`, with charter's own entries: what the project
/// save and its standing ask too (ADR 0141), so one committed entry
/// answers in every scan and one not committed in none.
pub(crate) fn allowlist_at_head(repo: &Path) -> Allowlist {
    allowlist_in(repo, "HEAD")
}

/// [`allowlist_at_head`], as the commit or tree `rev` has it.
pub(crate) fn allowlist_in(repo: &Path, rev: &str) -> Allowlist {
    Allowlist::of(Allowlist::parse(
        &allowlist_at(repo, rev).unwrap_or_default(),
    ))
}

/// The text of the repository's allowlist at `rev`, or `None` when `rev` has none or git could
/// not show it. The purlis name wins when `rev` has it (RN-2a, V93e); the old one is read only
/// when it does not.
fn allowlist_at(repo: &Path, rev: &str) -> Option<String> {
    allowlist_file_at(repo, rev).map(|(_, text)| text)
}

/// [`allowlist_at`], with the name the allowlist has there.
pub(crate) fn allowlist_file_at(repo: &Path, rev: &str) -> Option<(&'static str, String)> {
    scanallow::spellings().find_map(|file| {
        git::run_in_hook(repo, &["show", &format!("{rev}:{file}")], git::READ)
            .ok()
            .filter(|run| run.code == Some(0))
            .map(|run| (file, String::from_utf8_lossy(&run.out).into_owned()))
    })
}

/// How [`pushed`] shows a merge of two: as what its resolution adds to git merging its parents
/// again.
const REMERGED: &str = "--diff-merges=remerge";

/// How [`pushed`] shows a merge of three or more, which git does not merge again: against its
/// first parent.
const OCTOPUS: &str = "--diff-merges=first-parent";

/// The type git gives the object `oid` names (`commit`, `tag`, …). `Err` is git failing to say.
fn object_type(repo: &Path, oid: &str) -> Result<String, String> {
    let run = git::run_in_hook(repo, &["cat-file", "-t", oid], git::READ)
        .map_err(|gone| gone.to_string())?;
    match run.code {
        Some(0) => Ok(String::from_utf8_lossy(&run.out).trim().to_owned()),
        None => Err("git took too long to show what the push sends".to_owned()),
        Some(_) => Err(format!("git could not say what {oid} is")),
    }
}

/// The annotated tag `oid`, and each tag it names in turn down to what is not a tag: their
/// header lines, then their messages, each one after another, as git stores them. The header
/// is published with the tag as its message is (#1133). `Err` is git failing to show one.
fn tag_messages(repo: &Path, oid: &str) -> Result<(String, String), String> {
    let mut headers = String::new();
    let mut messages = String::new();
    let mut at = oid.to_owned();
    // A tag names a tag only so many times before it names what is tagged.
    for _ in 0..16 {
        if object_type(repo, &at)? != "tag" {
            break;
        }
        let run = git::run_in_hook(repo, &["cat-file", "tag", &at], git::READ)
            .map_err(|gone| gone.to_string())?;
        if run.code != Some(0) {
            return Err(format!("git could not show the tag {at}"));
        }
        let text = String::from_utf8_lossy(&run.out).into_owned();
        // The header, to the first blank line, then the message.
        let (header, message) = text.split_once("\n\n").unwrap_or((&text, ""));
        headers.push_str(header);
        headers.push('\n');
        messages.push_str(message);
        messages.push('\n');
        let Some(next) = header.lines().find_map(|line| line.strip_prefix("object ")) else {
            break;
        };
        at = next.trim().to_owned();
    }
    Ok((headers, messages))
}

/// One commit as `git log --pretty=raw` shows it: its name, its header lines as stored, and its
/// message with git's four-space indent taken off. `None` is a record that does not start as
/// git writes one.
fn raw_commit(record: &str) -> Option<(&str, &str, String)> {
    let rest = record.trim_start_matches('\n').strip_prefix("commit ")?;
    let (first, rest) = rest.split_once('\n').unwrap_or((rest, ""));
    let commit = first.split_whitespace().next()?;
    let (header, message) = rest.split_once("\n\n").unwrap_or((rest, ""));
    let message = message
        .lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    Some((commit, header, message))
}

/// **The text of a Git LFS object a push would upload** (#4399), read as a commit's added lines
/// are and filtered through the allowlist at `HEAD`: the pointer a push sends says nothing of
/// what it names. `path` is where a pointer to it is.
pub(crate) fn in_large_file(repo: &Path, path: &str, text: &[u8]) -> Scan {
    through_the_allowlist(repo, in_text(path, &String::from_utf8_lossy(text)))
}

/// What the whole `text` of the file at `path` holds, each line read as an added one.
fn in_text(path: &str, text: &str) -> Read {
    let mut read = Read::default();
    for (at, line) in text.lines().enumerate() {
        let found = on_line(line);
        let first = read.found.len();
        for (leak, value, twin) in &found {
            read.found.push(Finding {
                path: path.to_owned(),
                line: at + 1,
                rule: leak.rule,
                kind: leak.kind,
                masked: secretshape::masked_value(leak.rule, value),
                fingerprint: scanallow::fingerprint(value),
            });
            read.twin.push(twin.map(|other| first + other));
        }
    }
    keys_of(&mut read, 0, path, text, |_| true);
    read
}

/// [`in_text`] of a file's `bytes`. Text in UTF-16 is read as the text it is and as written too, as
/// the save's scan reads it, so a byte-order mark in front of other text hides nothing.
fn in_whole_file(path: &str, bytes: &[u8]) -> Read {
    let mut written = in_text(path, &String::from_utf8_lossy(bytes));
    let Some(wide) = crate::planegit::utf16(bytes) else {
        return written;
    };
    let mut read = in_text(path, &wide);
    written.drop_where(|one| {
        read.found
            .iter()
            .any(|wide| wide.fingerprint == one.fingerprint)
    });
    read.append(written);
    read
}

/// Whether `bytes` are text as git reads a file: no NUL in its first [`BINARY_PROBE`] bytes.
pub(crate) fn reads_as_text(bytes: &[u8]) -> bool {
    !bytes[..bytes.len().min(BINARY_PROBE)].contains(&0)
}

/// What a commit's or a tag's message, `where_` it is, holds that looks like a credential.
///
/// **Credentials only, never personal data**: a message names people as a matter of course —
/// `Co-Authored-By`, `Signed-off-by` — so an email address there is ordinary, as it is in a
/// manifest ([`scanallow`]'s own entry).
fn in_message(where_: &str, message: &str) -> Read {
    let mut read = Read::default();
    for (n, line) in message.lines().enumerate() {
        let all = on_line(line);
        // Where each kept finding was among them all, to number its twin among the kept: a
        // twin is of the same rule, so it is kept too.
        let kept: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, (leak, ..))| !secretshape::is_personal(leak.rule))
            .map(|(at, _)| at)
            .collect();
        let first = read.found.len();
        for (leak, value, twin) in all
            .into_iter()
            .filter(|(leak, ..)| !secretshape::is_personal(leak.rule))
        {
            read.found.push(Finding {
                path: where_.to_owned(),
                line: n + 1,
                rule: leak.rule,
                kind: leak.kind,
                masked: secretshape::masked_value(leak.rule, &value),
                fingerprint: scanallow::fingerprint(&value),
            });
            read.twin.push(
                twin.and_then(|other| kept.iter().position(|at| *at == other))
                    .map(|other| first + other),
            );
        }
    }
    keys_of(&mut read, 0, where_, message, |_| true);
    read
}

/// What a diff adds that looks like a secret or personal data, with which of its findings are
/// one value read two ways.
#[derive(Debug, Default)]
struct Read {
    found: Vec<Finding>,
    /// `twin[i] = Some(j)`: finding `i` is the line as written of the value finding `j` reads
    /// through its escapes — the same rule, ending where it ends on the line, and one of the
    /// two values ending the other (a `\n` in front of an email reads as a longer address as
    /// written).
    twin: Vec<Option<usize>>,
    /// The files git showed as "Binary files … differ", with no lines: read again as text when
    /// their bytes are text ([`shown_as_binary`]).
    binary: Vec<ShownBinary>,
}

impl Read {
    /// This one without the findings `drop` names, its twins renumbered; a finding whose twin
    /// is dropped stands alone.
    fn drop_where(&mut self, drop: impl Fn(&Finding) -> bool) {
        let mut at_now = Vec::with_capacity(self.found.len());
        let mut kept = 0;
        for finding in &self.found {
            if drop(finding) {
                at_now.push(None);
            } else {
                at_now.push(Some(kept));
                kept += 1;
            }
        }
        let found = std::mem::take(&mut self.found);
        let twin = std::mem::take(&mut self.twin);
        for ((finding, twin), now) in found.into_iter().zip(twin).zip(&at_now) {
            if now.is_some() {
                self.found.push(finding);
                self.twin.push(twin.and_then(|other| at_now[other]));
            }
        }
    }

    /// `other`'s findings after this one's, its twins renumbered to stay its own.
    fn append(&mut self, other: Read) {
        let first = self.found.len();
        self.found.extend(other.found);
        self.twin
            .extend(other.twin.into_iter().map(|twin| twin.map(|at| first + at)));
        self.binary.extend(other.binary);
    }
}

/// A file a diff showed as "Binary files … differ": the commit it is in (empty for the index
/// being committed), its name, and the name it had where git found it renamed or copied.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShownBinary {
    commit: String,
    path: String,
    from: Option<String>,
}

/// `found` split through charter's own entries and the allowlist file `text`.
///
/// A value read two ways ([`Read::twin`]) is named once, by the value its escapes spell, when
/// the allowlist lets both readings through or neither (#1315). When it lets one through and
/// not the other, both are kept, so an entry for one spelling never answers for the other.
fn through(text: String, found: Read) -> Scan {
    let allowlist = Allowlist::of(Allowlist::parse(&text));
    let mut scan = Scan {
        problems: allowlist.problems.clone(),
        ..Scan::default()
    };
    let allowing = |finding: &Finding| {
        allowlist.allowing(Seen {
            rule: finding.rule,
            path: &finding.path,
            fingerprint: &finding.fingerprint,
        })
    };
    let entries: Vec<Option<&Entry>> = found.found.iter().map(allowing).collect();
    for (at, finding) in found.found.into_iter().enumerate() {
        let joined = found
            .twin
            .get(at)
            .copied()
            .flatten()
            .is_some_and(|other| entries[other].is_some() == entries[at].is_some());
        if joined {
            continue;
        }
        match entries[at] {
            Some(entry) => scan.allowed.push((finding, entry.clone())),
            None => scan.refused.push(finding),
        }
    }
    scan
}

/// The most commits of a remote a push's scan is told to leave out: past this, what it would
/// send is scanned with more around it, never with less.
pub const KNOWN_AT_MOST: usize = 4096;

/// The commits the remote at `remote` (a configured remote's name, or a URL) says its branches
/// and tags are at, asked of it now from the repository at `dir`, as a push from there would
/// reach it, with `helper` as git's one credential ([`git::run_network`]); `None` where it cannot
/// be asked. What a push the app makes leaves out of its scan ([`pushed_knowing`]), at most
/// [`KNOWN_AT_MOST`] of them.
pub fn remote_has(dir: &Path, helper: Option<&str>, remote: &str) -> Option<Vec<String>> {
    if remote.is_empty() || remote.starts_with('-') {
        return None;
    }
    let asked = git::run_network(dir, helper, &["ls-remote", "--heads", "--tags", remote]).ok();
    tips(asked?)
}

/// The commits the remote at `url` says its branches and tags are at, asked in no repository
/// through `route`: how the app asks a forge for a chat whose git reaches it only through the
/// chat's own route (#7302). `None` where it cannot be asked. The caller has already checked
/// that `url` is a repository the route is for.
pub fn remote_tips_through(url: &str, route: git::NetworkRoute) -> Option<Vec<String>> {
    if url.is_empty() || url.starts_with('-') {
        return None;
    }
    let asked = git::isolated(&git::Isolated::default().through_route(route), || {
        git::run_network_in_no_repository(
            Path::new("/"),
            None,
            &["ls-remote", "--heads", "--tags", "--", url],
        )
    })
    .ok()?;
    if !asked.ok() {
        // For the app's log only: the chat is told the remote could not be asked, never git's
        // words, which can carry a proxy's or a forge's.
        tracing::warn!(code = ?asked.code, stderr = %asked.err.trim(), "git ls-remote through a chat's route failed");
    }
    tips(asked)
}

/// The commits the remote at the address `url` says its branches and tags are at, asked of the
/// address itself, for a push git hands to a hook ([`pushed`]); `None` where it cannot be asked.
///
/// **The address is asked as git handed it.** git gives the hook the address it resolved
/// already, so it is asked from `/`, a folder no chat can write, in no repository at all
/// ([`address_asked_from`]), reading no configuration but its own ([`git::isolated`]): neither
/// a repository's, nor the global or system file, nor one `XDG_CONFIG_HOME` points at. An
/// address that is also a remote's name in `dir`, or a path that means something only from the
/// repository's own folder, is not asked.
fn address_has(dir: &Path, helper: Option<&str>, url: &str) -> Option<Vec<String>> {
    if url.is_empty() || url.starts_with('-') || !an_address_anywhere(url) {
        return None;
    }
    // Asked as the hook's own git sees the repository (#5822): in a bare one, only the
    // `GIT_DIR` git handed the hook finds it, and a `git remote` that could not was a push to
    // an address scanning all the remote already had.
    let names = git::run_in_hook(dir, &["remote"], git::READ)
        .ok()
        .filter(|run| run.code == Some(0))?;
    if String::from_utf8_lossy(&names.out)
        .lines()
        .any(|name| name.trim() == url)
    {
        return None;
    }
    address_asked_from(Path::new("/"), helper, url)
}

/// What the address `url` says it has, asked with git run in `from` and in no repository: a
/// `.git` there, or above it, is not read, so nothing written in it says where `url` goes. It
/// is asked trusting only the system's certificate authorities
/// ([`git::run_network_in_no_repository_trusting_the_system`]): the hook runs with the
/// environment of the push that ran it, and an authority named there, with a proxy, could
/// answer for the remote. The proxy it names is kept: it may be the only way out.
fn address_asked_from(from: &Path, helper: Option<&str>, url: &str) -> Option<Vec<String>> {
    let asked = git::isolated(&git::Isolated::default(), || {
        git::run_network_in_no_repository_trusting_the_system(
            from,
            helper,
            &["ls-remote", "--heads", "--tags", "--", url],
        )
    })
    .ok();
    tips(asked?)
}

/// What a peer told of a remote's tips, kept to full object ids, at most [`KNOWN_AT_MOST`].
fn only_tips(told: Vec<String>) -> Vec<String> {
    told.into_iter()
        .filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .take(KNOWN_AT_MOST)
        .collect()
}

/// The distinct commits an `ls-remote` that answered names, at most [`KNOWN_AT_MOST`] of them;
/// `None` where it did not answer. Distinct before the cap: an annotated tag is listed twice
/// (itself and its `^{}`), and a branch and a tag may sit at one commit, so counting repeats
/// would push real tips past the cap.
pub(crate) fn tips(asked: git::Run) -> Option<Vec<String>> {
    if !asked.ok() {
        return None;
    }
    let full = |id: &str| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit());
    let mut seen = std::collections::HashSet::new();
    Some(
        asked
            .out
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(id, _)| id)
            .filter(|id| full(id) && seen.insert(*id))
            .map(str::to_owned)
            .take(KNOWN_AT_MOST)
            .collect(),
    )
}

/// Whether `url` names the same repository from any folder: a URL with a scheme, or an absolute
/// path. A relative path, or an SSH address written `host:path`, is neither: the first means
/// another folder from elsewhere, and the second is read the same everywhere but is SSH, which
/// git is never let use ([`git::run_network`]).
fn an_address_anywhere(url: &str) -> bool {
    url.contains("://") || Path::new(url).is_absolute()
}

/// The forge the remote at `url` is on, where it is on one the project this runs in manages.
fn forge_of(url: &str) -> Option<crate::forge::Forge> {
    match crate::envvar::var("PURLIS_ROOT").filter(|root| !root.is_empty()) {
        Some(root) => crate::forge::resolve_host(url, Path::new(&root)),
        None => crate::forge::resolve_in(url, &crate::forge::known_in(&toml::Table::new())),
    }
}

/// What a push to `url` from `repo` leaves out of its scan: what the remote says it has
/// ([`address_has`]). A remote on a forge is asked at its HTTPS address with the forge's
/// credential, whichever way the push spells it, so a push over SSH is answered too. Where the
/// remote cannot be asked, `None`: the scan then reads all the push sends past the remote's
/// side of each ref git named, up to [`UNASKED_AT_MOST`] commits.
fn known_to(
    repo: &Path,
    url: &str,
    told: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Option<Vec<String>> {
    let forge = forge_of(url);
    let https = forge
        .as_ref()
        .and_then(|forge| crate::forge::https_of(url, forge));
    let helper = forge.as_ref().map(crate::forge::helper_for);
    match https {
        // The app is asked first, where the remote is on a forge purlis knows (#7302): under a
        // chat's one login its sandbox cannot ask the forge itself. No answer is asked as before.
        Some(https) => told(&https)
            .map(only_tips)
            .or_else(|| address_has(repo, helper.as_deref(), &https)),
        None => address_has(repo, None, url),
    }
}

/// The most commits a push's scan reads when the remote could not be asked what it has
/// ([`pushed_without_asking`]). Past this the push is refused at once, saying why, rather than
/// read for minutes: a new branch's whole history is what such a scan reads, and on a project
/// of a few thousand commits that is hundreds of megabytes of diff. A thousand commits of
/// purlis's own history were 105 MB and 9 s of git alone to show.
pub const UNASKED_AT_MOST: usize = 1000;

/// How long git may take to show what a push sends. A push is a network operation already, and
/// a branch's first push to a new remote shows its whole history.
const SHOWING_A_PUSH: std::time::Duration = git::NETWORK;

/// git's object name for "nothing": a deleted ref on the local side, a new one on the remote's.
fn is_nothing(oid: &str) -> bool {
    oid.bytes().all(|b| b == b'0')
}

/// What a push from `repo` to the remote at `url` would publish, from the lines git writes on
/// `pre-push`'s standard input (`updates`: `<local ref> <local oid> <remote ref> <remote oid>`),
/// filtered through the allowlist the remote already has.
///
/// The commits read are those reachable from what is pushed and from none of what the remote
/// has: its side of each ref pushed, as git says it, and every branch and tag the remote itself
/// says it has, asked of it just now ([`remote_has`]), never what this clone's own refs say it
/// has. Where the remote cannot be asked, the rest of the history is read. Each is read as its own diff, root commits included whatever
/// `log.showRoot` says, so a secret one commit adds and a later one removes is found: the history
/// still publishes it. **A merge is read for what its resolution adds** (SQ-7): its diff from git
/// merging its two parents again (`--diff-merges=remerge`), so a value no side's commit holds —
/// a conflict resolved by writing it, or a merge `commit-tree` made of any tree — is read, and
/// what either side added is read once, in that side's commit. A merge of three or more, which
/// git does not merge again, is read against its first parent. A text file git shows as binary
/// is read as text ([`shown_as_binary`]).
///
/// **Messages are read too**: each commit's, and each annotated tag's the push sends, with
/// every header line of each object (#1133), for credentials only ([`in_message`]), in UTF-8
/// whatever encoding the repository's config asks git to write messages in.
///
/// **What is pushed must be a commit.** A ref is peeled to the commit it names (an annotated tag
/// to its commit); a ref that names a blob or a tree, directly or through a tag, has no history
/// to read, so it is refused rather than sent unread.
///
/// **The allowlist is the remote's.** A pushed range that changes `.charter-scan-allow.toml`
/// sets [`Scan::changes_the_allowlist`], which the push hook refuses: only the operator pushes an
/// allowlist change. Otherwise findings go through the file as the remote has it for each ref
/// (the remote's commit, or, for a new ref, the pushed tip, which the range leaves unchanged);
/// refs whose files differ get charter's own entries alone.
///
/// `Err` is input git did not write, a ref that is not a commit, or git failing to answer, all
/// of which the caller refuses on.
pub fn pushed(repo: &Path, url: &str, updates: &str) -> Result<Scan, String> {
    pushed_told(repo, url, updates, &|_| None)
}

/// [`pushed`], asking `told` first for the tips of a remote on a forge purlis knows, given its
/// HTTPS address (#7302): what the app answers a chat's hook. `None` asks the remote as [`pushed`]
/// does, so a push with no answer is scanned exactly as one that was never told.
pub fn pushed_told(
    repo: &Path,
    url: &str,
    updates: &str,
    told: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Result<Scan, String> {
    match known_to(repo, url, told) {
        Some(known) => pushed_knowing(repo, updates, &known),
        None => pushed_without_asking(repo, updates),
    }
}

/// [`pushed`], with what the remote has given as the commits the caller just asked it for
/// (`known`): none at all where it has nothing.
pub fn pushed_knowing(repo: &Path, updates: &str, known: &[String]) -> Result<Scan, String> {
    pushed_within(repo, updates, known, None)
}

/// [`pushed`] where the remote could not be asked what it has: only the remote's side of each
/// ref git named is left out, and a push that would send more than [`UNASKED_AT_MOST`]
/// commits past it is refused before any is read (`Err`), saying how to push it.
///
/// **Nothing the repository holds stands in for the remote's answer.** Its remote-tracking
/// refs are what a chat can write, so they never shrink what is read; and a ref the remote
/// named on git's standard input already leaves out all it reaches.
pub fn pushed_without_asking(repo: &Path, updates: &str) -> Result<Scan, String> {
    pushed_without_asking_saying(repo, updates, too_much_unasked)
}

/// [`pushed_without_asking`], where a push past [`UNASKED_AT_MOST`] is refused in the words
/// `too_much` gives for the commits it would send and the most read: for a push whose way to a
/// remote that can be asked is not the one a chat's push has (a plane's save).
pub fn pushed_without_asking_saying(
    repo: &Path,
    updates: &str,
    too_much: TooMuch,
) -> Result<Scan, String> {
    pushed_within(repo, updates, &[], Some((UNASKED_AT_MOST, too_much)))
}

/// The sentence a push past what is read for a remote that cannot be asked is refused in, from
/// the commits it would send and the most that is read.
pub type TooMuch = fn(usize, usize) -> String;

/// The scan of [`pushed_knowing`], refused where `at_most` is given and the push sends more
/// commits than its bound, in the words its sentence gives.
fn pushed_within(
    repo: &Path,
    updates: &str,
    known: &[String],
    at_most: Option<(usize, TooMuch)>,
) -> Result<Scan, String> {
    git::with_scratch_objects(repo, || pushed_reading(repo, updates, known, at_most))
}

/// [`pushed_within`], reading through git as it is set up.
fn pushed_reading(
    repo: &Path,
    updates: &str,
    known: &[String],
    at_most: Option<(usize, TooMuch)>,
) -> Result<Scan, String> {
    let commit_of = |oid: &str| {
        git::run_in_hook(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{oid}^{{commit}}"),
            ],
            git::READ,
        )
        .ok()
        .filter(|run| run.code == Some(0))
        .map(|run| String::from_utf8_lossy(&run.out).trim().to_owned())
        .filter(|oid| !oid.is_empty())
    };
    let mut sends = Vec::new();
    let mut has = Vec::new();
    // The revision whose allowlist each update is filtered through.
    let mut allowlists = Vec::new();
    // The annotated tags the push sends, by the ref it names and the tag's own object.
    let mut tags: Vec<(String, String)> = Vec::new();
    for line in updates.lines().filter(|l| !l.trim().is_empty()) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, local, _, theirs] = fields[..] else {
            return Err(format!("a line git wrote could not be read: {line:?}"));
        };
        let is_oid = |oid: &str| !oid.is_empty() && oid.bytes().all(|b| b.is_ascii_hexdigit());
        if !is_oid(local) || !is_oid(theirs) {
            return Err(format!("a line git wrote could not be read: {line:?}"));
        }
        if is_nothing(local) {
            // A ref the push deletes sends nothing, and what the remote had there it has.
            if !is_nothing(theirs) {
                has.push(format!("^{theirs}"));
            }
            continue;
        }
        let Some(tip) = commit_of(local) else {
            return Err(format!(
                "{name} does not name a commit, so what it would publish has no history to \
                 scan; push without it"
            ));
        };
        // An annotated tag carries a message of its own, which the push publishes.
        if theirs != local && object_type(repo, local)?.as_str() == "tag" {
            tags.push((name.to_owned(), local.to_owned()));
        }
        let known = (!is_nothing(theirs)).then(|| commit_of(theirs)).flatten();
        if !is_nothing(theirs) {
            has.push(format!("^{theirs}"));
        }
        allowlists.push(known.unwrap_or_else(|| tip.clone()));
        sends.push(tip);
    }
    if sends.is_empty() {
        return Ok(Scan::default());
    }
    let mut range = sends;
    range.extend(has);
    range.extend(known.iter().map(|id| format!("^{id}")));
    if let Some((most, too_much)) = at_most {
        let sent = commits_in(repo, &range)?;
        if sent > most {
            return Err(too_much(sent, most));
        }
    }
    let ask = |head: &[&str]| {
        let mut args: Vec<&str> = head.to_vec();
        // The remote's side of a ref names a commit this clone may never have fetched.
        args.push("--ignore-missing");
        args.extend(range.iter().map(String::as_str));
        args.push("--");
        // Every name the allowlist goes by: a change to either is one to the allowlist.
        if head.first() == Some(&"rev-list") {
            for name in scanallow::spellings() {
                args.push(name);
            }
        }
        let run = git::run_in_hook(repo, &args, SHOWING_A_PUSH).map_err(|gone| gone.to_string())?;
        match run.code {
            Some(0) => Ok(String::from_utf8_lossy(&run.out).into_owned()),
            None => Err("git took too long to show what the push sends".to_owned()),
            Some(_) => Err(String::from_utf8_lossy(&run.err).trim().to_owned()),
        }
    };
    // A commit of its own that changes the allowlist, or a merge whose resolution writes one
    // neither side had. A merge that takes a side's file brings no change of its own: what it
    // brings is that side's commits, read above (#5822: a side branch from before the file
    // existed made every merge of it look like a change).
    let changes_the_allowlist = !ask(&["rev-list", "--full-history", "--no-merges"])?
        .trim()
        .is_empty()
        || ask(&["rev-list", "--full-history", "--min-parents=2"])?
            .lines()
            .any(|merge| merge_writes_its_own_allowlist(repo, merge));
    // Which commit each diff is, so the lines around a change are read from its files.
    let marker = format!("--format={COMMIT_MARKER}%H");
    fn log<'a>(verb: &'a str, merges: &'a str, marker: &'a str, more: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec![
            "-c",
            "core.quotePath=false",
            "-c",
            AS_GIT_SHIPS,
            verb,
            "-p",
            // `log.showRoot=false` would otherwise show a root commit with no diff at all.
            "--root",
            merges,
            marker,
        ];
        args.extend(SHOWN);
        args.extend(more);
        args
    }
    let mut new_text = |commit: &str, path: &str| new_text_in(repo, commit, path);
    let mut read = Read::default();
    // A merge of two is read as what its own resolution adds: its diff from git merging its
    // two parents again, so neither side's lines, read in their own commits, are read twice.
    // git does not merge three or more again, so such a merge is read against its first
    // parent instead: all it brings in beside that one.
    for (merges, only) in [(REMERGED, None), (OCTOPUS, Some("--min-parents=3"))] {
        let mut args = log("log", merges, &marker, &[]);
        args.extend(only);
        let mut shown = in_diff(&ask(&args)?, &mut new_text)?;
        let binary = std::mem::take(&mut shown.binary);
        read.append(shown);
        let mut as_text = |commit: &str, paths: &[String]| {
            // `show`, not `log -1`: a walk limited to the paths could pass a merge by.
            let mut args = log("show", merges, &marker, &["--text", commit, "--"]);
            args.extend(paths.iter().map(String::as_str));
            let run =
                git::run_in_hook(repo, &args, SHOWING_A_PUSH).map_err(|gone| gone.to_string())?;
            match run.code {
                Some(0) => Ok(String::from_utf8_lossy(&run.out).into_owned()),
                None => Err("git took too long to show what the push sends".to_owned()),
                Some(_) => Err(String::from_utf8_lossy(&run.err).trim().to_owned()),
            }
        };
        read.append(shown_as_binary(repo, &binary, &mut as_text, &mut new_text)?);
    }
    // What each commit says, and each annotated tag pushed: a message is published with them,
    // and so is every header line of the object (#1133): a merged tag's whole text under
    // `mergetag`, or a header git does not know. Asked in UTF-8 whatever the repository's
    // config names, so a message is never written in an encoding this does not read.
    let said = ask(&["log", "-z", "--encoding=UTF-8", "--pretty=raw"])?;
    for one in said.split('\0').filter(|one| !one.trim().is_empty()) {
        let (commit, header, message) =
            raw_commit(one).ok_or_else(|| "git showed a commit this could not read".to_owned())?;
        let short = commit.get(..12).unwrap_or(commit);
        read.append(in_message(&format!("commit {short} (its header)"), header));
        read.append(in_message(
            &format!("commit {short} (its message)"),
            &message,
        ));
    }
    for (name, tag) in &tags {
        let (header, message) = tag_messages(repo, tag)?;
        read.append(in_message(&format!("tag {name} (its header)"), &header));
        read.append(in_message(&format!("tag {name} (its message)"), &message));
    }
    let texts: Vec<Option<String>> = allowlists
        .iter()
        .map(|rev| allowlist_at(repo, rev))
        .collect();
    let text = if texts.windows(2).all(|pair| pair[0] == pair[1]) {
        texts.into_iter().next().flatten().unwrap_or_default()
    } else {
        String::new()
    };
    let mut scan = through(text, read);
    scan.changes_the_allowlist = changes_the_allowlist;
    Ok(scan)
}

/// Whether `merge` (a line of `rev-list`, one commit) holds an allowlist, under any of its names,
/// that none of its parents holds: a resolution of its own. Its parents are read from the commit
/// itself: those `rev-list --parents` prints beside a path are the ones history simplification
/// leaves, and a side that never touched the allowlist drops out of them (#6035). A merge whose
/// parents this cannot read is taken as one, so the push is refused rather than let by.
fn merge_writes_its_own_allowlist(repo: &Path, merge: &str) -> bool {
    let merge = merge.trim();
    let Some(parents) = parents_of(repo, merge) else {
        return true;
    };
    if parents.len() < 2 {
        return true;
    }
    let blob = |commit: &str, path: &str| {
        git::run_in_hook(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{commit}:{path}"),
            ],
            git::READ,
        )
        .ok()
        .filter(|run| run.code == Some(0))
        .map(|run| String::from_utf8_lossy(&run.out).trim().to_owned())
    };
    scanallow::spellings().any(|path| {
        let own = blob(merge, path);
        parents.iter().all(|parent| blob(parent, path) != own)
    })
}

/// The parents `commit` itself names, or nothing when git cannot read it as one commit.
fn parents_of(repo: &Path, commit: &str) -> Option<Vec<String>> {
    if commit.is_empty() || commit.starts_with('-') {
        return None;
    }
    let run = git::run_in_hook(
        repo,
        &["rev-list", "--parents", "--no-walk", commit, "--"],
        git::READ,
    )
    .ok()
    .filter(|run| run.code == Some(0))?;
    let line = String::from_utf8_lossy(&run.out).into_owned();
    let mut ids = line.split_whitespace();
    (ids.next()? == commit).then(|| ids.map(str::to_owned).collect())
}

/// How many commits `range` (revisions as `rev-list` takes them) holds in `repo`.
fn commits_in(repo: &Path, range: &[String]) -> Result<usize, String> {
    let mut args = vec!["rev-list", "--count", "--ignore-missing"];
    args.extend(range.iter().map(String::as_str));
    args.push("--");
    let run = git::run_in_hook(repo, &args, SHOWING_A_PUSH).map_err(|gone| gone.to_string())?;
    match run.code {
        Some(0) => String::from_utf8_lossy(&run.out)
            .trim()
            .parse()
            .map_err(|_| "git did not say how many commits the push sends".to_owned()),
        None => Err("git took too long to count what the push sends".to_owned()),
        Some(_) => Err(String::from_utf8_lossy(&run.err).trim().to_owned()),
    }
}

/// Why a push to a remote that could not be asked what it has is refused, `sent` commits
/// being more than `most`.
fn too_much_unasked(sent: usize, most: usize) -> String {
    format!(
        "the remote could not be asked which commits it already has, so this push would send \
         {sent} commits that purlis would have to read, more than the {most} it reads for a \
         remote it cannot ask. Nothing was pushed. Push to the remote by an https address on a \
         forge purlis knows, so it can be asked, or, from a branch folder, with `purlis \
         worktree push`"
    )
}

/// Everything the staged diff in `repo` adds that looks like a secret or personal data, in the
/// order git lists it — a value its escapes spell as well as one written as it is, so one value
/// can be here twice; [`checked`] names it once. `Err` is git failing to answer, which the
/// caller refuses on: a commit that could not be read is not a commit that was checked.
pub fn staged(repo: &Path) -> Result<Vec<Finding>, String> {
    staged_read(repo).map(|read| read.found)
}

/// [`staged`], with which findings are one value read two ways.
fn staged_read(repo: &Path) -> Result<Read, String> {
    let staged_diff = |more: &[&str]| -> Result<String, String> {
        let mut args = vec![
            "-c",
            "core.quotePath=false",
            "-c",
            AS_GIT_SHIPS,
            "diff",
            "--cached",
        ];
        args.extend(SHOWN);
        args.extend(more);
        let run = git::run_in_hook(repo, &args, git::READ).map_err(|gone| gone.to_string())?;
        match run.code {
            Some(0) => Ok(String::from_utf8_lossy(&run.out).into_owned()),
            None => Err("git took too long to show the staged diff".to_owned()),
            Some(_) => Err(String::from_utf8_lossy(&run.err).trim().to_owned()),
        }
    };
    let mut new_text = |commit: &str, path: &str| new_text_in(repo, commit, path);
    let mut read = in_diff(&staged_diff(&[])?, &mut new_text)?;
    let shown = std::mem::take(&mut read.binary);
    let mut as_text = |_: &str, paths: &[String]| {
        let mut more = vec!["--text", "--"];
        more.extend(paths.iter().map(String::as_str));
        staged_diff(&more)
    };
    read.append(shown_as_binary(repo, &shown, &mut as_text, &mut new_text)?);
    Ok(read)
}

/// Where the new version of a file in a diff is read from, for the unchanged lines a joined run
/// reaches past the diff's own context: `(commit, path)` to the file's text, with `commit` empty
/// for the index being committed. `Err` refuses: a line that could not be read is a line nobody
/// scanned.
type NewText<'a> = dyn FnMut(&str, &str) -> Result<String, String> + 'a;

/// The text of `path` as `commit` has it, or as the index being committed has it when `commit`
/// is empty: the blob's bytes, with no filter or text conversion. Stage 0 is named, so a path
/// that starts with a digit and a colon is read as the path it is.
fn new_text_in(repo: &Path, commit: &str, path: &str) -> Result<String, String> {
    let spec = if commit.is_empty() {
        format!(":0:{path}")
    } else {
        format!("{commit}:{path}")
    };
    let run = git::run_in_hook(repo, &["cat-file", "blob", &spec], git::READ)
        .map_err(|gone| gone.to_string())?;
    match run.code {
        Some(0) => Ok(String::from_utf8_lossy(&run.out).into_owned()),
        None => Err(format!("git took too long to show {path}")),
        Some(_) => Err(format!(
            "git could not show {path} as it would be published, to read the lines around what \
             changed"
        )),
    }
}

/// How every diff here is shown: no colour, no external diff or text conversion a setting could
/// choose, git's own prefixes, and [`CONTEXT`] lines around a change.
const SHOWN: [&str; 6] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    CONTEXT,
];

/// git's own size past which it shows a file as binary without looking, asked for by value
/// (SQ-7): a setting that lowered it would show every text file as binary, with no lines to
/// read.
const AS_GIT_SHIPS: &str = "core.bigFileThreshold=512m";

/// How far into a file git looks for a NUL before it calls the file binary (`xdiff-interface.c`'s
/// `FIRST_FEW_BYTES`), and so does [`shown_as_binary`].
const BINARY_PROBE: usize = 8000;

/// The largest file shown as binary whose bytes [`shown_as_binary`] reads to see whether they are
/// text: the plane save's own limit ([`crate::planegit::SCAN_LIMIT`]).
pub(crate) const PROBE_MOST: u64 = crate::planegit::SCAN_LIMIT as u64;

/// Reads a diff of `paths` in `commit` (empty for the index being committed) again, as text.
type AsText<'a> = dyn FnMut(&str, &[String]) -> Result<String, String> + 'a;

/// **What git showed as binary that is text** (SQ-7), read again as text: a file a `binary` or
/// `-diff` attribute, or a diff driver that says `binary`, has git show as "Binary files …
/// differ" with no lines, whatever it holds.
///
/// Of the files up to [`PROBE_MOST`] bytes, only one whose first [`BINARY_PROBE`] bytes are text is
/// read further ([`blobs`]): they hold no NUL, or are text in UTF-16 ([`crate::planegit::utf16`]).
/// So a real binary file stays unread, an image a `.gitattributes` calls binary included.
///
/// - One an attribute turned binary (`git check-attr diff`) is shown again with `--text`
///   (`as_text`) and read as any diff is.
/// - Any other is one git calls binary by its own bytes, or by those of the file before it, and has
///   no lines to compare. It is read whole, and **what the file before it held is not what the
///   commit adds**: in `HEAD` for the index being committed, and in any parent for a commit. A file
///   before it that is not text was never read, so it excuses nothing.
///
/// `Err` is git failing to answer, which the caller refuses on.
fn shown_as_binary(
    repo: &Path,
    shown: &[ShownBinary],
    as_text: &mut AsText,
    new_text: &mut NewText,
) -> Result<Read, String> {
    let mut read = Read::default();
    if shown.is_empty() {
        return Ok(read);
    }
    let asked_in = |dir: &Path, args: &[&str]| -> Result<Vec<u8>, String> {
        let run = git::run_in_hook(dir, args, git::READ).map_err(|gone| gone.to_string())?;
        match run.code {
            Some(0) => Ok(run.out),
            None => Err("git took too long to show what a commit holds".to_owned()),
            Some(_) => Err(String::from_utf8_lossy(&run.err).trim().to_owned()),
        }
    };
    let asked = |args: &[&str]| asked_in(repo, args);
    // git names each file from the top of the work tree, which `repo` may be inside of; the
    // attributes are asked for from there.
    let top = String::from_utf8_lossy(&asked(&["rev-parse", "--show-toplevel"])?)
        .trim()
        .to_owned();
    let top = if top.is_empty() {
        repo
    } else {
        Path::new(&top)
    };
    // Which files an attribute shows as binary: its `diff` unset, or set to a driver's name.
    let mut names: Vec<&str> = shown.iter().map(|one| one.path.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    let mut turned = std::collections::HashSet::new();
    for chunk in names.chunks(256) {
        let mut args = vec!["check-attr", "-z", "diff", "--"];
        args.extend(chunk.iter().copied());
        let out = asked_in(top, &args)?;
        let fields: Vec<&[u8]> = out.split(|b| *b == 0).collect();
        for one in fields.chunks(3) {
            if let [path, _, value] = one
                && !matches!(*value, b"set" | b"unspecified")
            {
                turned.insert(String::from_utf8_lossy(path).into_owned());
            }
        }
    }
    let specs: Vec<String> = shown
        .iter()
        .map(|one| {
            if one.commit.is_empty() {
                format!(":0:{}", one.path)
            } else {
                format!("{}:{}", one.commit, one.path)
            }
        })
        .collect();
    let mut lined = Vec::new();
    let mut whole: Vec<(&ShownBinary, Read)> = Vec::new();
    let there = blobs(repo, &specs, &mut |at, bytes| {
        let one = &shown[at];
        if turned.contains(&one.path) && reads_as_text(&bytes) {
            lined.push(one);
            return;
        }
        let holds = in_whole_file(&one.path, &bytes);
        if !holds.found.is_empty() {
            whole.push((one, holds));
        }
    })?;
    if let Some(at) = there.iter().position(|there| !there) {
        return Err(format!(
            "git could not show {} as it would be published",
            shown[at].path
        ));
    }
    // What is text, by commit, in the order git showed it.
    let mut again: Vec<(String, Vec<String>)> = Vec::new();
    for one in lined {
        let paths = match again.iter_mut().find(|(commit, _)| *commit == one.commit) {
            Some((_, paths)) => paths,
            None => {
                again.push((one.commit.clone(), Vec::new()));
                &mut again.last_mut().expect("just pushed").1
            }
        };
        paths.push(format!(":(top,literal){}", one.path));
        if let Some(from) = &one.from {
            paths.push(format!(":(top,literal){from}"));
        }
    }
    for (commit, paths) in again {
        let diff = as_text(&commit, &paths)?;
        let mut more = in_diff(&diff, new_text)?;
        // Shown with `--text`, nothing is binary any more; were it, it is not read twice.
        more.binary.clear();
        read.append(more);
    }
    read.append(added_to_whole(repo, whole)?);
    Ok(read)
}

/// Of what each file of `whole` holds, what the file before it did not ([`shown_as_binary`]).
fn added_to_whole(repo: &Path, whole: Vec<(&ShownBinary, Read)>) -> Result<Read, String> {
    // Each earlier file, and which of `whole` it is before.
    let mut of = Vec::new();
    let mut specs = Vec::new();
    for (at, (one, _)) in whole.iter().enumerate() {
        let parents = if one.commit.is_empty() {
            vec!["HEAD".to_owned()]
        } else {
            // A commit whose parents git cannot say is read as adding all of it.
            parents_of(repo, &one.commit).unwrap_or_default()
        };
        for parent in parents {
            for path in [Some(&one.path), one.from.as_ref()].into_iter().flatten() {
                of.push(at);
                specs.push(format!("{parent}:{path}"));
            }
        }
    }
    let mut had = vec![std::collections::HashSet::new(); whole.len()];
    blobs(repo, &specs, &mut |at, bytes| {
        let found = in_whole_file("", &bytes).found;
        had[of[at]].extend(found.into_iter().map(|one| (one.rule, one.fingerprint)));
    })?;
    let mut read = Read::default();
    for ((_, mut holds), had) in whole.into_iter().zip(had) {
        holds.drop_where(|one| had.contains(&(one.rule, one.fingerprint.clone())));
        read.append(holds);
    }
    Ok(read)
}

/// **Reads the files `specs` name (`<commit>:<path>`, or `:0:<path>`) that are text**, handing
/// `each` the place of one in `specs` and its bytes, and answers which of them there are. One over
/// [`PROBE_MOST`] is not read. All of them are one git's to show, however many a push sends, and
/// past its first [`BINARY_PROBE`] bytes one that is not text is let go by unkept.
fn blobs(
    repo: &Path,
    specs: &[String],
    each: &mut (dyn FnMut(usize, Vec<u8>) + Send),
) -> Result<Vec<bool>, String> {
    use std::io::{BufRead as _, BufReader, Error, Read as _, copy, sink};
    if specs.is_empty() {
        return Ok(Vec::new());
    }
    let lines = |names: &[&str]| (names.join("\n") + "\n").into_bytes();
    // git is asked for one name a line, so a name that holds a line's end is asked for by its id.
    let mut by_id = Vec::new();
    for spec in specs.iter().filter(|spec| spec.contains('\n')) {
        let args = ["rev-parse", "--verify", "--quiet", spec];
        let run = git::run_in_hook(repo, &args, git::READ).map_err(|gone| gone.to_string())?;
        let id = String::from_utf8_lossy(&run.out).trim().to_owned();
        by_id.push((spec, if id.is_empty() { "0".repeat(40) } else { id }));
    }
    let names: Vec<&str> = specs
        .iter()
        .map(|spec| {
            by_id
                .iter()
                .find(|(named, _)| *named == spec)
                .map_or(spec.as_str(), |(_, id)| id.as_str())
        })
        .collect();
    let listed = git::read_in_hook(
        repo,
        &["cat-file", "--batch-check"],
        lines(&names),
        SHOWING_A_PUSH,
        |out| {
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        },
    )
    .map_err(|gone| gone.to_string())??;
    // `<id> blob <size>`, or the name asked for and `missing`.
    let sized = |line: &str| -> Option<(String, u64)> {
        let mut fields = line.split(' ');
        let (id, kind, size) = (fields.next()?, fields.next()?, fields.next()?);
        (kind == "blob" && fields.next().is_none())
            .then(|| size.parse().ok())
            .flatten()
            .map(|size| (id.to_owned(), size))
    };
    let found: Vec<Option<(String, u64)>> = listed.lines().map(sized).collect();
    if found.len() != specs.len() {
        return Err("git did not say how large each file is".to_owned());
    }
    let (places, ids): (Vec<usize>, Vec<&str>) = found
        .iter()
        .enumerate()
        .filter_map(|(at, one)| one.as_ref().map(|(id, size)| (at, id.as_str(), *size)))
        .filter(|(_, _, size)| *size <= PROBE_MOST)
        .map(|(at, id, _)| (at, id))
        .unzip();
    if !ids.is_empty() {
        git::read_in_hook(
            repo,
            &["cat-file", "--batch"],
            lines(&ids),
            SHOWING_A_PUSH,
            |out| {
                let mut out = BufReader::new(out);
                for at in places {
                    let mut header = String::new();
                    out.read_line(&mut header)?;
                    let (_, size) = sized(header.trim_end())
                        .ok_or_else(|| Error::other("git did not show a file it has"))?;
                    let mut bytes = Vec::new();
                    let probe = size.min(BINARY_PROBE as u64);
                    out.by_ref().take(probe).read_to_end(&mut bytes)?;
                    let mut rest = out.by_ref().take(size - probe);
                    let text = reads_as_text(&bytes) || crate::planegit::utf16(&bytes).is_some();
                    if text {
                        rest.read_to_end(&mut bytes)?;
                    } else {
                        copy(&mut rest, &mut sink())?;
                    }
                    // The line's end git writes after each.
                    out.read_exact(&mut [0])?;
                    if text {
                        each(at, bytes);
                    }
                }
                Ok(())
            },
        )
        .map_err(|gone| gone.to_string())??;
    }
    Ok(found.iter().map(Option::is_some).collect())
}

/// The marker [`pushed`] has git write in front of each commit's diff, so [`in_diff`] knows
/// which commit's files the unchanged lines around a change are read from.
const COMMIT_MARKER: &str = "purlis-commit ";

/// How many unchanged lines git shows around each change: git's own default, asked for by
/// number so a setting cannot change it. What a joined run reaches past them is read from the
/// file ([`NewText`]).
const CONTEXT: &str = "-U3";

/// What [`staged`] finds in a unified diff's text, or why the text could not be read — which the
/// caller refuses the commit on, since a file whose name could not be read is a file nobody
/// scanned.
///
/// Each added line as written and as it reads ([`on_line`]). Lines in a row that end in a
/// backslash are also read as one text (#1315): a TOML `"""` string joins such a line to the
/// next, so a credential split across them reads whole. **A run reaches across unchanged lines
/// too** (#1346): an unchanged line that joins the first added line of a change, and an
/// unchanged line an added line joins, are read with it — from the diff's context lines, and
/// past them from the file's new version (`new_text`), so the scan is still one pass. Only a
/// value that no single line shows, and that an added line holds part of or that a removal
/// joined, is taken from the joined text, named on the line it starts on. Each line is joined
/// into one text at most, what was seen is a set and the line a finding starts on is a binary
/// search, so the time grows with the diff and not with its square.
fn in_diff(diff: &str, new_text: &mut NewText) -> Result<Read, String> {
    let mut read = Read::default();
    let mut file = NewFile::default();
    let mut commit = String::new();
    let mut at = 0usize;
    let mut in_hunk = false;
    // Whether removed lines stand between the last new line and the next.
    let mut removed = false;
    let mut run = Joined::default();
    // The file the section git is showing names, from its `diff --git` line, and the names a
    // rename or a copy gives it: what a "Binary files … differ" line, which names none
    // exactly, is about.
    let mut section: Option<String> = None;
    let mut section_from: Option<String> = None;
    for line in diff.lines() {
        if let Some(next) = line.strip_prefix(COMMIT_MARKER) {
            file.end(&mut run, &mut read, at, &commit, new_text)?;
            commit = next.trim().to_owned();
            in_hunk = false;
            continue;
        }
        if !in_hunk {
            if let Some(header) = line.strip_prefix("diff --git ") {
                section = header_path(header);
                section_from = None;
            } else if let Some(to) = line
                .strip_prefix("rename to ")
                .or_else(|| line.strip_prefix("copy to "))
            {
                section = Some(named(to)?);
            } else if let Some(from) = line
                .strip_prefix("rename from ")
                .or_else(|| line.strip_prefix("copy from "))
            {
                section_from = Some(named(from)?);
            } else if line.starts_with("Binary files ") && line.ends_with(" differ") {
                // A deletion publishes nothing.
                if !line.ends_with(" and /dev/null differ") {
                    let Some(path) = section.clone() else {
                        return Err(format!(
                            "a file header git wrote could not be read: {line:?}"
                        ));
                    };
                    read.binary.push(ShownBinary {
                        commit: commit.clone(),
                        path,
                        from: section_from.clone(),
                    });
                }
                continue;
            }
        }
        let added = if in_hunk {
            line.strip_prefix('+')
        } else {
            None
        };
        let unchanged = if in_hunk {
            line.strip_prefix(' ')
        } else {
            None
        };
        if line.starts_with("diff --git ") {
            file.end(&mut run, &mut read, at, &commit, new_text)?;
            in_hunk = false;
        } else if !in_hunk && let Some(new) = line.strip_prefix("+++ ") {
            file.path = new_path(new)?;
        } else if let Some(hunk) = line.strip_prefix("@@ ") {
            let start = hunk
                .split_whitespace()
                .find_map(|part| part.strip_prefix('+'))
                .and_then(|new| new.split(',').next())
                .and_then(|start| start.parse().ok())
                .ok_or_else(|| format!("a hunk header git wrote could not be read: {line:?}"))?;
            // The unchanged lines between the last change and this one, while a run is open.
            if in_hunk {
                file.fill(&mut run, &mut read, at, start, &commit, new_text)?;
            }
            if !run.open {
                run.flush(&mut read);
            }
            in_hunk = true;
            removed = false;
            at = start;
            file.hunk_start = start;
            file.hunk.clear();
        } else if let Some(added) = added {
            let Some(path) = file.path.clone() else {
                return Err("git showed added lines with no file named for them".to_owned());
            };
            let found = on_line(added);
            let first = read.found.len();
            for (leak, value, twin) in &found {
                read.found.push(Finding {
                    path: path.clone(),
                    line: at,
                    rule: leak.rule,
                    kind: leak.kind,
                    masked: secretshape::masked_value(leak.rule, value),
                    fingerprint: scanallow::fingerprint(value),
                });
                read.twin.push(twin.map(|other| first + other));
            }
            let seen = found.into_iter().map(|(leak, value, _)| (leak.rule, value));
            if file.of_a_key.is_empty() {
                file.first = first;
            }
            file.shows(added);
            if file.may_be_of_a_key(added) {
                file.of_a_key.push(at);
            }
            file.step(
                &mut run,
                &mut read,
                at,
                added,
                Part::Added,
                seen,
                &commit,
                new_text,
            )?;
            removed = false;
            at += 1;
        } else if let Some(unchanged) = unchanged {
            let part = if removed { Part::Seam } else { Part::Unchanged };
            file.shows(unchanged);
            file.step(
                &mut run,
                &mut read,
                at,
                unchanged,
                part,
                None.into_iter(),
                &commit,
                new_text,
            )?;
            // A removal joins the lines on either side of it, and blank lines read as nothing
            // in a join: the seam is the first line after it that is not blank.
            removed = removed && is_blank(unchanged);
            at += 1;
        } else if in_hunk && line.starts_with('-') {
            removed = true;
        }
    }
    file.end(&mut run, &mut read, at, &commit, new_text)?;
    Ok(read)
}

/// What [`in_diff`] keeps of the file it is reading: its name, the new lines of the hunk it is
/// in, and — read only when a run reaches past those — the file's whole new text.
#[derive(Default)]
struct NewFile {
    path: Option<String>,
    /// The new line the hunk starts on, and its new lines so far, from there.
    hunk_start: usize,
    hunk: Vec<String>,
    /// The file's new lines, once a run has needed one the diff does not show.
    lines: Option<Vec<String>>,
    /// The added lines that may be of a private key ([`secretshape::may_be_of_a_key`]), in
    /// order, and where in the findings the first of them stood.
    of_a_key: Vec<usize>,
    first: usize,
    /// Whether a new line so far may be a private key's header.
    header: bool,
}

impl NewFile {
    /// The text of new line `n` (from 1), or `None` past either end of the file.
    fn line(
        &mut self,
        n: usize,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<Option<String>, String> {
        if n == 0 {
            return Ok(None);
        }
        if let Some(shown) = n
            .checked_sub(self.hunk_start)
            .and_then(|i| self.hunk.get(i))
        {
            return Ok(Some(shown.clone()));
        }
        let Some(path) = &self.path else {
            return Ok(None);
        };
        if self.lines.is_none() {
            self.lines = Some(new_text(commit, path)?.lines().map(str::to_owned).collect());
        }
        Ok(self
            .lines
            .as_ref()
            .and_then(|lines| lines.get(n - 1))
            .cloned())
    }

    /// Whether new line `n`, `text`, which the change adds, may be of a private key. **A key's
    /// header stands above its material**: where the diff shows the file from its first line and
    /// no header is among the lines so far, material alone is of no key, and the file is not read.
    fn may_be_of_a_key(&self, text: &str) -> bool {
        (self.header || self.hunk_start > 1) && secretshape::may_be_of_a_key(text)
    }

    /// New line `text` of the hunk, kept.
    fn shows(&mut self, text: &str) {
        self.header |= text.contains("PRIVATE KEY");
        self.hunk.push(text.to_owned());
    }

    /// The private keys the change adds a line of, into `read`: read from the file's new text,
    /// since a diff can show a key's header without its material, or new material under a header
    /// that was there. The file is read only when an added line may be of a key.
    fn keys(
        &mut self,
        read: &mut Read,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<(), String> {
        let Some(path) = self.path.clone().filter(|_| !self.of_a_key.is_empty()) else {
            return Ok(());
        };
        let text = match &self.lines {
            Some(lines) => lines.join("\n"),
            None => new_text(commit, &path)?,
        };
        let added = &self.of_a_key;
        keys_of(read, self.first, &path, &text, |key| {
            // The first added line at or past the header is on the key, or none is.
            let at = added.partition_point(|line| line < key.lines.start());
            added.get(at).is_some_and(|line| key.lines.contains(line))
        });
        Ok(())
    }

    /// Line `n`, a new line that is `part`, into `run`: joined to it while the run is open,
    /// and otherwise, for a line this change adds or a removal makes adjacent, after the
    /// unchanged lines before it that join it ([`NewFile::joining_before`]).
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        run: &mut Joined,
        read: &mut Read,
        n: usize,
        text: &str,
        part: Part,
        seen: impl Iterator<Item = (&'static str, String)>,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if !run.open {
            run.flush(read);
            if part == Part::Unchanged {
                return Ok(());
            }
            // A blank line adds no character to what a join reads, and a removal in front of
            // one moves the seam to the next line that is not ([`in_diff`]). Looking back only
            // from a line that is not blank keeps each look over lines no other look covers.
            let before = if is_blank(text) {
                Vec::new()
            } else {
                self.joining_before(n, commit, new_text)?
            };
            for (k, before) in before {
                run.push(&path, k, &before, Part::Unchanged, seen_alone(&before));
            }
        }
        match part {
            Part::Added => run.push(&path, n, text, part, seen),
            _ => run.push(&path, n, text, part, seen_alone(text)),
        }
        if !run.open {
            run.flush(read);
        }
        Ok(())
    }

    /// The unchanged lines before new line `n` that join it, in order: each that ends in a
    /// backslash, with the blank lines after it that the join swallows.
    fn joining_before(
        &mut self,
        n: usize,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<Vec<(usize, String)>, String> {
        let mut joining = Vec::new();
        let mut blanks = Vec::new();
        let mut k = n;
        while k > 1 {
            k -= 1;
            let Some(text) = self.line(k, commit, new_text)? else {
                break;
            };
            if is_blank(&text) {
                blanks.push((k, text));
            } else if secretshape::joins_the_next_line(&text) {
                joining.append(&mut blanks);
                joining.push((k, text));
            } else {
                break;
            }
        }
        joining.reverse();
        Ok(joining)
    }

    /// The unchanged lines from `from` up to `to` (not included), into `run` while it is open.
    fn fill(
        &mut self,
        run: &mut Joined,
        read: &mut Read,
        from: usize,
        to: usize,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<(), String> {
        let mut k = from;
        while run.open && k < to {
            let Some(text) = self.line(k, commit, new_text)? else {
                break;
            };
            self.step(
                run,
                read,
                k,
                &text,
                Part::Unchanged,
                None.into_iter(),
                commit,
                new_text,
            )?;
            k += 1;
        }
        Ok(())
    }

    /// The end of the file's diff: the unchanged lines after the last change, from `at`, into
    /// `run` while it is open; then what it found, and a fresh start for the next file.
    fn end(
        &mut self,
        run: &mut Joined,
        read: &mut Read,
        at: usize,
        commit: &str,
        new_text: &mut NewText,
    ) -> Result<(), String> {
        self.fill(run, read, at, usize::MAX, commit, new_text)?;
        run.flush(read);
        self.keys(read, commit, new_text)?;
        *self = NewFile::default();
        Ok(())
    }
}

/// Whether a line is blanks only: one a line-ending backslash swallows on its way to the next.
fn is_blank(line: &str) -> bool {
    line.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r'))
}

/// What a line shows on its own, as written and as it reads, by rule and value: so a value an
/// unchanged line already showed is not taken from a run it is joined into.
fn seen_alone(text: &str) -> std::vec::IntoIter<(&'static str, String)> {
    on_line(text)
        .into_iter()
        .map(|(leak, value, _)| (leak.rule, value))
        .collect::<Vec<_>>()
        .into_iter()
}

/// What `added` holds as written, then what it spells through its escapes, in the order they
/// stand on the line: each with its value, and — for one read as written — the index of the
/// finding its escapes make it (see [`Read::twin`]). A private key as written is left out: its
/// line shows its header and not whose key it is, so the whole text is asked ([`keys_of`]).
fn on_line(added: &str) -> Vec<(secretshape::Leak, String, Option<usize>)> {
    let mut found: Vec<(secretshape::Leak, String, bool)> = secretshape::leaks(added)
        .into_iter()
        .filter(|leak| leak.rule != secretshape::PRIVATE_KEY)
        .map(|leak| {
            let value = secretshape::value_of(added, &leak);
            (leak, value, false)
        })
        .chain(
            secretshape::escaped_leaks(added)
                .into_iter()
                .map(|(leak, value)| (leak, value, true)),
        )
        .collect();
    found.sort_by_key(|(leak, ..)| leak.span.start);
    // One value read two ways ends where the line ends it either way: the escape is in front.
    // Looked up by where each ends, so a line of many findings is still read in one pass.
    let spelled: std::collections::HashMap<(&str, usize), usize> = found
        .iter()
        .enumerate()
        .filter(|(_, (.., escaped))| *escaped)
        .map(|(at, (leak, ..))| ((leak.rule, leak.span.end), at))
        .collect();
    let twin = |(leak, value, escaped): &(secretshape::Leak, String, bool)| {
        if *escaped {
            return None;
        }
        spelled
            .get(&(leak.rule, leak.span.end))
            .copied()
            .filter(|at| {
                let other = &found[*at].1;
                value.ends_with(other.as_str()) || other.ends_with(value.as_str())
            })
    };
    let twins: Vec<Option<usize>> = found.iter().map(twin).collect();
    found
        .into_iter()
        .zip(twins)
        .map(|((leak, value, _), twin)| (leak, value, twin))
        .collect()
}

/// The private keys `text` holds as written that `of` picks, into `read` as findings at `path`:
/// each by the fingerprint of its material, as the save names it, so one allowlist entry
/// answers for one key in every scan. One already found from `first` on, through its line's
/// escapes, is not named again.
fn keys_of(
    read: &mut Read,
    first: usize,
    path: &str,
    text: &str,
    of: impl Fn(&secretshape::PrivateKey) -> bool,
) {
    for key in secretshape::private_keys(text).iter().filter(|key| of(key)) {
        let fingerprint = key.fingerprint();
        if read.found[first..]
            .iter()
            .any(|one| one.fingerprint == fingerprint && one.path == path)
        {
            continue;
        }
        read.found.push(Finding {
            path: path.to_owned(),
            line: *key.lines.start(),
            rule: key.rule,
            kind: key.kind,
            masked: secretshape::masked_value(key.rule, ""),
            fingerprint,
        });
        read.twin.push(None);
    }
}

/// What a line of a joined run is to the change being scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// A line the change adds.
    Added,
    /// An unchanged line that removed lines stood in front of: the change joins it to the line
    /// before.
    Seam,
    /// An unchanged line, with the line before it as it was.
    Unchanged,
}

/// Lines in a row, each but the last ending in a backslash (or blank, after one that does),
/// read as one text.
#[derive(Default)]
struct Joined {
    path: String,
    /// The file line each joined line is, where it starts in `text`, and what it is to the
    /// change.
    starts: Vec<(usize, usize, Part)>,
    text: String,
    /// What the lines showed one at a time, by rule and value: a set, so many lines of many
    /// values are still read in one pass.
    seen: std::collections::HashSet<(&'static str, String)>,
    /// Whether the last line pushed joins the next: one that ends in a backslash, or a blank
    /// line inside a run, which TOML's line-ending backslash swallows up to the next that is
    /// not.
    open: bool,
}

impl Joined {
    fn push(
        &mut self,
        path: &str,
        line: usize,
        text: &str,
        part: Part,
        seen: impl Iterator<Item = (&'static str, String)>,
    ) {
        if self.starts.is_empty() {
            self.path = path.to_owned();
        } else {
            self.text.push('\n');
        }
        self.starts.push((line, self.text.len(), part));
        self.text.push_str(text);
        self.seen.extend(seen);
        self.open =
            secretshape::joins_the_next_line(text) || (is_blank(text) && self.starts.len() > 1);
    }

    /// Whether `span` of the text is part of the change: it holds part of an added line, or it
    /// crosses into a line a removal joined to the one before.
    fn changed(&self, span: &std::ops::Range<usize>) -> bool {
        self.starts.iter().enumerate().any(|(i, (_, start, part))| {
            let end = self
                .starts
                .get(i + 1)
                .map_or(self.text.len(), |(_, next, _)| next - 1);
            match part {
                Part::Added => span.start < end.max(start + 1) && span.end > *start,
                Part::Seam => span.start < *start && span.end > *start,
                Part::Unchanged => false,
            }
        })
    }

    /// What only the joined text shows, and the change holds part of, into `read`; then start
    /// again.
    fn flush(&mut self, read: &mut Read) {
        let joined = std::mem::take(self);
        if joined.starts.len() < 2 {
            return;
        }
        for (leak, value) in secretshape::escaped_leaks(&joined.text) {
            if joined.seen.contains(&(leak.rule, value.clone())) || !joined.changed(&leak.span) {
                continue;
            }
            // The last line that starts at or before it: `starts` is in order.
            let after = joined
                .starts
                .partition_point(|(_, start, _)| *start <= leak.span.start);
            let line = joined.starts[after.saturating_sub(1)].0;
            read.found.push(Finding {
                path: joined.path.clone(),
                line,
                rule: leak.rule,
                kind: leak.kind,
                masked: secretshape::masked_value(leak.rule, &value),
                fingerprint: scanallow::fingerprint(&value),
            });
            read.twin.push(None);
        }
    }
}

/// The file a `+++ ` header names: `b/<path>`, or git's C-quoted `"b/<path>"` for a name
/// holding a quote, a backslash, a control character or (with `core.quotePath` off) nothing
/// else; `None` for `/dev/null`, a deletion. Anything else is an error.
///
/// git ends a name that holds a space with a tab (`diff.c`, so `patch` can find where the name
/// stops); that one tab is not part of the name.
fn new_path(header: &str) -> Result<Option<String>, String> {
    let header = header.strip_suffix('\t').unwrap_or(header);
    if header == "/dev/null" {
        return Ok(None);
    }
    let name = if header.starts_with('"') {
        unquoted(header)
            .ok_or_else(|| format!("a file name git quoted could not be read: {header:?}"))?
    } else {
        header.to_owned()
    };
    name.strip_prefix("b/")
        .map(|path| Some(path.to_owned()))
        .ok_or_else(|| format!("a file header git wrote could not be read: {header:?}"))
}

/// A name as git writes it after `rename to ` and its kin: as it is, or C-quoted.
fn named(name: &str) -> Result<String, String> {
    if name.starts_with('"') {
        unquoted(name).ok_or_else(|| format!("a file name git quoted could not be read: {name:?}"))
    } else {
        Ok(name.to_owned())
    }
}

/// The file a `diff --git a/<name> b/<name>` line names, where both sides name the same file
/// — every section but a rename's or a copy's, whose own lines name the file instead. `None`
/// where the two sides differ, or a side cannot be read.
fn header_path(header: &str) -> Option<String> {
    let (old, new) = if header.starts_with('"') {
        // The first quoted name ends at the first quote no backslash escapes.
        let bytes = header.as_bytes();
        let mut at = 1;
        while at < bytes.len() && bytes[at] != b'"' {
            at += if bytes[at] == b'\\' { 2 } else { 1 };
        }
        let old = unquoted(header.get(..=at)?)?;
        let new = header.get(at + 1..)?.strip_prefix(' ')?;
        (old, named(new).ok()?)
    } else {
        // `a/<name> b/<name>`: the one split where both halves name one file.
        let half = header.len().checked_sub(1)? / 2;
        let (old, new) = (header.get(..half)?, header.get(half + 1..)?);
        if header.as_bytes().get(half) != Some(&b' ') {
            return None;
        }
        (old.to_owned(), new.to_owned())
    };
    let old = old.strip_prefix("a/")?;
    let new = new.strip_prefix("b/")?;
    (old == new).then(|| new.to_owned())
}

/// git's C-quoted name, unquoted (`quote.c`'s `unquote_c_style`): `\"`, `\\`, `\a` `\b` `\t`
/// `\n` `\v` `\f` `\r`, and three octal digits for any other byte. `None` for anything that is
/// not exactly one such quoted string.
fn unquoted(quoted: &str) -> Option<String> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    let mut bytes = Vec::with_capacity(inner.len());
    let mut rest = inner.as_bytes().iter().copied();
    while let Some(byte) = rest.next() {
        match byte {
            b'"' => return None,
            b'\\' => {
                let escaped = rest.next()?;
                bytes.push(match escaped {
                    b'"' => b'"',
                    b'\\' => b'\\',
                    b'a' => 0x07,
                    b'b' => 0x08,
                    b't' => b'\t',
                    b'n' => b'\n',
                    b'v' => 0x0b,
                    b'f' => 0x0c,
                    b'r' => b'\r',
                    b'0'..=b'3' => {
                        let (two, three) = (rest.next()?, rest.next()?);
                        let digit = |d: u8| (b'0'..=b'7').contains(&d).then(|| d - b'0');
                        (escaped - b'0') * 64 + digit(two)? * 8 + digit(three)?
                    }
                    _ => return None,
                });
            }
            other => bytes.push(other),
        }
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// What a chat's commit that changes the allowlist is refused with.
pub const ALLOWLIST_REFUSAL: &str = "purlis: commit refused — it changes .charter-scan-allow.toml, the \
     scan's allowlist, which only a commit made outside a chat may change. Take the file out of \
     the commit (`git restore --staged .charter-scan-allow.toml`); the operator reviews and \
     commits an entry. Do not use --no-verify; the operator has been told.\n";

/// What a chat's commit is refused with where it stages a change to what chats run under that
/// the project's file in the working tree does not hold (#1464).
/// **The family a finding's rule is in** (Q308a): a credential's is `guards.credential`, the
/// token scan on commit and push; personal data's is `guards.save`.
pub fn family_of(rule: &str) -> crate::enforcement::Family {
    if crate::secretshape::is_personal(rule) {
        crate::enforcement::Family::GuardsSave
    } else {
        crate::enforcement::Family::GuardsCredential
    }
}

/// **`refused` as the project's `[policy]` runs each finding's family** (Q308, Q308a): a finding
/// of an enforced family stays refused; one whose family logs is let through and recorded for
/// chat `chat` in the project at `root`, by its rule alone (never its path or value); one whose
/// family is off is let through. What the allowlist and the runs-under checks refuse is no
/// family's: they keep the scan and the policy themselves out of a chat's reach.
pub fn under_policy(
    refused: &mut Vec<Finding>,
    root: &Path,
    chat: Option<&str>,
    policy: &crate::enforcement::Resolved,
) {
    refused.retain(|finding| {
        let family = family_of(finding.rule);
        crate::enforcement::judged(
            root,
            chat,
            family,
            policy.mode(family),
            finding.rule,
            None,
            (),
        )
        .is_some()
    });
}

pub const RUNS_UNDER_REFUSAL: &str = "purlis: commit refused — it stages a version of the \
     project's file (purlis.toml) whose [sandbox], [chat_env], [dispatch], [policy] or \
     [merge_lineage] tables differ from the file in the working tree, or one purlis cannot read \
     as a regular file. A chat never changes what chats run under, who may dispatch to whom, \
     which refusals run, or how far below it a request it merges may come from. Take it out of \
     the commit (`git restore --staged <the file>`), or stage the file as it is. Do not use --no-verify; \
     the operator has been told.\n";

/// What a chat's push of a range that changes the allowlist is refused with.
pub const PUSH_ALLOWLIST_REFUSAL: &str = "purlis: push refused — it would publish a change to \
     the scan's allowlist (.purlis-scan-allow.toml, or .charter-scan-allow.toml as it was \
     once named) beyond what the remote already has. The operator pushes an allowlist change \
     themselves. Do not use --no-verify; the operator has been told.\n";

/// The most findings a refusal lists; the rest are counted.
const LISTED: usize = 20;

/// What a refusal stops: a chat's commit, at `pre-commit` or `pre-merge-commit`, or its push,
/// at `pre-push`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Commit,
    Push,
}

impl Stopped {
    fn word(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Push => "push",
        }
    }
}

/// What the commit or push is refused with, on standard error: every finding, masked.
pub fn refusal(stopped: Stopped, found: &[Finding]) -> String {
    let mut out = format!(
        "purlis: {} refused — it would publish what looks like a secret or personal data:\n",
        stopped.word()
    );
    for finding in found.iter().take(LISTED) {
        out.push_str(&format!("  {}\n", one_line(finding)));
    }
    if found.len() > LISTED {
        out.push_str(&format!("  … and {} more\n", found.len() - LISTED));
    }
    out.push_str(match stopped {
        Stopped::Commit => "Take it out of the change and commit again. ",
        Stopped::Push => {
            "It is in a commit the push would send, which the commit scan never saw. Take it out \
             of that commit's history before pushing (amend it, or rebase and edit the commit \
             that added it), and if it is a live credential, revoke it: removing it from the \
             files alone leaves it in history. "
        }
    });
    out.push_str(
        "A credential belongs in a vault (`purlis secret`), and personal data does not belong \
         in a repository. If a finding is not what it looks like, `purlis scan --explain` names \
         its rule and the entry that would let it through; tell the operator, who adds it to \
         .charter-scan-allow.toml in a commit of their own. Do not use --no-verify; the \
         operator has been told.\n",
    );
    out
}

/// What the app's needs-you item says about a refusal in `repo`: what was stopped, the
/// repository's name and the first finding, masked, with how many more there are.
pub fn summary(stopped: Stopped, repo: &Path, found: &[Finding]) -> String {
    let name = repo.file_name().map_or_else(
        || repo.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let first = found.first().map(one_line).unwrap_or_default();
    let what = stopped.word();
    match found.len() {
        0 | 1 => format!("{what} refused in {name}: {first}"),
        n => format!("{what} refused in {name}: {first} (and {} more)", n - 1),
    }
}

/// One finding as a line: where, what, and the value masked.
pub fn one_line(finding: &Finding) -> String {
    format!(
        "{}:{}  {}  {}",
        finding.path, finding.line, finding.kind, finding.masked
    )
}

#[cfg(test)]
mod policy_tests {
    //! **The scan's findings run as `[policy]` says** (Q308a): a credential's under
    //! `guards.credential`, personal data's under `guards.save`.
    use super::*;
    use crate::enforcement::{Family, Mode, Resolved};

    const CHAT: &str = "01JABCDEFGHJKMNPQRSTVWXYZ0";

    fn finding(rule: &'static str) -> Finding {
        Finding {
            path: "notes.md".to_owned(),
            line: 1,
            rule,
            kind: "a value",
            masked: "abcd…".to_owned(),
            fingerprint: "f".to_owned(),
        }
    }

    /// Every family enforced but `family`, which runs at `mode`.
    fn policy(family: Family, mode: Mode) -> Resolved {
        Resolved::parse(&format!("{}={}", family.key(), mode.word()))
    }

    /// A credential's rule (any rule that is not personal data) and personal data's.
    fn the_two() -> [(Family, &'static str); 2] {
        [
            (Family::GuardsCredential, "github-pat"),
            (Family::GuardsSave, "email"),
        ]
    }

    #[test]
    fn each_finding_is_in_its_family() {
        for (family, rule) in the_two() {
            assert_eq!(family_of(rule), family, "{rule}");
        }
    }

    #[test]
    fn an_enforced_finding_stays_refused() {
        let root = tempfile::tempdir().expect("a folder");
        for (family, rule) in the_two() {
            let mut refused = vec![finding(rule)];
            under_policy(
                &mut refused,
                root.path(),
                Some(CHAT),
                &policy(family, Mode::Enforce),
            );
            assert_eq!(refused.len(), 1, "{}", family.key());
        }
        assert!(crate::enforcement::read_log(root.path(), CHAT).is_empty());
    }

    #[test]
    fn a_logged_finding_is_let_through_and_recorded_by_its_rule_alone() {
        for (family, rule) in the_two() {
            let root = tempfile::tempdir().expect("a folder");
            let mut refused = vec![finding(rule)];
            under_policy(
                &mut refused,
                root.path(),
                Some(CHAT),
                &policy(family, Mode::Log),
            );
            assert!(refused.is_empty(), "{}", family.key());
            let log = crate::enforcement::read_log(root.path(), CHAT);
            assert_eq!(log.len(), 1, "{}", family.key());
            assert_eq!(log[0].rule, rule);
            assert_eq!(log[0].family, family.key());
            assert_eq!(log[0].host, None);
        }
    }

    #[test]
    fn a_finding_whose_family_is_off_is_let_through_with_no_line() {
        let root = tempfile::tempdir().expect("a folder");
        for (family, rule) in the_two() {
            let mut refused = vec![finding(rule)];
            under_policy(
                &mut refused,
                root.path(),
                Some(CHAT),
                &policy(family, Mode::Off),
            );
            assert!(refused.is_empty(), "{}", family.key());
        }
        assert!(crate::enforcement::read_log(root.path(), CHAT).is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgit;

    /// A repository whose git directory sits beside its work tree, as a branch's does — and
    /// which a sandbox that keeps `.git/config` from being written can still make.
    fn repo() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let repo = base.join("work");
        let made = testgit::run(
            &base,
            &[
                "init",
                "-q",
                "-b",
                "main",
                "--separate-git-dir",
                &base.join("work.git").display().to_string(),
                &repo.display().to_string(),
            ],
        );
        assert!(made.ok(), "{}", made.err);
        testgit::run(&repo, &["config", "user.name", "t"]);
        testgit::run(&repo, &["config", "user.email", "t@example.invalid"]);
        (dir, repo)
    }

    fn key() -> String {
        ["ghp", "_0123456789abcdefABCDEF"].concat()
    }

    #[test]
    fn a_planted_key_and_email_in_the_staged_diff_are_found_masked_with_path_and_line() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("app.py"), "print('hi')\n").unwrap();
        testgit::run(&repo, &["add", "app.py"]);
        testgit::run(&repo, &["commit", "-q", "-m", "one"]);
        std::fs::write(
            repo.join("app.py"),
            format!(
                "print('hi')\nTOKEN = '{}'\nOWNER = 'ada@lovelace.dev'\n",
                key()
            ),
        )
        .unwrap();
        testgit::run(&repo, &["add", "app.py"]);

        let found = staged(&repo).unwrap();
        assert_eq!(
            found,
            vec![
                Finding {
                    path: "app.py".into(),
                    line: 2,
                    rule: "forge-token",
                    kind: "a token by its forge's prefix",
                    masked: "ghp_**********************".into(),
                    fingerprint: scanallow::fingerprint(&key()),
                },
                Finding {
                    path: "app.py".into(),
                    line: 3,
                    rule: "email",
                    kind: "an email address",
                    masked: "ad**************".into(),
                    fingerprint: scanallow::fingerprint("ada@lovelace.dev"),
                },
            ]
        );
        let said = refusal(Stopped::Commit, &found);
        assert!(
            !said.contains(&key()) && !said.contains("ada@lovelace.dev"),
            "{said}"
        );
        assert!(
            said.contains("app.py:2") && said.contains("app.py:3"),
            "{said}"
        );
    }

    #[test]
    fn only_added_lines_count_and_a_clean_diff_finds_nothing() {
        let (_dir, repo) = repo();
        // Already committed, and removed: neither is this commit publishing it.
        std::fs::write(repo.join("old.txt"), format!("{}\nkeep\n", key())).unwrap();
        std::fs::write(repo.join("owners"), "ada@lovelace.dev\n").unwrap();
        testgit::run(&repo, &["add", "."]);
        testgit::run(&repo, &["commit", "-q", "-m", "one"]);
        std::fs::write(repo.join("old.txt"), "keep\n").unwrap();
        std::fs::write(repo.join("owners"), "ada@lovelace.dev\nplain\n").unwrap();
        testgit::run(&repo, &["add", "."]);
        assert_eq!(staged(&repo).unwrap(), Vec::new());
    }

    #[test]
    fn a_new_file_and_a_binary_file_are_read_as_git_shows_them() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("new.env"), format!("\n\nX={}\n", key())).unwrap();
        std::fs::write(repo.join("blob.bin"), b"\0\0ada@lovelace.dev\0").unwrap();
        testgit::run(&repo, &["add", "."]);
        let found = staged(&repo).unwrap();
        assert_eq!(
            found
                .iter()
                .map(|f| (f.path.as_str(), f.line))
                .collect::<Vec<_>>(),
            vec![("new.env", 3)]
        );
    }

    #[test]
    fn a_file_whose_name_git_quotes_is_scanned_under_its_own_name() {
        let (_dir, repo) = repo();
        for name in [
            "say \"hi\".txt",
            "tab\there.txt",
            "back\\slash.txt",
            "plain space.txt",
        ] {
            std::fs::write(repo.join(name), format!("{}\n", key())).unwrap();
        }
        testgit::run(&repo, &["add", "."]);

        let mut named: Vec<String> = staged(&repo).unwrap().into_iter().map(|f| f.path).collect();
        named.sort();

        assert_eq!(
            named,
            [
                "back\\slash.txt",
                "plain space.txt",
                "say \"hi\".txt",
                "tab\there.txt"
            ]
        );
    }

    /// [`in_diff`] of a diff that shows every line a run reaches: reading the file's new text
    /// refuses.
    fn in_diff_alone(diff: &str) -> Result<Read, String> {
        in_diff(diff, &mut |_, _| {
            Err("this diff was to be read alone".to_owned())
        })
    }

    /// A diff of `path` whose hunks are `(new start, lines)`, each line `+`, `-` or ` ` and its
    /// text.
    fn hunks(path: &str, hunks: &[(usize, &[(char, &str)])]) -> String {
        let mut diff = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n");
        for (start, lines) in hunks {
            diff.push_str(&format!("@@ -{start} +{start} @@\n"));
            for (sign, text) in *lines {
                diff.push(*sign);
                diff.push_str(text);
                diff.push('\n');
            }
        }
        diff
    }

    /// #1346: an unchanged line that joins the first added line, and one the last added line
    /// joins, are read with the change — from the diff's context lines.
    #[test]
    fn a_credential_completed_across_an_unchanged_neighbour_is_found() {
        let token = crate::secretshape::escaped::token();
        let (head, tail) = (
            format!("note = \"\"\"{}\\", &token[..8]),
            format!("    {}\"\"\"", &token[8..]),
        );
        for lines in [
            [
                (' ', "[deploy]"),
                (' ', head.as_str()),
                ('+', tail.as_str()),
            ],
            [
                (' ', "[deploy]"),
                ('+', head.as_str()),
                (' ', tail.as_str()),
            ],
        ] {
            let found = in_diff_alone(&hunks("deploy/settings", &[(1, &lines)]))
                .unwrap()
                .found;
            assert_eq!(found.len(), 1, "{lines:?}: {found:?}");
            assert_eq!((found[0].line, found[0].rule), (2, "forge-token"));
            assert_eq!(found[0].fingerprint, scanallow::fingerprint(&token));
        }
        // A removal that makes the two halves neighbours publishes the joined value too.
        let seam = [(' ', head.as_str()), ('-', "old"), (' ', tail.as_str())];
        let found = in_diff_alone(&hunks("deploy/settings", &[(1, &seam)]))
            .unwrap()
            .found;
        assert_eq!(found.len(), 1, "{found:?}");
        // A removal in front of blank lines joins what is on either side of them.
        let blanks = [
            (' ', head.as_str()),
            ('-', "old"),
            (' ', ""),
            (' ', " \t"),
            (' ', tail.as_str()),
        ];
        let found = in_diff_alone(&hunks("deploy/settings", &[(1, &blanks)]))
            .unwrap()
            .found;
        assert_eq!(found.len(), 1, "{found:?}");
        // Both halves unchanged, and nothing between them removed: nothing this change
        // publishes.
        let before = [
            (' ', head.as_str()),
            (' ', tail.as_str()),
            ('+', "note = 1"),
        ];
        assert_eq!(
            in_diff_alone(&hunks("deploy/settings", &[(1, &before)]))
                .unwrap()
                .found,
            Vec::new()
        );
    }

    /// #1346: past the diff's context lines, the lines a run reaches are read from the file's
    /// new version, and only when a run reaches them.
    #[test]
    fn a_run_past_the_context_lines_reads_the_new_file_and_only_then() {
        let token = crate::secretshape::escaped::token();
        // Line 2 opens the run, lines 3-6 are blank, line 7 carries it on, line 8 is added:
        // the diff shows lines 5-8.
        let mid = format!("    {}\\", &token[4..10]);
        let tail = format!("{}\"\"\"", &token[10..]);
        let file = format!(
            "[deploy]\nnote = \"\"\"{}\\\n\n\n\n\n{mid}\n{tail}\nend = 1\n",
            &token[..4]
        );
        let lines = [
            (' ', ""),
            (' ', ""),
            (' ', mid.as_str()),
            ('+', tail.as_str()),
        ];
        let diff = hunks("deploy/settings", &[(5, &lines)]);
        let mut asked = Vec::new();
        let found = in_diff(&diff, &mut |commit, path| {
            asked.push((commit.to_owned(), path.to_owned()));
            Ok(file.clone())
        })
        .unwrap()
        .found;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].line, found[0].rule), (2, "forge-token"));
        assert_eq!(asked, [(String::new(), "deploy/settings".to_owned())]);
        // A change no unchanged line joins asks for no file.
        let plain = hunks("a.txt", &[(4, &[(' ', "a"), ('+', "b"), (' ', "c")])]);
        let read = in_diff(&plain, &mut |_, _| panic!("read a file it did not need"));
        assert_eq!(read.unwrap().found, Vec::new());
        // A file that could not be read refuses rather than skips.
        let refused = in_diff(&diff, &mut |_, _| Err("gone".to_owned()));
        assert!(refused.is_err());
    }

    /// #1346: each look back over the lines before a change covers lines no other look does, so
    /// many changes among long runs of blank lines still read in one pass.
    #[test]
    fn many_changes_among_blank_lines_read_in_linear_time() {
        const GAP: usize = 64;
        crate::lineartime::reads_in_linear_time(1 << 10, |changes| {
            let mut file = String::new();
            let mut diff = String::from("diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n");
            for i in 0..changes {
                file.push_str(&"\n".repeat(GAP));
                let at = (i + 1) * (GAP + 1);
                file.push_str(&format!("line {i}\n"));
                diff.push_str(&format!("@@ -{at},0 +{at} @@\n+line {i}\n"));
            }
            let mut reads = 0;
            let found = in_diff(&diff, &mut |_, _| {
                reads += 1;
                Ok(file.clone())
            })
            .unwrap()
            .found;
            assert_eq!(found, Vec::new());
            assert_eq!(reads, 1);
        });
    }

    /// #1346: each commit of a push reads the lines around its changes from its own files.
    #[test]
    fn a_pushed_commits_neighbours_are_read_from_that_commit() {
        let token = crate::secretshape::escaped::token();
        let head = format!("note = \"\"\"{}\\", &token[..8]);
        let tail = format!("{}\"\"\"", &token[8..]);
        let diff = format!(
            "{COMMIT_MARKER}c0ffee\n\n{}{COMMIT_MARKER}beef\n\n{}",
            hunks("a.txt", &[(1, &[('+', "plain")])]),
            hunks("b.txt", &[(1, &[(' ', "one"), ('+', head.as_str())])]),
        );
        let mut asked = Vec::new();
        let found = in_diff(&diff, &mut |commit, path| {
            asked.push(format!("{commit}:{path}"));
            Ok(format!("one\n{head}\n{tail}\n"))
        })
        .unwrap()
        .found;
        assert_eq!(asked, ["beef:b.txt"]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].path.as_str(), found[0].line), ("b.txt", 2));
    }

    /// #1346, through real git: a commit that completes a credential an unchanged line began,
    /// past the context git shows, is refused; and so is a push of it.
    #[test]
    fn a_commit_and_a_push_completing_an_unchanged_lines_credential_are_refused() {
        let (_dir, repo) = repo();
        let token = crate::secretshape::escaped::token();
        let begun = format!(
            "[deploy]\nnote = \"\"\"{}\\\n\n\n\n\n\nend = 1\n",
            &token[..8]
        );
        std::fs::write(repo.join("settings"), &begun).unwrap();
        let base = commit_all(&repo, "one");
        let done = begun.replace("\n\nend = 1", &format!("\n{}\"\"\"\nend = 1", &token[8..]));
        std::fs::write(repo.join("settings"), &done).unwrap();
        testgit::run(&repo, &["add", "settings"]);

        let scan = checked(&repo).unwrap();
        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
        assert_eq!(
            (scan.refused[0].line, scan.refused[0].rule),
            (2, "forge-token")
        );
        assert_eq!(scan.refused[0].fingerprint, scanallow::fingerprint(&token));

        let tip = commit_all(&repo, "two");
        let pushed = pushed(&repo, "url", &update(&tip, &base)).unwrap();
        assert_eq!(pushed.refused.len(), 1, "{:?}", pushed.refused);
    }

    /// A diff that adds `lines` to `path`, one hunk from line 1.
    fn adding(path: &str, lines: &[&str]) -> String {
        let mut diff = format!(
            "diff --git a/{path} b/{path}\n+++ b/{path}\n@@ -0,0 +1,{} @@\n",
            lines.len()
        );
        for line in lines {
            diff.push('+');
            diff.push_str(line);
            diff.push('\n');
        }
        diff
    }

    #[test]
    fn an_escape_in_front_of_an_email_names_it_once_by_the_value_it_spells() {
        // `\n` and `\0` are letters to the scan as written, so it reads a longer address than
        // the one the line spells; both are the same finding (#1315).
        // Built at run time, so this file carries no address the scan would stop.
        let address = ["ada", "@", "lovelace.dev"].concat();
        for line in [
            format!(r#""owner": "the deploy\n{address}""#),
            format!(r#""owner": "the deploy\0{address}""#),
        ] {
            let found = in_diff_alone(&adding("owners.json", &[&line])).unwrap();
            assert_eq!(found.found.len(), 2, "{line}: {:?}", found.found);
            let scan = through(String::new(), found);
            assert_eq!(scan.refused.len(), 1, "{line}: {:?}", scan.refused);
            assert_eq!(
                scan.refused[0].fingerprint,
                scanallow::fingerprint(&address),
                "{line}"
            );
        }
        // Only the spelling where the escape is: the same longer address elsewhere on the line
        // is its own finding.
        let two = format!(r#""a": "n{address}", "b": "\n{address}""#);
        let scan = through(
            String::new(),
            in_diff_alone(&adding("owners.json", &[&two])).unwrap(),
        );
        assert_eq!(scan.refused.len(), 2, "{:?}", scan.refused);
    }

    #[test]
    fn one_spelling_an_entry_lets_through_and_one_it_does_not_are_both_kept() {
        let finding = |value: &str| Finding {
            path: "fixture.txt".into(),
            line: 1,
            rule: "forge-token",
            kind: "a token by its forge's prefix",
            masked: secretshape::masked(value),
            fingerprint: scanallow::fingerprint(value),
        };
        let token = crate::secretshape::escaped::token();
        let longer = format!("{token}AB");
        let read = Read {
            found: vec![finding(&longer), finding(&token)],
            twin: vec![Some(1), None],
            binary: Vec::new(),
        };
        let allowing_the_shorter = format!(
            "[[allow]]\nfingerprint = \"{}\"\nreason = \"a revoked fixture\"\n",
            scanallow::fingerprint(&token)
        );
        let scan = through(allowing_the_shorter, read);
        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
        assert_eq!(scan.refused[0].fingerprint, scanallow::fingerprint(&longer));
        assert_eq!(scan.allowed.len(), 1);
    }

    #[test]
    fn a_credential_split_by_a_line_ending_backslash_is_read_across_the_added_lines() {
        let token = crate::secretshape::escaped::token();
        let diff = adding(
            "deploy/settings",
            &[
                "[deploy]",
                &format!("note = \"\"\"{}\\", &token[..8]),
                &format!("    {}\"\"\"", &token[8..]),
            ],
        );
        let found = in_diff_alone(&diff).unwrap().found;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].line, found[0].rule), (2, "forge-token"));
        assert_eq!(found[0].fingerprint, scanallow::fingerprint(&token));
        // A line that does not end in one is not joined to the next.
        let apart = adding(
            "deploy/settings",
            &[&format!("{}\\ x", &token[..8]), &token[8..]],
        );
        assert_eq!(in_diff_alone(&apart).unwrap().found, Vec::new());
    }

    #[test]
    fn a_line_ending_backslash_with_blanks_after_it_joins_across_blank_lines() {
        // TOML's line-ending backslash swallows the blanks after it on its line and every
        // blank line up to the next that is not: the shape the train's CI found (#1315).
        let token = crate::secretshape::escaped::token();
        let first = format!("note = \"\"\"{}\\  ", &token[..8]);
        let last = format!("    {}\"\"\"", &token[8..]);
        let found = in_diff_alone(&adding("deploy", &[&first, "", " \t", &last, "note = 1"]))
            .unwrap()
            .found;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].line, found[0].rule), (1, "forge-token"));
        assert_eq!(found[0].fingerprint, scanallow::fingerprint(&token));
        // A blank line with no join before it starts nothing.
        let apart = in_diff_alone(&adding("deploy", &["", &token[..8], &token[8..]]))
            .unwrap()
            .found;
        assert_eq!(apart, Vec::new());
    }

    #[test]
    fn many_escaped_addresses_and_many_joined_lines_read_in_linear_time() {
        crate::lineartime::reads_in_linear_time(1 << 10, |addresses| {
            // Every value its own, so no seen list is short-cut by a repeat.
            let line: String = (0..addresses)
                .map(|i| format!(r"\na{i}x@lovelace{i}.dev "))
                .collect();
            let scan = through(
                String::new(),
                in_diff_alone(&adding("a.txt", &[&line])).unwrap(),
            );
            assert_eq!(scan.refused.len(), addresses);
            let joined: Vec<String> = (0..2 * addresses)
                .map(|i| format!("b{i}x@lovelace{i}.dev a{i}\\"))
                .collect();
            let mut joined: Vec<&str> = joined.iter().map(String::as_str).collect();
            joined.push("end");
            let found = in_diff_alone(&adding("b.toml", &joined)).unwrap().found;
            assert!(found.len() >= 2 * addresses, "{}", found.len());
        });
    }

    #[test]
    fn a_header_that_cannot_be_read_refuses_rather_than_skips() {
        for diff in [
            "diff --git a/x b/x\n+++ \"b/unterminated\n@@ -0,0 +1 @@\n+x\n",
            "diff --git a/x b/x\n+++ elsewhere/x\n@@ -0,0 +1 @@\n+x\n",
            "diff --git a/x b/x\n+++ b/x\n@@ nonsense @@\n+x\n",
            "diff --git a/x b/x\n@@ -0,0 +1 @@\n+x\n",
        ] {
            assert!(in_diff_alone(diff).is_err(), "{diff:?}");
        }
        assert_eq!(
            unquoted(r#""b/a\"b\\c\td\303\251""#).as_deref(),
            Some("b/a\"b\\c\tdé")
        );
    }

    /// Commits `.charter-scan-allow.toml` with `text` at `HEAD`, as the operator would.
    fn allowlist_at_head(repo: &std::path::Path, text: &str) {
        std::fs::write(repo.join(scanallow::FILE), text).unwrap();
        testgit::run(repo, &["add", scanallow::FILE]);
        testgit::run(repo, &["commit", "-q", "-m", "allowlist"]);
    }

    const DOCS_EMAIL: &str = "[[allow]]\nrule = \"email\"\npaths = [\"docs/**\"]\nreason = \"the docs name their authors\"\n";

    #[test]
    fn an_allowlisted_fixture_passes_and_says_which_entry_let_it() {
        let (_dir, repo) = repo();
        allowlist_at_head(&repo, DOCS_EMAIL);
        std::fs::create_dir(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/intro.md"), "Written by ada@lovelace.dev\n").unwrap();
        testgit::run(&repo, &["add", "docs/intro.md"]);

        let scan = checked(&repo).unwrap();

        assert!(scan.refused.is_empty(), "{:?}", scan.refused);
        assert_eq!(scan.allowed.len(), 1);
        assert_eq!(scan.allowed[0].1.origin, scanallow::Origin::File(1));
        assert!(!scan.changes_the_allowlist);
    }

    #[test]
    fn an_entry_written_and_not_committed_allows_nothing() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README.md"), "one\n").unwrap();
        testgit::run(&repo, &["add", "README.md"]);
        testgit::run(&repo, &["commit", "-q", "-m", "one"]);
        // In the working tree only: what an agent could write and not commit.
        std::fs::write(repo.join(scanallow::FILE), DOCS_EMAIL).unwrap();
        std::fs::create_dir(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/intro.md"), "ada@lovelace.dev\n").unwrap();
        testgit::run(&repo, &["add", "docs/intro.md"]);

        let scan = checked(&repo).unwrap();

        assert_eq!(scan.refused.len(), 1);
        // And staging it is the change a chat's commit may not make.
        testgit::run(&repo, &["add", scanallow::FILE]);
        assert!(checked(&repo).unwrap().changes_the_allowlist);
    }

    #[test]
    fn a_staged_project_file_whose_dispatch_or_sandbox_differs_from_the_working_one_is_flagged() {
        // #1464: a change to `[dispatch]` or `[sandbox]` put into the index without touching
        // the file in the working tree, which a sandboxed chat is denied writing.
        let (_dir, repo) = repo();
        let file = crate::names::PLANE_MANIFEST.write;
        let base = "schema = 1\n[dispatch.grants]\nsteward = [\"devops\"]\n";
        std::fs::write(repo.join(file), base).unwrap();
        testgit::run(&repo, &["add", file]);
        testgit::run(&repo, &["commit", "-q", "-m", "base"]);
        assert!(!checked(&repo).unwrap().stages_what_a_chat_runs_under);
        // A disk that folds case opens this as the same file (#10736).
        assert!(is_a_project_file("ops/purli\u{17f}.toml"));

        // Staged as the working tree holds it: a person's change, theirs to commit.
        let renamed = "schema = 1\nname = \"x\"\n[dispatch.grants]\nsteward = [\"devops\"]\n";
        std::fs::write(repo.join(file), renamed).unwrap();
        testgit::run(&repo, &["add", file]);
        assert!(!checked(&repo).unwrap().stages_what_a_chat_runs_under);
        let wider = "schema = 1\n[dispatch.grants]\nsteward = [\"devops\", \"*\"]\n";
        std::fs::write(repo.join(file), wider).unwrap();
        testgit::run(&repo, &["add", file]);
        assert!(!checked(&repo).unwrap().stages_what_a_chat_runs_under);

        // The working file put back, the wider grant left in the index.
        std::fs::write(repo.join(file), base).unwrap();
        assert!(checked(&repo).unwrap().stages_what_a_chat_runs_under);
        // A change outside those tables, staged alone, is not this.
        testgit::run(&repo, &["add", file]);
        std::fs::write(repo.join(file), renamed).unwrap();
        assert!(!checked(&repo).unwrap().stages_what_a_chat_runs_under);

        // The file deleted from the index while the working tree keeps it.
        std::fs::write(repo.join(file), base).unwrap();
        testgit::run(&repo, &["rm", "-q", "--cached", file]);
        assert!(checked(&repo).unwrap().stages_what_a_chat_runs_under);
    }

    #[test]
    fn a_project_in_a_folder_of_a_bigger_repository_is_held_to_the_same_rule() {
        // #1464 review: git names the file from the top of the work tree (`ops/purlis.toml`).
        let (_dir, repo) = repo();
        let file = format!("ops/{}", crate::names::PLANE_MANIFEST.write);
        std::fs::create_dir(repo.join("ops")).unwrap();
        let base = "schema = 1\n[dispatch.grants]\nsteward = [\"devops\"]\n";
        std::fs::write(repo.join(&file), base).unwrap();
        testgit::run(&repo, &["add", &file]);
        testgit::run(&repo, &["commit", "-q", "-m", "base"]);

        let wider = "schema = 1\n[dispatch.grants]\nsteward = [\"devops\", \"*\"]\n";
        std::fs::write(repo.join(&file), wider).unwrap();
        testgit::run(&repo, &["add", &file]);
        assert!(!checked(&repo).unwrap().stages_what_a_chat_runs_under);
        std::fs::write(repo.join(&file), base).unwrap();
        assert!(checked(&repo).unwrap().stages_what_a_chat_runs_under);
        // And under another case, as a case-insensitive disk opens it.
        assert!(is_a_project_file("ops/PURLIS.TOML"));
        assert!(is_a_project_file("a/b/charter.local.toml"));
        assert!(!is_a_project_file("ops/purlis.toml.bak"));
    }

    #[cfg(unix)]
    #[test]
    fn a_project_file_staged_as_a_link_is_flagged_whatever_it_points_at() {
        // #1464 review: the index entry's kind, not only its text.
        let (_dir, repo) = repo();
        let file = crate::names::PLANE_MANIFEST.write;
        std::fs::write(repo.join("other.toml"), "schema = 1\n").unwrap();
        std::fs::write(repo.join(file), "schema = 1\n").unwrap();
        testgit::run(&repo, &["add", "other.toml", file]);
        testgit::run(&repo, &["commit", "-q", "-m", "base"]);
        // Staged as a link, with a regular file of the same text left in the working tree.
        std::fs::remove_file(repo.join(file)).unwrap();
        std::os::unix::fs::symlink("other.toml", repo.join(file)).unwrap();
        testgit::run(&repo, &["add", file]);
        std::fs::remove_file(repo.join(file)).unwrap();
        std::fs::write(repo.join(file), "schema = 1\n").unwrap();
        assert!(checked(&repo).unwrap().stages_what_a_chat_runs_under);
    }

    #[test]
    fn an_author_in_a_manifest_is_let_through_with_no_allowlist_at_all() {
        let (_dir, repo) = repo();
        std::fs::write(
            repo.join("Cargo.toml"),
            "[package]\nauthors = [\"Ada <ada@lovelace.dev>\"]\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("src.rs"),
            format!("// ada@lovelace.dev {}\n", key()),
        )
        .unwrap();
        testgit::run(&repo, &["add", "."]);

        let scan = checked(&repo).unwrap();

        assert_eq!(
            scan.allowed
                .iter()
                .map(|(f, _)| f.path.as_str())
                .collect::<Vec<_>>(),
            ["Cargo.toml"]
        );
        assert_eq!(
            scan.refused.iter().map(|f| f.rule).collect::<Vec<_>>(),
            ["email", "forge-token"]
        );
    }

    #[test]
    fn a_broken_allowlist_says_so_and_allows_nothing() {
        let (_dir, repo) = repo();
        allowlist_at_head(&repo, "[[allow]]\nrule = \"email\"\n");
        std::fs::write(repo.join("notes.md"), "ada@lovelace.dev\n").unwrap();
        testgit::run(&repo, &["add", "notes.md"]);

        let scan = checked(&repo).unwrap();

        assert_eq!(scan.refused.len(), 1);
        assert!(scan.problems[0].contains("reason"), "{:?}", scan.problems);
    }

    #[test]
    fn moving_the_allowlist_away_is_a_change_to_it() {
        let (_dir, repo) = repo();
        allowlist_at_head(&repo, DOCS_EMAIL);
        testgit::run(&repo, &["mv", scanallow::FILE, "elsewhere.toml"]);

        assert!(checked(&repo).unwrap().changes_the_allowlist);
    }

    // The rename window (RN-2a, V93e): the allowlist under either name.

    #[test]
    fn an_allowlist_under_the_purlis_name_is_read_and_wins_over_the_old_one() {
        let (_dir, repo) = repo();
        // The old file allows nothing in docs/; the purlis one does, and wins.
        std::fs::write(repo.join(".charter-scan-allow.toml"), "").unwrap();
        std::fs::write(repo.join(".purlis-scan-allow.toml"), DOCS_EMAIL).unwrap();
        testgit::run(&repo, &["add", "."]);
        testgit::run(&repo, &["commit", "-q", "-m", "allowlists"]);
        std::fs::create_dir(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/intro.md"), "Written by ada@lovelace.dev\n").unwrap();
        testgit::run(&repo, &["add", "docs/intro.md"]);

        let scan = checked(&repo).unwrap();

        assert!(scan.refused.is_empty(), "{:?}", scan.refused);
        assert_eq!(scan.allowed[0].1.origin, scanallow::Origin::File(1));
    }

    #[test]
    fn a_staged_allowlist_under_either_name_is_a_change_to_it() {
        for name in [".charter-scan-allow.toml", ".purlis-scan-allow.toml"] {
            let (_dir, repo) = repo();
            std::fs::write(repo.join("README.md"), "one\n").unwrap();
            testgit::run(&repo, &["add", "README.md"]);
            testgit::run(&repo, &["commit", "-q", "-m", "one"]);
            std::fs::write(repo.join(name), DOCS_EMAIL).unwrap();
            testgit::run(&repo, &["add", name]);

            assert!(checked(&repo).unwrap().changes_the_allowlist, "{name}");
        }
    }

    // `pushed` (SQ-7).

    const NOTHING: &str = "0000000000000000000000000000000000000000";

    fn commit_all(repo: &Path, message: &str) -> String {
        testgit::run(repo, &["add", "-A"]);
        testgit::run(repo, &["commit", "-q", "-m", message]);
        testgit::run(repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned()
    }

    fn update(local: &str, theirs: &str) -> String {
        format!("refs/heads/main {local} refs/heads/main {theirs}\n")
    }

    #[test]
    fn a_push_to_a_url_scans_what_the_remote_lacks_and_not_what_it_has() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("old.sh"), format!("T={}\n", key())).unwrap();
        let published = commit_all(&repo, "published long ago");
        std::fs::write(repo.join("owners"), "ada@lovelace.dev\n").unwrap();
        let tip = commit_all(&repo, "new");

        let url = "/nowhere/o/r.git";
        let scan = pushed(&repo, url, &update(&tip, &published)).unwrap();

        assert_eq!(
            scan.refused
                .iter()
                .map(|f| (f.path.as_str(), f.rule))
                .collect::<Vec<_>>(),
            [("owners", "email")]
        );
    }

    #[test]
    fn a_new_branch_is_scanned_back_to_its_root_and_a_deletion_sends_nothing() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("old.sh"), format!("T={}\n", key())).unwrap();
        let tip = commit_all(&repo, "root");

        let url = "/elsewhere.git";
        assert_eq!(
            pushed(&repo, url, &update(&tip, NOTHING))
                .unwrap()
                .refused
                .len(),
            1
        );
        assert!(
            pushed(&repo, url, &update(NOTHING, &tip))
                .unwrap()
                .refused
                .is_empty()
        );
    }

    /// An empty bare repository beside `repo`, which the clone names `origin`.
    fn a_remote_beside(repo: &Path) -> String {
        let bare = repo.parent().unwrap().join("origin.git");
        testgit::run(
            repo.parent().unwrap(),
            &["init", "-q", "--bare", "origin.git"],
        );
        let url = bare.display().to_string();
        testgit::run(repo, &["remote", "add", "origin", &url]);
        url
    }

    /// A clone's history with a credential in a commit that a later one takes out again, and
    /// the clone's own refs saying the remote has all of it.
    fn a_history_the_clone_says_the_remote_has(repo: &Path) -> String {
        std::fs::write(repo.join("README.md"), "one\n").unwrap();
        commit_all(repo, "one");
        std::fs::write(repo.join("deploy.sh"), format!("T={}\n", key())).unwrap();
        commit_all(repo, "deploy");
        std::fs::remove_file(repo.join("deploy.sh")).unwrap();
        let tip = commit_all(repo, "tidy");
        testgit::run(repo, &["update-ref", "refs/remotes/origin/main", &tip]);
        tip
    }

    /// What the remote has is asked of the remote: a commit it does not have is read, whatever
    /// the clone's own refs say it has.
    #[test]
    fn a_push_reads_what_the_remote_itself_says_it_lacks_whatever_the_clone_says() {
        let (_dir, repo) = repo();
        let url = a_remote_beside(&repo);
        let tip = a_history_the_clone_says_the_remote_has(&repo);

        let scan = pushed(&repo, &url, &update(&tip, NOTHING)).unwrap();

        assert_eq!(
            scan.refused
                .iter()
                .map(|f| f.path.as_str())
                .collect::<Vec<_>>(),
            ["deploy.sh"]
        );
    }

    /// What the app tells a hook of a forge remote's tips (#7302) is what the scan leaves out,
    /// asked by the remote's HTTPS address: tips the remote has make the history known, and what
    /// is not a full object id is not a tip.
    #[test]
    fn a_push_to_a_forge_remote_leaves_out_the_tips_the_app_told_it() {
        let (_dir, repo) = repo();
        let tip = a_history_the_clone_says_the_remote_has(&repo);
        let url = "https://github.com/acme/app.git";
        let asked = std::cell::RefCell::new(Vec::new());

        let known = |tips: Vec<String>| {
            let told = |address: &str| {
                asked.borrow_mut().push(address.to_owned());
                Some(tips.clone())
            };
            pushed_told(&repo, url, &update(&tip, NOTHING), &told).unwrap()
        };
        let scan = known(vec![tip.clone()]);
        assert!(scan.refused.is_empty(), "{:?}", scan.refused);
        let scan = known(vec!["not-an-id".to_owned(), "g".repeat(40)]);
        assert_eq!(
            scan.refused.len(),
            1,
            "a tip that is no object id left nothing out"
        );
        assert_eq!(*asked.borrow(), [url, url]);
    }

    #[test]
    fn an_ls_remote_listing_is_deduplicated_before_the_cap() {
        let id = |n: usize| format!("{n:040x}");
        // Every tip listed twice (an annotated tag and its peeled line), more than the cap.
        let mut out = String::new();
        for n in 0..KNOWN_AT_MOST + 5 {
            out.push_str(&format!(
                "{}\trefs/tags/t{n}\n{0}\trefs/tags/t{n}^{{}}\n",
                id(n)
            ));
        }
        let kept = tips(git::Run {
            code: Some(0),
            out,
            err: String::new(),
        })
        .expect("answered");
        assert_eq!(kept.len(), KNOWN_AT_MOST);
        assert_eq!(kept, (0..KNOWN_AT_MOST).map(id).collect::<Vec<_>>());
    }

    #[test]
    fn only_full_object_ids_are_kept_and_no_more_than_the_cap() {
        let many: Vec<String> = (0..KNOWN_AT_MOST + 10)
            .map(|n| format!("{n:040x}"))
            .collect();
        let mut told = many.clone();
        told.push("abc".to_owned());
        told.push(format!("{}z", "a".repeat(39)));
        let kept = only_tips(told);
        assert_eq!(kept.len(), KNOWN_AT_MOST);
        assert_eq!(kept, many[..KNOWN_AT_MOST]);
        assert_eq!(only_tips(vec!["a".repeat(64)]).len(), 1);
    }

    /// The remote is asked at the address the push goes to, as git handed it: what the
    /// repository's configuration says of that address changes nothing the scan reads.
    #[test]
    fn a_push_asks_the_address_git_pushes_to_whatever_the_repository_says_of_it() {
        for configured in ["url.{other}.insteadOf", "remote.{url}.url"] {
            let (dir, repo) = repo();
            let url = a_remote_beside(&repo);
            let tip = a_history_the_clone_says_the_remote_has(&repo);
            let other = dir.path().join("other.git");
            testgit::run(dir.path(), &["init", "-q", "--bare", "other.git"]);
            let other = other.display().to_string();
            testgit::run(
                &repo,
                &["push", "-q", &other, &format!("{tip}:refs/heads/main")],
            );
            let key = configured.replace("{other}", &other).replace("{url}", &url);
            let value = if configured.starts_with("url.") {
                &url
            } else {
                &other
            };
            testgit::run(&repo, &["config", &key, value]);

            let scan = pushed(&repo, &url, &update(&tip, NOTHING)).unwrap();

            assert_eq!(
                scan.refused
                    .iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>(),
                ["deploy.sh"],
                "{configured}"
            );
        }
    }

    /// A `.git` in the folder the address is asked from says nothing of where the address goes:
    /// git asks the address it was handed, in no repository.
    #[test]
    fn a_dot_git_in_the_folder_the_address_is_asked_from_changes_nothing_it_answers() {
        let (dir, repo) = repo();
        let url = a_remote_beside(&repo);
        let tip = a_history_the_clone_says_the_remote_has(&repo);
        let other = dir.path().join("other.git");
        testgit::run(dir.path(), &["init", "-q", "--bare", "other.git"]);
        let other = other.display().to_string();
        testgit::run(
            &repo,
            &["push", "-q", &other, &format!("{tip}:refs/heads/main")],
        );
        let from = dir.path().join("asked-from");
        std::fs::create_dir(&from).unwrap();
        testgit::run(&from, &["init", "-q"]);
        testgit::run(&from, &["config", &format!("url.{other}.insteadOf"), &url]);

        assert_eq!(address_asked_from(&from, None, &url), Some(Vec::new()));
    }

    /// A ref the push deletes sends nothing, and what the remote had there is what it has: a new
    /// branch pushed beside it does not answer for those commits again.
    #[test]
    fn what_a_deleted_ref_held_on_the_remote_is_left_out_of_the_scan() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("old.sh"), format!("T={}\n", key())).unwrap();
        let old = commit_all(&repo, "long ago");
        std::fs::write(repo.join("owners"), format!("{}\n", address())).unwrap();
        let tip = commit_all(&repo, "new");
        let updates = format!(
            "(delete) {NOTHING} refs/heads/old {old}\nrefs/heads/topic {tip} refs/heads/topic {NOTHING}\n"
        );

        let scan = pushed(&repo, "/nowhere/r.git", &updates).unwrap();

        assert_eq!(
            scan.refused
                .iter()
                .map(|f| (f.path.as_str(), f.rule))
                .collect::<Vec<_>>(),
            [("owners", "email")]
        );
    }

    /// A remote that cannot be asked what it has: the whole history the push sends is read.
    #[test]
    fn a_push_to_a_remote_that_cannot_be_asked_reads_the_whole_history() {
        let (dir, repo) = repo();
        let tip = a_history_the_clone_says_the_remote_has(&repo);
        let nowhere = dir.path().join("not-there.git").display().to_string();
        testgit::run(&repo, &["remote", "add", "origin", &nowhere]);

        let scan = pushed(&repo, &nowhere, &update(&tip, NOTHING)).unwrap();

        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
    }

    /// A remote that cannot be asked, and a push that would send more than a scan reads for
    /// one: refused at once, saying so, rather than read for minutes.
    #[test]
    fn a_push_past_what_is_read_for_a_remote_that_cannot_be_asked_is_refused_at_once() {
        let (dir, repo) = repo();
        let mut stream = String::new();
        for at in 1..=UNASKED_AT_MOST + 1 {
            stream.push_str(&format!(
                "commit refs/heads/long\nmark :{at}\ncommitter A <a@b> 0 +0000\ndata 0\n"
            ));
            if at > 1 {
                stream.push_str(&format!("from :{}\n", at - 1));
            }
            stream.push('\n');
        }
        let mut fed = crate::forklock::spawn(
            std::process::Command::new("git")
                .args(["fast-import", "--quiet"])
                .current_dir(&repo)
                .stdin(std::process::Stdio::piped()),
        )
        .unwrap();
        std::io::Write::write_all(fed.stdin.as_mut().unwrap(), stream.as_bytes()).unwrap();
        assert!(fed.wait().unwrap().success());
        let tip = testgit::run(&repo, &["rev-parse", "refs/heads/long"])
            .out
            .trim()
            .to_owned();
        let nowhere = dir.path().join("not-there.git").display().to_string();

        let why = pushed(&repo, &nowhere, &update(&tip, NOTHING)).unwrap_err();

        assert!(why.contains("could not be asked"), "{why}");
        assert!(why.contains(&format!("{}", UNASKED_AT_MOST + 1)), "{why}");
        // One commit fewer is read, as it was.
        let parent = format!("{tip}~1");
        let parent = testgit::run(&repo, &["rev-parse", &parent])
            .out
            .trim()
            .to_owned();
        assert!(pushed(&repo, &nowhere, &update(&parent, NOTHING)).is_ok());
    }

    /// What the remote says it has, on any of its branches, is left out: a new branch's push
    /// does not answer for the commits the remote's other branches already hold.
    #[test]
    fn a_new_branch_leaves_out_what_the_remote_says_its_other_branches_hold() {
        let (_dir, repo) = repo();
        let url = a_remote_beside(&repo);
        std::fs::write(repo.join("old.sh"), format!("T={}\n", key())).unwrap();
        commit_all(&repo, "long ago");
        testgit::run(&repo, &["push", "-q", "origin", "main"]);
        testgit::run(&repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
        std::fs::write(repo.join("owners"), format!("{}\n", address())).unwrap();
        let tip = commit_all(&repo, "new");
        let new = format!("refs/heads/topic {tip} refs/heads/topic {NOTHING}\n");

        let scan = pushed(&repo, &url, &new).unwrap();

        assert_eq!(
            scan.refused
                .iter()
                .map(|f| (f.path.as_str(), f.rule))
                .collect::<Vec<_>>(),
            [("owners", "email")]
        );
    }

    #[test]
    fn the_remotes_commit_this_clone_never_fetched_does_not_stop_the_scan() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("owners"), "ada@lovelace.dev\n").unwrap();
        let tip = commit_all(&repo, "new");
        let unknown = "1234567890abcdef1234567890abcdef12345678";

        let scan = pushed(&repo, "/r.git", &update(&tip, unknown)).unwrap();

        assert_eq!(scan.refused.len(), 1);
    }

    #[test]
    fn input_git_did_not_write_is_refused_not_waved_through() {
        let (_dir, repo) = repo();
        for updates in ["refs/heads/main abc", "a b c d e", "r not-an-oid r 0000"] {
            assert!(pushed(&repo, "/o", updates).is_err(), "{updates}");
        }
        assert!(pushed(&repo, "/o", "").unwrap().refused.is_empty());
    }

    #[test]
    fn a_push_refusal_says_the_value_is_in_history_and_never_shows_it() {
        let finding = Finding {
            path: "deploy.sh".into(),
            line: 1,
            rule: "forge-token",
            kind: "a token by its forge's prefix",
            masked: "ghp_****".into(),
            fingerprint: String::new(),
        };
        let said = refusal(Stopped::Push, std::slice::from_ref(&finding));
        assert!(said.starts_with("purlis: push refused"), "{said}");
        assert!(said.contains("history"), "{said}");
        assert_eq!(
            summary(Stopped::Push, Path::new("/x/app"), &[finding]),
            "push refused in app: deploy.sh:1  a token by its forge's prefix  ghp_****"
        );
    }

    #[test]
    fn a_new_branchs_root_commit_is_read_even_where_log_hides_root_diffs() {
        let (_dir, repo) = repo();
        testgit::run(&repo, &["config", "log.showRoot", "false"]);
        std::fs::write(repo.join("deploy.sh"), format!("T={}\n", key())).unwrap();
        let root = commit_all(&repo, "root");

        let scan = pushed(&repo, "/r.git", &update(&root, NOTHING)).unwrap();

        assert_eq!(scan.refused.len(), 1, "{scan:?}");
    }

    #[test]
    fn a_tag_that_names_a_blob_is_refused_and_an_annotated_tag_is_read_as_its_commit() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("loose"), format!("T={}\n", key())).unwrap();
        let blob = testgit::run(&repo, &["hash-object", "-w", "loose"])
            .out
            .trim()
            .to_owned();
        let tag = format!("refs/tags/x {blob} refs/tags/x {NOTHING}\n");
        let why = pushed(&repo, "/r.git", &tag).unwrap_err();
        assert!(
            why.contains("refs/tags/x") && why.contains("not name a commit"),
            "{why}"
        );

        std::fs::remove_file(repo.join("loose")).unwrap();
        std::fs::write(repo.join("owners"), "ada@lovelace.dev\n").unwrap();
        commit_all(&repo, "owners");
        testgit::run(&repo, &["tag", "-a", "-m", "v1", "v1"]);
        let annotated = testgit::run(&repo, &["rev-parse", "v1"])
            .out
            .trim()
            .to_owned();
        let tag = format!("refs/tags/v1 {annotated} refs/tags/v1 {NOTHING}\n");
        assert_eq!(pushed(&repo, "/r.git", &tag).unwrap().refused.len(), 1);
    }

    #[test]
    fn a_pushed_range_that_changes_the_allowlist_says_so() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README"), "x\n").unwrap();
        let published = commit_all(&repo, "published");
        allowlist_at_head(&repo, DOCS_EMAIL);
        let tip = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();

        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();

        assert!(scan.changes_the_allowlist);
        assert!(
            !pushed(&repo, "/r.git", &update(&published, NOTHING))
                .unwrap()
                .changes_the_allowlist,
            "a range that does not touch the file"
        );
    }

    #[test]
    fn merging_a_branch_from_before_the_allowlist_does_not_change_it() {
        // #5822: a side branch cut before the allowlist existed, merged into a main that has it.
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README"), "x\n").unwrap();
        let before = commit_all(&repo, "before the allowlist");
        allowlist_at_head(&repo, DOCS_EMAIL);
        let published = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        testgit::run(&repo, &["checkout", "-q", "-b", "side", &before]);
        std::fs::write(repo.join("notes"), "side\n").unwrap();
        let side = commit_all(&repo, "side");
        for (ours, theirs) in [(&published, &side), (&side, &published)] {
            testgit::run(&repo, &["checkout", "-q", "--detach", ours]);
            testgit::run(&repo, &["merge", "-q", "--no-edit", "--no-ff", theirs]);
            let merge = testgit::run(&repo, &["rev-parse", "HEAD"])
                .out
                .trim()
                .to_owned();

            let known = std::slice::from_ref(&published);
            let scan = pushed_knowing(&repo, &update(&merge, NOTHING), known).unwrap();

            assert!(!scan.changes_the_allowlist, "merged onto {ours}");
        }
    }

    #[test]
    fn a_merge_of_a_merge_whose_sides_never_touched_the_allowlist_does_not_change_it() {
        // #6035: with a path, `rev-list --parents` prints the parents history simplification
        // leaves, and a side that never touched the allowlist drops out of the line.
        let (_dir, repo) = repo();
        allowlist_at_head(&repo, DOCS_EMAIL);
        let published = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        testgit::run(&repo, &["checkout", "-q", "-b", "one"]);
        std::fs::write(repo.join("one"), "1\n").unwrap();
        let one = commit_all(&repo, "one");
        testgit::run(&repo, &["checkout", "-q", "-b", "two", &published]);
        std::fs::write(repo.join("two"), "2\n").unwrap();
        commit_all(&repo, "two");
        testgit::run(&repo, &["merge", "-q", "--no-edit", "--no-ff", &one]);
        let inner = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        testgit::run(&repo, &["checkout", "-q", "--detach", &published]);
        std::fs::write(repo.join("three"), "3\n").unwrap();
        commit_all(&repo, "three");
        testgit::run(&repo, &["merge", "-q", "--no-edit", "--no-ff", &inner]);
        let outer = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();

        let scan = pushed_knowing(&repo, &update(&outer, NOTHING), &[published]).unwrap();

        assert!(!scan.changes_the_allowlist);
    }

    #[test]
    fn a_merge_line_that_cannot_be_read_as_one_merge_is_taken_as_a_change() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README"), "x\n").unwrap();
        let only = commit_all(&repo, "one parent of none");

        for line in [
            "",
            "not-a-commit",
            "--all",
            &format!("{only} {only}"),
            &only,
        ] {
            assert!(merge_writes_its_own_allowlist(&repo, line), "{line:?}");
        }
    }

    #[test]
    fn a_merge_whose_resolution_writes_its_own_allowlist_changes_it() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README"), "x\n").unwrap();
        let published = commit_all(&repo, "published");
        testgit::run(&repo, &["checkout", "-q", "-b", "side"]);
        std::fs::write(repo.join("notes"), "side\n").unwrap();
        let side = commit_all(&repo, "side");
        testgit::run(&repo, &["checkout", "-q", "--detach", &published]);
        testgit::run(&repo, &["merge", "-q", "--no-commit", "--no-ff", &side]);
        std::fs::write(repo.join(scanallow::FILE), DOCS_EMAIL).unwrap();
        testgit::run(&repo, &["add", scanallow::FILE]);
        testgit::run(&repo, &["commit", "-q", "--no-edit"]);
        let merge = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();

        let scan = pushed_knowing(&repo, &update(&merge, NOTHING), &[published]).unwrap();

        assert!(scan.changes_the_allowlist);
    }

    #[test]
    fn findings_go_through_the_allowlist_the_remote_has_not_the_checkouts() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README"), "x\n").unwrap();
        let published = commit_all(&repo, "published");
        // The remote's commit has no allowlist; the branch pushed carries a docs email.
        std::fs::create_dir(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/intro.md"), "By ada@lovelace.dev\n").unwrap();
        let tip = commit_all(&repo, "docs");
        // The checkout is elsewhere, with an allowlist that would let it through.
        testgit::run(&repo, &["checkout", "-q", "-b", "elsewhere", &published]);
        allowlist_at_head(&repo, DOCS_EMAIL);

        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();

        assert_eq!(scan.refused.len(), 1, "{scan:?}");
        assert!(scan.allowed.is_empty());
    }

    #[test]
    fn an_allowlist_the_remote_already_has_lets_a_finding_through() {
        let (_dir, repo) = repo();
        allowlist_at_head(&repo, DOCS_EMAIL);
        let published = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        std::fs::create_dir(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs/intro.md"), "By ada@lovelace.dev\n").unwrap();
        let tip = commit_all(&repo, "docs");

        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();

        assert!(scan.refused.is_empty(), "{scan:?}");
        assert_eq!(scan.allowed.len(), 1);
    }

    /// The value an escaped shape spells: the AWS key or the forge token it carries.
    fn spelled(kind: &str) -> String {
        if kind == "AWS access key" {
            ["AKIA", "IOSFODNN7EXAMPLE"].concat()
        } else {
            crate::secretshape::escaped::token()
        }
    }

    #[test]
    fn a_credential_spelled_with_escapes_on_an_added_line_is_found_by_the_value_it_spells() {
        // Every bare-credential spelling of #1295, NO-7 and #1304, one added line at a time:
        // the escapes decoded with no parse, in a file of any name, parsed or not.
        for shape in crate::secretshape::escaped::shapes()
            .into_iter()
            .filter(|shape| shape.token)
        {
            let (_dir, repo) = repo();
            let file = repo.join(shape.path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, &shape.text).unwrap();
            testgit::run(&repo, &["add", "."]);

            let found = staged(&repo).unwrap();
            let value = spelled(shape.kind);
            assert_eq!(found.len(), 1, "{}: {found:?}", shape.text);
            let one = &found[0];
            assert_eq!(
                (one.path.as_str(), one.kind),
                (shape.path, shape.kind),
                "{}",
                shape.text
            );
            assert_eq!(
                one.fingerprint,
                scanallow::fingerprint(&value),
                "{}",
                shape.text
            );
            assert_eq!(one.masked, secretshape::masked(&value), "{}", shape.text);
            let line = shape.text.lines().nth(one.line - 1).unwrap();
            assert!(line.contains('\\'), "{}: line {}", shape.text, one.line);
            let said = refusal(Stopped::Commit, &found);
            assert!(!said.contains(&value[4..]), "{said}");
        }
    }

    #[test]
    fn a_push_of_a_credential_spelled_with_escapes_is_refused() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("README.md"), "one\n").unwrap();
        let published = commit_all(&repo, "one");
        let tail = &crate::secretshape::escaped::token()[1..];
        std::fs::write(
            repo.join("events.jsonl"),
            format!("{{\"n\": \"\\u0067{tail}\"}}\n"),
        )
        .unwrap();
        let tip = commit_all(&repo, "new");

        let url = "/nowhere/o/r.git";
        let scan = pushed(&repo, url, &update(&tip, &published)).unwrap();

        assert_eq!(
            scan.refused
                .iter()
                .map(|f| (f.path.as_str(), f.rule))
                .collect::<Vec<_>>(),
            [("events.jsonl", "forge-token")]
        );
    }

    #[test]
    fn an_entry_naming_a_value_lets_it_through_however_it_is_spelled() {
        let (_dir, repo) = repo();
        let value = crate::secretshape::escaped::token();
        allowlist_at_head(
            &repo,
            &format!(
                "[[allow]]\nfingerprint = \"{}\"\nreason = \"a revoked fixture\"\n",
                scanallow::fingerprint(&value)
            ),
        );
        std::fs::write(
            repo.join("fixture.json"),
            format!("{{\"t\": \"\\u0067{}\"}}\n", &value[1..]),
        )
        .unwrap();
        testgit::run(&repo, &["add", "fixture.json"]);

        let scan = checked(&repo).unwrap();

        assert!(scan.refused.is_empty(), "{:?}", scan.refused);
        assert_eq!(scan.allowed.len(), 1);
    }

    #[test]
    fn a_file_with_escapes_and_no_credential_finds_nothing() {
        for (path, text) in crate::secretshape::escaped::clean() {
            let (_dir, repo) = repo();
            let file = repo.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, &text).unwrap();
            testgit::run(&repo, &["add", "."]);
            assert_eq!(staged(&repo).unwrap(), Vec::new(), "{text}");
        }
    }

    /// An address, built where it is used so no source line holds one.
    fn address() -> String {
        ["ada", "@lovelace.dev"].concat()
    }

    /// The rule and file of each finding refused.
    fn refused(scan: &Scan) -> Vec<(&str, &str)> {
        scan.refused
            .iter()
            .map(|f| (f.path.as_str(), f.rule))
            .collect()
    }

    /// SQ-7: a text file an attribute, a diff driver or a lowered threshold has git show as
    /// "Binary files … differ" is read as the text it is, at commit and at push.
    #[test]
    fn a_text_file_git_only_shows_as_binary_is_read_as_text() {
        let (_dir, repo) = repo();
        std::fs::write(
            repo.join(".gitattributes"),
            "*.cfg binary\n*.ini -diff\n*.conf diff=opaque\n",
        )
        .unwrap();
        testgit::run(&repo, &["config", "diff.opaque.binary", "true"]);
        let published = commit_all(&repo, "attributes");
        for name in ["a.cfg", "b.ini", "c.conf"] {
            std::fs::write(repo.join(name), format!("x\nT={}\n", key())).unwrap();
        }
        testgit::run(&repo, &["add", "-A"]);

        let mut found: Vec<(String, usize)> = staged(&repo)
            .unwrap()
            .into_iter()
            .map(|f| (f.path, f.line))
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                ("a.cfg".to_owned(), 2),
                ("b.ini".to_owned(), 2),
                ("c.conf".to_owned(), 2)
            ]
        );

        let tip = commit_all(&repo, "three files");
        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        assert_eq!(scan.refused.len(), 3, "{:?}", scan.refused);

        // A threshold lowered so far that every file is "big" shows nothing as text either.
        testgit::run(&repo, &["config", "core.bigFileThreshold", "1"]);
        std::fs::write(repo.join("plain.txt"), format!("T={}\n", key())).unwrap();
        testgit::run(&repo, &["add", "plain.txt"]);
        assert_eq!(staged(&repo).unwrap().len(), 1);
    }

    /// `text` in UTF-16: its low byte first or not, with a byte-order mark or not.
    fn wide(text: &str, little: bool, mark: bool) -> Vec<u8> {
        mark.then_some(0xfeff)
            .into_iter()
            .chain(text.encode_utf16())
            .flat_map(|unit: u16| {
                if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                }
            })
            .collect()
    }

    fn another_key() -> String {
        ["ghp", "_fedcbaFEDCBA9876543210"].concat()
    }

    /// git shows each as binary, for its zero bytes. A real binary beside them is not read.
    #[test]
    fn text_in_utf_16_is_read_at_commit_and_at_push() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("plain.md"), "a\n").unwrap();
        let published = commit_all(&repo, "one");
        let text = format!("first line\nT={}\n", key());
        let files = [
            ("a big.txt", false, true),
            ("b big bare.txt", false, false),
            ("c little.txt", true, true),
            ("d little bare.txt", true, false),
        ];
        for (name, little, mark) in files {
            std::fs::write(repo.join(name), wide(&text, little, mark)).unwrap();
        }
        let mut picture = vec![0x89, b'P', 0, 0, 0];
        picture.extend(key().as_bytes());
        std::fs::write(repo.join("e.png"), picture).unwrap();
        testgit::run(&repo, &["add", "-A"]);

        let expected: Vec<(&str, usize)> = files.iter().map(|(name, ..)| (*name, 2)).collect();
        let found = staged(&repo).unwrap();
        let at: Vec<(&str, usize)> = found.iter().map(|f| (f.path.as_str(), f.line)).collect();
        assert_eq!(at, expected);

        let tip = commit_all(&repo, "four files and a picture");
        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        let at: Vec<(&str, usize)> = scan
            .refused
            .iter()
            .map(|f| (f.path.as_str(), f.line))
            .collect();
        assert_eq!(at, expected);
    }

    /// Also where the file was moved.
    #[test]
    fn a_value_text_in_utf_16_already_held_is_not_what_a_push_adds() {
        let (_dir, repo) = repo();
        let old = format!("{}T={}\n", "a line of words\n".repeat(20), key());
        std::fs::write(repo.join("old.txt"), wide(&old, true, true)).unwrap();
        let published = commit_all(&repo, "published long ago");
        testgit::run(&repo, &["mv", "old.txt", "new.txt"]);
        let more = format!("first\n{old}");
        std::fs::write(repo.join("new.txt"), wide(&more, true, true)).unwrap();
        testgit::run(&repo, &["add", "-A"]);
        assert_eq!(staged(&repo).unwrap(), Vec::new());
        let moved = commit_all(&repo, "moved, and a line more");

        let scan = pushed(&repo, "/r.git", &update(&moved, &published)).unwrap();
        assert_eq!(refused(&scan), []);

        let more = format!("{more}T={}\n", another_key());
        std::fs::write(repo.join("new.txt"), wide(&more, true, true)).unwrap();
        let tip = commit_all(&repo, "a value of its own");
        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
        assert_eq!(
            scan.refused[0].fingerprint,
            scanallow::fingerprint(&another_key())
        );
    }

    /// git shows the change as binary for what the file was. That it was never read excuses nothing.
    #[test]
    fn text_that_takes_a_binary_files_place_is_read() {
        let (_dir, repo) = repo();
        let mut bytes = vec![0, 0, 0, b'\n'];
        bytes.extend(key().as_bytes());
        std::fs::write(repo.join("data"), bytes).unwrap();
        let published = commit_all(&repo, "a binary");
        std::fs::write(repo.join("data"), format!("T={}\n", key())).unwrap();
        let tip = commit_all(&repo, "text now");

        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        assert_eq!(refused(&scan), [("data", "forge-token")]);
    }

    #[test]
    fn an_allowlist_entry_lets_a_value_in_utf_16_through() {
        let (_dir, repo) = repo();
        let entry = scanallow::with_entry(None, "a.txt", &scanallow::fingerprint(&key()));
        std::fs::write(repo.join(scanallow::NEW_FILE), entry).unwrap();
        let published = commit_all(&repo, "an entry");
        for name in ["a.txt", "b.txt"] {
            let text = format!("T={}\n", key());
            std::fs::write(repo.join(name), wide(&text, true, true)).unwrap();
        }
        let tip = commit_all(&repo, "two files");

        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        assert_eq!(refused(&scan), [("b.txt", "forge-token")]);
        assert_eq!(scan.allowed.len(), 1);
    }

    /// SQ-7 must not refuse what was never a secret: a real binary file — one an attribute
    /// calls binary, and one git finds binary by its bytes — a deleted binary file, an LFS
    /// pointer and a submodule are committed and pushed as before.
    #[test]
    fn real_binaries_lfs_pointers_submodules_and_deletions_are_still_let_through() {
        let (_dir, repo) = repo();
        std::fs::write(
            repo.join(".gitattributes"),
            "*.png binary\n*.psd filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        // What a binary file can hold among its bytes: an address, a key's shape.
        let binary = |n: u8| {
            let mut bytes = vec![0x89, b'P', b'N', b'G', 0, 0, n];
            bytes.extend(format!("{} {}", address(), key()).as_bytes());
            bytes.push(0);
            bytes
        };
        std::fs::write(repo.join("gone.png"), binary(1)).unwrap();
        let published = commit_all(&repo, "a picture");
        std::fs::remove_file(repo.join("gone.png")).unwrap();
        std::fs::write(repo.join("logo.png"), binary(2)).unwrap();
        std::fs::write(repo.join("raw.bin"), binary(3)).unwrap();
        std::fs::write(
            repo.join("art.psd"),
            format!(
                "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 1048576\n",
                "4d7a2146".repeat(8)
            ),
        )
        .unwrap();
        testgit::run(&repo, &["add", "-A"]);
        testgit::run(
            &repo,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{published},vendored"),
            ],
        );

        assert_eq!(staged(&repo).unwrap(), Vec::new());
        let tip = commit_all(&repo, "pictures, a pointer and a submodule");
        let scan = pushed(&repo, "/r.git", &update(&tip, &published)).unwrap();
        assert_eq!(refused(&scan), []);
    }

    /// A commit made with `git commit-tree`, `parents` its parents, of `tree`.
    fn commit_tree(repo: &Path, tree: &str, parents: &[&str], message: &str) -> String {
        let mut args = vec!["commit-tree", tree, "-m", message];
        for parent in parents {
            args.extend(["-p", parent]);
        }
        testgit::run(repo, &args).out.trim().to_owned()
    }

    /// SQ-7: a merge whose own tree adds a value neither parent holds — a resolution, or a
    /// merge `commit-tree` made of any tree, two parents or more — is read at push. A merge
    /// that adds nothing of its own reads nothing again of what its sides published.
    #[test]
    fn what_only_a_merge_adds_is_read_at_push_and_its_sides_are_not_read_twice() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "a\nb\nc\n").unwrap();
        let base = commit_all(&repo, "base");
        testgit::run(&repo, &["switch", "-q", "-c", "side"]);
        std::fs::write(repo.join("owners"), format!("{}\n", address())).unwrap();
        let side = commit_all(&repo, "side");
        testgit::run(&repo, &["switch", "-q", "main"]);
        std::fs::write(repo.join("g"), "g\n").unwrap();
        let ours = commit_all(&repo, "ours");
        // The side is published: the remote has it.
        let url = a_remote_beside(&repo);
        testgit::run(&repo, &["push", "-q", "origin", "side"]);

        // An honest merge: nothing of its own.
        testgit::run(&repo, &["merge", "-q", "--no-edit", "side"]);
        let honest = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        let scan = pushed(&repo, &url, &update(&honest, &ours)).unwrap();
        assert_eq!(refused(&scan), []);

        // The same parents, and a tree with a credential no parent has.
        std::fs::write(repo.join("evil.sh"), format!("T={}\n", key())).unwrap();
        testgit::run(&repo, &["add", "evil.sh"]);
        let tree = testgit::run(&repo, &["write-tree"]).out.trim().to_owned();
        let evil = commit_tree(&repo, &tree, &[&ours, &side], "merge");
        let scan = pushed(&repo, &url, &update(&evil, &ours)).unwrap();
        assert_eq!(refused(&scan), [("evil.sh", "forge-token")]);

        // Three parents: git does not merge them again; the merge is read against its first.
        testgit::run(&repo, &["switch", "-q", "-c", "third", &base]);
        std::fs::write(repo.join("h"), "h\n").unwrap();
        let third = commit_all(&repo, "third");
        testgit::run(&repo, &["update-ref", "refs/remotes/origin/third", &third]);
        let octopus = commit_tree(&repo, &tree, &[&ours, &side, &third], "octopus");
        let scan = pushed(&repo, &url, &update(&octopus, &ours)).unwrap();
        assert!(
            refused(&scan).contains(&("evil.sh", "forge-token")),
            "{:?}",
            scan.refused
        );
    }

    /// A push sends the objects as they were written, so they are what is read: a commit
    /// another object stands in for (`refs/replace`), or one a graft leaves out of its child's
    /// parents, is read as its own bytes say.
    #[test]
    fn a_push_reads_each_commit_as_written_whatever_stands_in_for_it() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "base\n").unwrap();
        commit_all(&repo, "base");
        let url = a_remote_beside(&repo);
        testgit::run(&repo, &["push", "-q", "origin", "main"]);
        let published = testgit::run(&repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        std::fs::write(repo.join("evil.sh"), format!("T={}\n", key())).unwrap();
        let evil = commit_all(&repo, "evil");
        std::fs::remove_file(repo.join("evil.sh")).unwrap();
        let tip = commit_all(&repo, "tidy");

        // Another commit, with the published tree, stands in for the one that adds it.
        let tree = format!("{published}^{{tree}}");
        let tree = testgit::run(&repo, &["rev-parse", &tree])
            .out
            .trim()
            .to_owned();
        let stand_in = commit_tree(&repo, &tree, &[&published], "evil");
        assert!(testgit::run(&repo, &["replace", &evil, &stand_in]).ok());
        let scan = pushed(&repo, &url, &update(&tip, &published)).unwrap();
        assert_eq!(refused(&scan), [("evil.sh", "forge-token")]);
        testgit::run(&repo, &["replace", "-d", &evil]);

        // A graft gives the tip the published commit as its only parent.
        let grafts = testgit::run(&repo, &["rev-parse", "--git-path", "info/grafts"])
            .out
            .trim()
            .to_owned();
        let grafts = repo.join(grafts);
        std::fs::create_dir_all(grafts.parent().unwrap()).unwrap();
        std::fs::write(&grafts, format!("{tip} {published}\n")).unwrap();
        let scan = pushed(&repo, &url, &update(&tip, &published)).unwrap();
        assert_eq!(refused(&scan), [("evil.sh", "forge-token")]);
    }

    /// SQ-7: a commit's message and an annotated tag's are published with them, and read for
    /// credentials. An address in a message — a trailer's — is not refused.
    #[test]
    fn a_credential_in_a_commit_or_tag_message_is_refused_at_push_and_a_trailer_is_not() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "one\n").unwrap();
        let published = commit_all(&repo, "one");
        std::fs::write(repo.join("f"), "two\n").unwrap();
        let ordinary = commit_all(
            &repo,
            &format!(
                "Two\n\nCo-Authored-By: Ada <{0}>\nSigned-off-by: Ada <{0}>",
                address()
            ),
        );
        let scan = pushed(&repo, "/r.git", &update(&ordinary, &published)).unwrap();
        assert_eq!(refused(&scan), []);

        std::fs::write(repo.join("f"), "three\n").unwrap();
        let told = commit_all(&repo, &format!("Three\n\nuse {} to push", key()));
        let scan = pushed(&repo, "/r.git", &update(&told, &ordinary)).unwrap();
        let short = &told[..12];
        assert_eq!(
            refused(&scan),
            [(
                format!("commit {short} (its message)").as_str(),
                "forge-token"
            )]
        );
        assert_eq!(scan.refused[0].line, 3);
        let said = refusal(Stopped::Push, &scan.refused);
        assert!(!said.contains(&key()), "{said}");

        testgit::run(
            &repo,
            &[
                "tag",
                "-a",
                "-m",
                &format!("v1\n\n{}", key()),
                "v1",
                &ordinary,
            ],
        );
        let tag = testgit::run(&repo, &["rev-parse", "v1"])
            .out
            .trim()
            .to_owned();
        let update = format!("refs/tags/v1 {tag} refs/tags/v1 {NOTHING}\n");
        let scan = pushed(&repo, "/r.git", &update).unwrap();
        assert!(
            refused(&scan).contains(&("tag refs/tags/v1 (its message)", "forge-token")),
            "{:?}",
            scan.refused
        );
    }

    /// An object written as `text`, of git's type `kind`, as `hash-object` stores it.
    fn object(repo: &Path, kind: &str, text: &str) -> String {
        let file = repo.parent().unwrap().join(format!("{kind}.object"));
        std::fs::write(&file, text).unwrap();
        let made = testgit::run(
            repo,
            &["hash-object", "-t", kind, "-w", &file.display().to_string()],
        );
        assert!(made.ok(), "{}", made.err);
        made.out.trim().to_owned()
    }

    /// #1133: a commit object publishes every line it holds, not only its message: a header
    /// git keeps for itself (a merged tag's whole text, under `mergetag`) or one it does not
    /// know. An annotated tag's own header lines are published with it too. Each is read for
    /// credentials, as the message is; the people a header names are not refused.
    #[test]
    fn a_credential_in_a_commits_or_tags_header_lines_is_refused_at_push() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "one\n").unwrap();
        let published = commit_all(&repo, "one");
        let tree = testgit::run(&repo, &["rev-parse", "HEAD^{tree}"])
            .out
            .trim()
            .to_owned();
        let who = format!("Ada <{}> 1 +0000", address());
        let header = |extra: &str| {
            format!(
                "tree {tree}\nparent {published}\nauthor {who}\ncommitter {who}\n{extra}\n\nplain\n"
            )
        };
        // The people a commit's header names are not a finding.
        let plain = object(&repo, "commit", &header("x-note nothing here"));
        let scan = pushed(&repo, "/r.git", &update(&plain, &published)).unwrap();
        assert_eq!(refused(&scan), []);

        for extra in [
            format!("x-note {}", key()),
            format!(
                "mergetag object {published}\n type commit\n tag v0\n tagger {who}\n \n told {}",
                key()
            ),
        ] {
            let told = object(&repo, "commit", &header(&extra));
            let scan = pushed(&repo, "/r.git", &update(&told, &published)).unwrap();
            let short = &told[..12];
            assert_eq!(
                refused(&scan),
                [(
                    format!("commit {short} (its header)").as_str(),
                    "forge-token"
                )],
                "{extra}"
            );
            assert!(!refusal(Stopped::Push, &scan.refused).contains(&key()));
        }

        let tag = object(
            &repo,
            "tag",
            &format!(
                "object {published}\ntype commit\ntag v2\ntagger {who}\nx-note {}\n\nv2\n",
                key()
            ),
        );
        let update = format!("refs/tags/v2 {tag} refs/tags/v2 {NOTHING}\n");
        let scan = pushed(&repo, "/r.git", &update).unwrap();
        assert_eq!(
            refused(&scan),
            [("tag refs/tags/v2 (its header)", "forge-token")],
        );
    }

    /// #1133: what git writes a message in is the repository's config to choose
    /// (`i18n.logOutputEncoding`), and a message written in an encoding the scan does not read
    /// would be read as nothing. The push scan asks for UTF-8 whatever the config says.
    #[test]
    fn a_messages_credential_is_found_whatever_encoding_the_repository_asks_git_to_write_in() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "one\n").unwrap();
        let published = commit_all(&repo, "one");
        std::fs::write(repo.join("f"), "two\n").unwrap();
        let told = commit_all(&repo, &format!("Two\n\nuse {} to push", key()));
        testgit::run(&repo, &["config", "i18n.logOutputEncoding", "UTF-16"]);
        let scan = pushed(&repo, "/r.git", &update(&told, &published)).unwrap();
        let short = &told[..12];
        assert_eq!(
            refused(&scan),
            [(
                format!("commit {short} (its message)").as_str(),
                "forge-token"
            )]
        );
    }

    /// #1133: the message a chat's own commit is about to be made with is read at commit, for
    /// credentials only, as a push reads it, and the staged diff is the commit scan's.
    #[test]
    fn a_credential_in_the_message_being_committed_is_refused_and_a_trailer_is_not() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "one\n").unwrap();
        commit_all(&repo, "one");

        let plain = format!("Two\n\nCo-Authored-By: Ada <{}>\n", address());
        assert_eq!(refused(&message_checked(&repo, &plain)), []);

        let told = format!("Two\n\nuse {} to push\n", key());
        let scan = message_checked(&repo, &told);
        assert_eq!(refused(&scan), [(MESSAGE, "forge-token")]);
        assert_eq!(scan.refused[0].line, 3);
        assert!(!refusal(Stopped::Commit, &scan.refused).contains(&key()));

        // A line that only looks like the scissors, with text of the message's own in front,
        // cuts nothing.
        let written = format!(
            "Two\nsee ------------------------ >8 ------------------------\n{}\n",
            key()
        );
        assert_eq!(
            refused(&message_checked(&repo, &written)),
            [(MESSAGE, "forge-token")]
        );
    }

    /// What git keeps below a scissors line is committed wherever nothing cuts there
    /// (`--cleanup=verbatim` or `whitespace`, no `-v`), and the hook cannot tell which, so it is
    /// read. Below the line, a credential the repository already holds in a file the commit
    /// changes is not new: that is the diff `commit -v` shows there, which git cuts.
    #[test]
    fn a_credential_below_the_scissors_line_is_refused_unless_the_commit_already_holds_it() {
        let (_dir, repo) = repo();
        let cut = "# ------------------------ >8 ------------------------";
        std::fs::write(repo.join("f"), format!("T={}\n", key())).unwrap();
        commit_all(&repo, "one");

        let other = ["ghp", "_9876543210fedcbaFEDCBA"].concat();
        for below in [
            format!("{other}\n"),
            format!("diff --git a/f b/f\n-T={other}\n"),
            format!("+T={other}\n"),
        ] {
            let message = format!("Two\n{cut}\n{below}");
            let scan = message_checked(&repo, &message);
            assert_eq!(refused(&scan), [(MESSAGE, "forge-token")], "{message}");
            assert_eq!(scan.refused[0].line, below.lines().count() + 2);
        }
        // Nothing staged: what HEAD holds is in no file the commit changes, so it is read.
        let unchanged = format!("Two\n{cut}\n T={}\n", key());
        assert_eq!(
            refused(&message_checked(&repo, &unchanged)),
            [(MESSAGE, "forge-token")]
        );

        // `commit -v` removing the credential: the diff below the line shows it, and HEAD
        // holds it in the file the commit changes.
        std::fs::write(repo.join("f"), "one\n").unwrap();
        testgit::run(&repo, &["add", "f"]);
        let verbose = format!(
            "Remove it\n{cut}\n# Do not modify or remove the line above.\n# Everything below \
             it will be ignored.\ndiff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-T={}\n+one\n",
            key()
        );
        assert_eq!(refused(&message_checked(&repo, &verbose)), []);
        // Above the line the same value is the message's own, and read as ever.
        let above = format!("Remove T={}\n{cut}\n-T={}\n", key(), key());
        let scan = message_checked(&repo, &above);
        assert_eq!(refused(&scan), [(MESSAGE, "forge-token")]);
        assert_eq!(scan.refused[0].line, 1);
    }

    /// git's comment mark may be several characters (`core.commentString`, or `core.commentChar`
    /// set to more than one), and its scissors line is that mark, a space and the cut: a
    /// `commit -v` removing a credential under one is not refused for it. A mark git is not set
    /// to cuts nothing, a credential HEAD does not hold is read below the cut as ever, and the
    /// one a commit stages is the staged diff's to refuse.
    #[test]
    fn a_scissors_line_under_a_comment_mark_of_several_characters_cuts() {
        for key_name in ["core.commentString", "core.commentChar"] {
            let (_dir, repo) = repo();
            std::fs::write(repo.join("f"), format!("T={}\n", key())).unwrap();
            commit_all(&repo, "one");
            let set = testgit::run(&repo, &["config", key_name, "//"]);
            assert!(set.ok(), "{}", set.err);
            std::fs::write(repo.join("f"), "one\n").unwrap();
            testgit::run(&repo, &["add", "f"]);
            let verbose = |mark: &str, removed: &str| {
                format!(
                    "Remove it\n{mark} ------------------------ >8 ------------------------\n\
                     {mark} Do not modify or remove the line above.\n{mark} Everything below \
                     it will be ignored.\ndiff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n\
                     -T={removed}\n+one\n"
                )
            };
            assert_eq!(
                refused(&message_checked(&repo, &verbose("//", &key()))),
                [],
                "{key_name}"
            );
            for mark in ["%%", "///"] {
                let scan = message_checked(&repo, &verbose(mark, &key()));
                assert_eq!(
                    refused(&scan),
                    [(MESSAGE, "forge-token")],
                    "{key_name} {mark}"
                );
            }
            let other = ["ghp", "_9876543210fedcbaFEDCBA"].concat();
            assert_eq!(
                refused(&message_checked(&repo, &verbose("//", &other))),
                [(MESSAGE, "forge-token")],
                "{key_name}"
            );
            std::fs::write(repo.join("f"), format!("T={other}\n")).unwrap();
            testgit::run(&repo, &["add", "f"]);
            let staged = checked(&repo).unwrap();
            assert_eq!(refused(&staged), [("f", "forge-token")], "{key_name}");
        }
    }

    /// `commit -v -v` puts the unstaged diff below the cut too. A credential only the working
    /// tree holds is in no commit and not in the index, and a message that carries it below a
    /// line the hook cannot tell git cuts is refused: a false refusal that fails closed, kept,
    /// since letting it through would let a message carry a credential nothing else does.
    #[test]
    fn a_credential_only_the_working_tree_holds_is_refused_below_the_cut() {
        let (_dir, repo) = repo();
        std::fs::write(repo.join("f"), "one\n").unwrap();
        commit_all(&repo, "one");
        std::fs::write(repo.join("f"), "two\n").unwrap();
        testgit::run(&repo, &["add", "f"]);
        std::fs::write(repo.join("f"), format!("two\nT={}\n", key())).unwrap();
        let message = format!(
            "Two\n# ------------------------ >8 ------------------------\n\
             diff --git c/f i/f\n--- c/f\n+++ i/f\n@@ -1 +1 @@\n-one\n+two\n\
             --------------------------------------------------\nChanges not staged for commit:\n\
             diff --git i/f w/f\n--- i/f\n+++ w/f\n@@ -1 +1,2 @@\n two\n+T={}\n",
            key()
        );
        assert_eq!(
            refused(&message_checked(&repo, &message)),
            [(MESSAGE, "forge-token")]
        );
    }

    #[test]
    fn a_sections_file_is_read_from_its_diff_line_where_both_sides_name_it() {
        assert_eq!(header_path("a/x y b/x y").as_deref(), Some("x y"));
        assert_eq!(header_path("a/x b/y"), None);
        assert_eq!(
            header_path(r#""a/t\there" "b/t\there""#).as_deref(),
            Some("t\there")
        );
        assert_eq!(header_path("a/ b"), None);
    }

    #[test]
    fn a_binary_line_in_a_section_whose_file_cannot_be_named_refuses() {
        let diff = "diff --git a/x b/y\nindex 1..2 100644\nBinary files a/x and b/y differ\n";
        assert!(in_diff_alone(diff).is_err());
        let deleted = "diff --git a/x b/y\nBinary files a/x and /dev/null differ\n";
        assert!(in_diff_alone(deleted).is_ok());
    }
}

/// **One private key has one fingerprint in every scan** (ADR 0141, #10574): over its material,
/// so an entry for one key lets that key through a commit and a push, and no other key with the
/// same header.
#[cfg(test)]
mod private_key_tests {
    use super::*;
    use crate::testgit;

    fn header() -> String {
        ["-----BEGIN ", "PRIVATE KEY-----"].concat()
    }

    /// A made-up key whose material is told apart by `mark`.
    fn pem(mark: &str) -> String {
        let end = header().replace("BEGIN", "END");
        let line = format!("MIIEvQIBADANBgkqhkiG9w0{mark}").repeat(2);
        format!("{}\n{line}\n{line}\n{end}\n", header())
    }

    fn print_of(text: &str) -> String {
        let keys = secretshape::private_keys(text);
        assert_eq!(keys.len(), 1);
        keys[0].fingerprint()
    }

    fn entry(fingerprint: &str) -> String {
        format!("[[allow]]\nfingerprint = \"{fingerprint}\"\nreason = \"a test server's key\"\n")
    }

    /// A repository holding `allowlist` and `notes.md` at `HEAD`.
    fn repo(allowlist: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let repo = base.join("work");
        let made = testgit::run(
            &base,
            &[
                "init",
                "-q",
                "-b",
                "main",
                "--separate-git-dir",
                &base.join("work.git").display().to_string(),
                &repo.display().to_string(),
            ],
        );
        assert!(made.ok(), "{}", made.err);
        testgit::run(&repo, &["config", "user.name", "t"]);
        testgit::run(&repo, &["config", "user.email", "t@example.invalid"]);
        std::fs::write(repo.join(scanallow::FILE), allowlist).unwrap();
        std::fs::write(repo.join("notes.md"), "notes\n").unwrap();
        commit(&repo, "one");
        (dir, repo)
    }

    fn commit(repo: &Path, message: &str) -> String {
        testgit::run(repo, &["add", "-A"]);
        let made = testgit::run(repo, &["commit", "-q", "-m", message]);
        assert!(made.ok(), "{}", made.err);
        testgit::run(repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned()
    }

    /// What the commit scan refuses of `text` staged as `file`, then what the push scan refuses
    /// of the commit made of it.
    fn refused_by_both(repo: &Path, file: &str, text: &str) -> (Vec<Finding>, Vec<Finding>) {
        let before = testgit::run(repo, &["rev-parse", "HEAD"])
            .out
            .trim()
            .to_owned();
        std::fs::write(repo.join(file), text).unwrap();
        testgit::run(repo, &["add", "-A"]);
        let staged = checked(repo).unwrap().refused;
        let head = commit(repo, "two");
        let update = format!("refs/heads/main {head} refs/heads/main {before}\n");
        let sent = pushed_within(repo, &update, &[], None).unwrap().refused;
        (staged, sent)
    }

    #[test]
    fn one_entry_lets_one_key_through_a_commit_and_a_push_and_no_other_with_its_header() {
        let (_dir, repo) = repo(&entry(&print_of(&pem("BAQEFAASC"))));

        let (staged, sent) = refused_by_both(&repo, "a.pem", &pem("BAQEFAASC"));
        assert_eq!((staged, sent), (vec![], vec![]));

        let (staged, sent) = refused_by_both(&repo, "b.pem", &pem("Zz9EFAASC"));
        for found in [staged, sent] {
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!((found[0].path.as_str(), found[0].line), ("b.pem", 1));
            assert_eq!(found[0].rule, secretshape::PRIVATE_KEY);
            assert_eq!(found[0].fingerprint, print_of(&pem("Zz9EFAASC")));
        }
    }

    /// The file's text, for a diff that must not need it.
    fn unread(_: &str, _: &str) -> Result<String, String> {
        Err("the file was read".to_owned())
    }

    #[test]
    fn material_is_looked_up_in_its_file_only_where_a_header_may_stand_above_it() {
        let line = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC".repeat(2);
        let shown = |start: usize, above: &str| {
            format!(
                "diff --git a/k b/k\n--- a/k\n+++ b/k\n@@ -{start} +{start},2 @@\n {above}\n+{line}\n"
            )
        };
        // The diff shows every line above it, and none is a header.
        let read = in_diff(&shown(1, "notes"), &mut unread).unwrap();
        assert_eq!(read.found, Vec::new());
        // A header the diff shows, and one that may stand above what it shows.
        for (start, above) in [(1, header()), (2, line.clone())] {
            let whole = format!("{}\n{line}\n{line}\n", header());
            let mut asked = 0;
            let read = in_diff(&shown(start, &above), &mut |_, _| {
                asked += 1;
                Ok(whole.clone())
            })
            .unwrap();
            assert_eq!(asked, 1, "from line {start}");
            assert_eq!(read.found.len(), 1, "from line {start}: {:?}", read.found);
            assert_eq!(read.found[0].fingerprint, print_of(&whole));
        }
    }

    #[test]
    fn an_entry_made_from_the_header_line_alone_lets_no_key_through() {
        let (_dir, repo) = repo(&entry(&scanallow::fingerprint(&header())));

        let (staged, sent) = refused_by_both(&repo, "a.pem", &pem("BAQEFAASC"));

        assert_eq!((staged.len(), sent.len()), (1, 1));
    }

    #[test]
    fn new_material_under_a_header_that_was_there_is_a_new_key() {
        let (_dir, repo) = repo(&entry(&print_of(&pem("BAQEFAASC"))));
        refused_by_both(&repo, "a.pem", &pem("BAQEFAASC"));

        let (staged, sent) = refused_by_both(&repo, "a.pem", &pem("Zz9EFAASC"));

        assert_eq!((staged.len(), sent.len()), (1, 1));
        // And a line beside a key that was there names no key again.
        let text = format!("# the key\n{}", pem("Zz9EFAASC"));
        assert_eq!(refused_by_both(&repo, "a.pem", &text), (vec![], vec![]));
    }

    #[test]
    fn a_header_quoted_in_a_document_is_no_finding() {
        let (_dir, repo) = repo("");
        let text = format!("It starts with\n\n{}\n\nand then the key.\n", header());

        assert_eq!(refused_by_both(&repo, "doc.md", &text), (vec![], vec![]));
    }

    #[test]
    fn a_key_in_a_message_is_refused_and_one_a_verbose_commit_shows_is_not() {
        let (_dir, repo) = repo("");
        let scan = message_checked(&repo, &format!("Add it\n\n{}", pem("BAQEFAASC")));
        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
        assert_eq!(scan.refused[0].line, 3);

        std::fs::write(repo.join("a.pem"), pem("BAQEFAASC")).unwrap();
        testgit::run(&repo, &["add", "a.pem"]);
        let cut = "# ------------------------ >8 ------------------------";
        let shown = |text: &str| {
            let lines: String = text.lines().map(|line| format!("+{line}\n")).collect();
            format!("Add it\n{cut}\n{lines}")
        };
        let held = message_checked(&repo, &shown(&pem("BAQEFAASC")));
        assert_eq!(held.refused, []);
        let other = message_checked(&repo, &shown(&pem("Zz9EFAASC")));
        assert_eq!(other.refused.len(), 1, "{:?}", other.refused);
    }
}
