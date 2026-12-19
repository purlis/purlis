// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which pushes touch CI files, and what they change** (ADR 0128 D8.3).
//!
//! A pipeline file runs code as the person (GitLab) or with the repository's secrets (both), so a
//! push that changes one is held for the person's press. **What decides it is the tree diff of the
//! new tip against the base**, never a ref's name or a commit's message:
//!
//! - the base is **the tip the forge has of that branch**, or, for a branch the forge has no tip
//!   for, **the default branch's tip** as the forge reports it for this push, so a new branch that
//!   adds or changes a workflow against the default branch is in the diff;
//! - CI files the new tip holds **byte for byte as one protected branch it merged has them on the
//!   forge now** (an integration branch a merge of the default branch was made into, #8588) are no
//!   change of the push's, as one the branch's own old tip had is not ([`check_push_vouched`]):
//!   such a merge carries the integration branch's own workflows, which differ from the default
//!   branch's. Only a branch whose rules stop a direct push vouches
//!   ([`super::HeldForge::protected_tips`], #8728), and one vouches for all or none (#8715);
//! - the same diff covers **every other way a ref moves**: a REST `POST …/git/refs`, a `PATCH`,
//!   GraphQL's `createRef` and `updateRef`. Their target is a commit, and it is diffed the same
//!   way: its **tree** against the base's, wherever the objects came from. GitHub shares objects
//!   between a repository and its forks, so a ref can be created at a commit nobody pushed to this
//!   repository; a commit's own change from its parent says nothing of how its tree differs from
//!   the base's.
//! - **a diff that cannot be computed refuses the push** ([`PushCheck::Refuse`]): an object the
//!   clone does not have, a path the app cannot read. It is never allowed and never guessed.
//! - **what the ask can show never decides** (#8275): which files are CI files is read from the
//!   tree entries, whatever their size, and only the CI files' patches are read for the ask. Where
//!   they do not all fit what the ask shows ([`MOST_DIFF`] in all), they are shown **smallest
//!   file first**, so a large file a chat adds never takes the room a small change is shown in.
//!   **A CI file goes unshown only when its own patch is more than the ask shows**, and at most
//!   [`MOST_UNSHOWN`] of them: it is still held, and the ask says plainly that its lines are not
//!   shown ([`too_large_to_show`]). Where one that is not shown would fit alone, the files only do
//!   not fit together, and the push is refused, never held with a small change said to be too
//!   large. A file that is not a CI file is never read for the ask at all, so its size never
//!   refuses a push.
//!   A commit it is compared with (the forge's tip of the default branch, or of the branch) that
//!   the clone has not fetched yet is fetched first, with the route's own credential, and only a
//!   fetch that fails refuses, as a push purlis could not check ([`PushCheck::CannotCheck`],
//!   #8243).
//!
//! **A push whose CI files differ from the default branch's only because that branch moved** (each
//! is at the tip as it is at the merge base of the tip and the default branch's tip) is not the
//! branch's change: it is refused, with the merge that clears it, and nobody is asked
//! ([`PushCheck::BehindDefault`], #8377). One CI file the branch itself changed holds the push.
//!
//! **Which paths are CI files is decided by the path alone, never by reading a file.** A push is
//! held if it adds, changes, deletes or renames:
//!
//! - on GitHub, anything under `.github/` (workflows, local actions, reusable workflows and what
//!   they reference) and any file named `action.yml` or `action.yaml`, in any case, anywhere;
//! - on GitLab, **any file whose name ends in `.yml` or `.yaml`, in any case, anywhere in the
//!   tree**, and the project's configured pipeline file (`ci_config_path`, read from the forge at
//!   each push) whatever it is called. A GitLab `local:` include must be a YAML file, so this
//!   covers every include without working out the include graph. The cost is an ask for a YAML-only
//!   edit that no pipeline includes.
//!
//! Five review rounds each found inputs on which the YAML reader here and GitLab's loader disagree
//! (tags, merge keys, document markers, line breaks, interpolation of keys), so the include graph
//! is not parsed and no pipeline file is read to decide anything.

use super::{Counted, Trees};
use crate::forge::Kind;
use crate::mergehold::HeadSha;

/// The most of a diff the ask shows, of all its CI files together, the smallest files first. A CI
/// file whose own patch is more than this is held all the same, and shown by its line counts
/// alone ([`too_large_to_show`]); files that only do not fit together refuse the push.
pub const MOST_DIFF: usize = 256 * 1024;

/// The most CI files one ask leaves unshown, each because its own patch is more than
/// [`MOST_DIFF`]. More refuses the push, so the reads of one check stay bounded.
pub const MOST_UNSHOWN: usize = 8;

/// The pipeline file GitLab reads where the project names none.
pub const GITLAB_DEFAULT: &str = ".gitlab-ci.yml";

/// **What a push changes in CI files**, as the ask shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CiDiff {
    /// The commit the new tip was compared with.
    pub against: HeadSha,
    /// The CI files the push adds, changes or removes, sorted.
    pub files: Vec<String>,
    /// The changed lines of those files, as git writes a patch. Only CI files are in it, and only
    /// those that fit what the ask shows ([`ChangedFile::shown`]).
    pub diff: String,
    /// How many other files the push sends, which are not CI files and are not shown.
    pub others: usize,
    /// **Every file the push sends, with its line counts** (#8275), sorted by path: the tip
    /// against the base the push is made on (the branch's tip on the forge, or the default
    /// branch's for a new branch), never the default branch the CI files are judged against.
    /// What a summary of the push draws (#8274), whatever the size of each.
    pub changes: Vec<ChangedFile>,
    /// The message of the commit the push makes, as it will be sent.
    pub message: String,
}

/// **One file a push changes**, as the ask summarises it (#8274).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangedFile {
    /// The path, as the tip has it (or the base, for a file the push removes).
    pub path: String,
    /// The lines it adds, or `None` where git counts none (a binary file) or could not say.
    pub added: Option<u64>,
    /// The lines it removes, likewise.
    pub removed: Option<u64>,
    /// Whether it is a CI file this push changes: what holds the push.
    pub ci: bool,
    /// Whether its changed lines are in [`CiDiff::diff`]. A file that is not a CI file never is.
    pub shown: bool,
    /// Whether the new tip has no such file: the push removes it. `false` where git counted
    /// nothing for it.
    pub gone: bool,
}

/// **The line the ask draws for a CI file whose lines are not shown**, because its own patch is
/// more than the ask shows (#8275): the lines it adds and removes, apart, and a file
/// the push removes said to be removed, never pointed at in the new tip that lacks it. Approving
/// pushes it unseen, which the line says plainly.
pub fn too_large_to_show(file: &ChangedFile) -> String {
    let (added, removed) = (file.added.unwrap_or(0), file.removed.unwrap_or(0));
    if file.gone {
        format!(
            "{}: removed, −{removed} lines, too large to show here. Approving removes it unseen",
            file.path
        )
    } else {
        format!(
            "{}: +{added} / −{removed} lines, too large to show here. Read it at the new tip \
             before you approve: approving pushes it unseen",
            file.path
        )
    }
}

/// What a push's tree diff says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushCheck {
    /// The push changes no CI file: the proxy lets it through its ordinary rules.
    NoCiFiles,
    /// The push changes CI files: it is held, with this diff.
    Hold(CiDiff),
    /// **The CI files the push would change differ from the default branch's only because that
    /// branch moved** (#8377): each is at the tip as it is where the branch last took the default
    /// branch in. Nothing of the branch's own is judged, so nobody is asked: the push is refused
    /// with [`behind_default_said`], and merging the default branch clears it. These are the
    /// files, sorted.
    BehindDefault(Vec<String>),
    /// The diff could not be computed, or cannot be shown: the push is refused, for this reason.
    Refuse(String),
    /// A commit the push is compared with could not be read, even once fetched from the forge
    /// (#8243), so purlis could not look: the push is refused, never let through, and trying
    /// again reads it again. The reason is purlis's, never git's own line
    /// ([`cannot_check_said`]).
    CannotCheck(String),
}

/// **The sentence of a push purlis could not check**, because `why` ("it could not fetch …"): not
/// that it may change CI files, which nobody looked at, and that pushing again is the way on.
pub fn cannot_check_said(why: &str) -> String {
    format!(
        "purlis could not check this push for CI files, because {why}. Nothing was sent: push \
         again in a minute, which reads it again."
    )
}

/// The longest default branch name the merge command spells out ([`behind_default_why`]).
const MOST_SPELLED: usize = 60;

/// **What the chat is told of a push refused as [`PushCheck::BehindDefault`]**: that nobody was
/// asked, and [`behind_default_why`].
pub fn behind_default_said(default: &str, files: &[String]) -> String {
    format!(
        "purlis sent nothing and asked nobody: {}",
        behind_default_why(default, files)
    )
}

/// **Why such a push is refused, and the way on**: the default branch `default` changed CI files
/// since the branch last merged it, the command that merges it, then the files. The command comes
/// before any path and only the first file is named, so a reason cut at git's 200 bytes still
/// carries the way on. A name that is long, or holds a character a shell may read, is never
/// written into the command.
pub fn behind_default_why(default: &str, files: &[String]) -> String {
    let plain = (1..=MOST_SPELLED).contains(&default.len())
        && default
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b));
    let (named, base) = if plain {
        (format!("`{default}`"), default)
    } else {
        ("the default branch".to_owned(), "<default branch>")
    };
    let first = files
        .first()
        .map_or_else(String::new, |path| crate::askoutcome::code(path));
    let more = match files.len() {
        0 | 1 => String::new(),
        n => format!(" and {} more", n - 1),
    };
    format!(
        "{named} has newer CI files than this branch. Run \
         `purlis worktree update --merge --base origin/{base}`, then push again \
         ({first}{more})."
    )
}

/// **Whether pushing `tip`, as `against`'s successor, touches CI files** on a forge of `kind`.
///
/// `ci_config` is the project's own `ci_config_path` as the forge reports it for this push (GitLab
/// only; `None` where the project sets none), read at each push and never cached.
pub fn check_push(
    kind: Kind,
    ci_config: Option<&str>,
    trees: &dyn Trees,
    against: &HeadSha,
    tip: &HeadSha,
) -> PushCheck {
    check_push_since(kind, ci_config, trees, against, None, tip)
}

/// **Whether pushing `tip` puts CI files on the forge that differ from `against`'s**, the default
/// branch's tip now, for a branch the push creates as for one that is there.
///
/// A CI file of `tip` that is not what `against` holds is a change, however the branch came by it:
/// a rebase onto the current default branch brings that branch's CI files in, and so is clean,
/// while a tip built on an older commit, with that commit's CI files, is never sent as it is. The
/// one exception is `already`, the branch's old tip on the forge, for a push to a branch that is
/// there: a file the push leaves as it was at `already` is not a change the push makes, whatever
/// it differs from `against` by. Where there is no `already` (a new branch) nothing is excepted.
///
/// Where every such file is at the tip as it is at the merge base of the tip and `against`, only
/// the default branch moved: [`PushCheck::BehindDefault`], refused with the merge that clears it
/// and asked of nobody (#8377). Where any of them differs from the merge base, the branch changed
/// it, and the push is held ([`PushCheck::Hold`]).
pub fn check_push_since(
    kind: Kind,
    ci_config: Option<&str>,
    trees: &dyn Trees,
    against: &HeadSha,
    already: Option<&HeadSha>,
    tip: &HeadSha,
) -> PushCheck {
    check_push_merged(kind, ci_config, trees, against, already, &[], tip)
}

/// **What the gate makes of a push** (#8588, #8715): [`check_push_since`], and, only where that
/// would not let the push through, [`check_push_merged`] with the tips of the forge's protected
/// branches (`protected`, asked for then and never before) that `tip` merged. A refusal is
/// looked at again too: a merge with more CI files than the ask can name is refused for their
/// number before any is vouched for. Fails closed: a forge that does not say which branches are
/// protected, a quarantine that cannot list `tip`'s history, no protected tip in it, or a second
/// run that vouches for nothing or cannot compare leaves the first verdict as it was.
pub fn check_push_vouched(
    kind: Kind,
    ci_config: Option<&str>,
    quarantine: &super::Quarantine,
    against: &HeadSha,
    already: Option<&HeadSha>,
    tip: &HeadSha,
    protected: impl FnOnce() -> Result<Vec<HeadSha>, String>,
) -> PushCheck {
    let trees = quarantine.trees();
    let checked = check_push_since(kind, ci_config, &trees, against, already, tip);
    // One only behind the default branch is looked at again too: a branch cut from a protected
    // branch that is itself behind carries that branch's CI files, which it vouches for (#8377).
    if !matches!(
        checked,
        PushCheck::Hold(_) | PushCheck::BehindDefault(_) | PushCheck::Refuse(_)
    ) {
        return checked;
    }
    let Ok(protected) = protected() else {
        return checked;
    };
    let merged = quarantine.merged_tips(&protected, against, tip);
    if merged.is_empty() {
        return checked;
    }
    match check_push_merged(kind, ci_config, &trees, against, already, &merged, tip) {
        PushCheck::NoCiFiles => PushCheck::NoCiFiles,
        // Vouched for by none: the first verdict stands, whatever the second run made of it.
        _ => checked,
    }
}

/// **[`check_push_since`], less what `tip` merged from one protected branch** (#8588, #8715).
///
/// `merged` are the tips of branches the forge protects that `tip` contains and the default branch
/// does not ([`super::Quarantine::merged_tips`]): an integration branch a merge of `main` was made
/// into, say. Where **one** of them holds every CI file the push would otherwise be held for, byte
/// for byte and mode included, and lacks every one the push deletes, those files are already on
/// the forge as that branch has them, so they are no change of the push's own. Files are never
/// vouched for by two branches at once: a workflow from one and another from a second is a tree
/// neither has, and is held whole. A file no one of them accounts for is still the push's: a
/// conflict resolved by hand in a workflow, a workflow of a branch the forge does not protect, or
/// of one that has moved on since it was merged. Each of `merged` costs one tree diff, never a
/// read per file.
pub fn check_push_merged(
    kind: Kind,
    ci_config: Option<&str>,
    trees: &dyn Trees,
    against: &HeadSha,
    already: Option<&HeadSha>,
    merged: &[HeadSha],
    tip: &HeadSha,
) -> PushCheck {
    // The commits the push is compared with are the forge's own, and the clone may not have
    // fetched them yet (main moved since): fetched first, and a failure is "could not check".
    for compared in std::iter::once(against).chain(already) {
        if let Err(why) = trees.compared(compared) {
            return PushCheck::CannotCheck(why);
        }
    }
    let changed = match trees.changed(against, tip) {
        Ok(changed) => changed,
        Err(why) => {
            return PushCheck::Refuse(format!(
                "purlis could not compare the push with {}: {why}",
                short(against)
            ));
        }
    };
    if changed.is_empty() {
        return PushCheck::NoCiFiles;
    }
    let matcher = match kind {
        Kind::GitHub => Matcher::github(),
        Kind::GitLab => Matcher::gitlab(ci_config),
    };
    let mut files: Vec<String> = changed
        .into_iter()
        .filter(|path| matcher.matches(path))
        .collect();
    files.sort();
    files.dedup();
    if let Some(already) = already
        && !files.is_empty()
    {
        let moved = match trees.changed(already, tip) {
            Ok(moved) => moved,
            Err(why) => {
                return PushCheck::Refuse(format!(
                    "purlis could not compare the push with the branch's tip {}: {why}",
                    short(already)
                ));
            }
        };
        files.retain(|path| moved.contains(path));
    }
    if !files.is_empty() {
        for branch in merged {
            let differs = match trees.changed(branch, tip) {
                Ok(differs) => differs,
                Err(why) => {
                    return PushCheck::Refuse(format!(
                        "purlis could not compare the push with the protected branch tip {} it \
                         merged: {why}",
                        short(branch)
                    ));
                }
            };
            let differs: std::collections::HashSet<String> = differs.into_iter().collect();
            if files.iter().all(|path| !differs.contains(path)) {
                return PushCheck::NoCiFiles;
            }
        }
    }
    if files.is_empty() {
        return PushCheck::NoCiFiles;
    }
    // **Only the default branch moved** (#8377): every CI file that differs from its tip is at the
    // push's tip as it is at the merge base, a commit of the default branch's own history (an
    // ancestor of the forge's own tip, whatever the chat sent). An older copy of the default
    // branch's files is not the branch's change, so nobody is asked; it is still not sent, as
    // running an older workflow is what the hold prevents. A merge base that cannot be read, or a
    // file that differs from it (added, changed or removed by the branch), keeps the push held.
    let own = trees
        .merge_base(tip, against)
        .and_then(|base| trees.changed(&base, tip))
        .map(|own| own.into_iter().collect::<std::collections::HashSet<_>>());
    if let Ok(own) = own
        && !files.iter().any(|path| own.contains(path))
    {
        return PushCheck::BehindDefault(files);
    }
    // Refused on its paths before any patch is read: the ask names every CI file in one row, and
    // a list it could not show is not read for it at all. This also bounds how many there are.
    if files.join(", ").chars().count() > super::prepare::MOST_ROW {
        return PushCheck::Refuse(
            "the changed CI files' paths are longer than purlis shows".to_owned(),
        );
    }
    // Counted from the trees, never cut by what the ask shows: a file's size decides nothing.
    let counted = match trees.counted(against, tip) {
        Ok(counted) => counted,
        Err(why) => {
            return PushCheck::Refuse(format!(
                "purlis could not count the lines the push changes: {why}"
            ));
        }
    };
    // Looked up by path: both lists are as long as the push makes them.
    let counts: std::collections::HashMap<&str, &Counted> = counted
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let lines_of = |path: &str| counts.get(path).map(|file| file.lines);
    // The CI files' patch, in one read where it fits what the ask shows. Where it does not, the
    // files are taken smallest first, by the size of the file at both sides, and the longest run
    // of them that fits is found by halving: a large file never takes the room of a smaller one,
    // whatever its path sorts as (#8275), and git is asked at most once more than the halvings of
    // the list, never once a file. A file left out is then read alone (below), and stays unshown
    // only where it is too large by itself.
    let unread = |why: String| {
        PushCheck::Refuse(format!(
            "purlis could not read what the push changes in {}: {why}",
            files.join(", ")
        ))
    };
    let mut diff = String::new();
    let mut unshown = Vec::new();
    match trees.patch_within(against, tip, &files, MOST_DIFF) {
        Ok(Some(whole)) => diff = whole,
        Ok(None) => {
            let sizes = match trees.sizes(against, tip, &files) {
                Ok(sizes) => sizes,
                Err(why) => return unread(why),
            };
            let size: std::collections::HashMap<&str, u64> = sizes
                .iter()
                .map(|(path, size)| (path.as_str(), *size))
                .collect();
            let mut order: Vec<&String> = files.iter().collect();
            // A file whose size git did not give goes last: unshown, and said so.
            order.sort_by_key(|path| {
                (
                    size.get(path.as_str()).copied().unwrap_or(u64::MAX),
                    path.as_str(),
                )
            });
            // The first `fits` of `order` fit together, and the first `over` do not.
            let (mut fits, mut over) = (0, order.len());
            while over - fits > 1 {
                let mid = fits + (over - fits) / 2;
                let some: Vec<String> = order[..mid].iter().map(|path| (*path).clone()).collect();
                match trees.patch_within(against, tip, &some, MOST_DIFF) {
                    Ok(Some(patch)) => (fits, diff) = (mid, patch),
                    Ok(None) => over = mid,
                    Err(why) => return unread(why),
                }
            }
            unshown = order[fits..].iter().map(|path| (*path).clone()).collect();
        }
        Err(why) => return unread(why),
    }
    // A file stays unshown only where its own patch is more than the ask shows (Q340.6): one
    // that fits alone is not too large to show, and only did not fit beside the others, so the
    // push is refused, as it was before #8298. Each is read alone once, and there are at most
    // [`MOST_UNSHOWN`] of them, so git is asked at most that many times more (#8275, R2-1).
    if unshown.len() > MOST_UNSHOWN {
        return PushCheck::Refuse(format!(
            "the CI files' changes are more than purlis shows ({} KiB at most), and more than \
             {MOST_UNSHOWN} CI files would not be shown, so the push is not held and not allowed",
            MOST_DIFF / 1024
        ));
    }
    for path in &unshown {
        match trees.patch_within(against, tip, std::slice::from_ref(path), MOST_DIFF) {
            Ok(None) => {}
            Ok(Some(_)) => {
                return PushCheck::Refuse(format!(
                    "the CI files' changes together are more than purlis shows ({} KiB at most), \
                     so the push is not held and not allowed: {}",
                    MOST_DIFF / 1024,
                    files.join(", ")
                ));
            }
            Err(why) => return unread(why),
        }
    }
    for path in &unshown {
        match lines_of(path) {
            Some(Some(_)) => {}
            // Binary, by git's count: a change the person could not read even were it shown.
            Some(None) => {
                return PushCheck::Refuse(format!(
                    "the push changes {path} in a way git shows as binary, so it cannot be shown \
                     and is not allowed"
                ));
            }
            None => {
                return PushCheck::Refuse(format!(
                    "purlis could not count the lines the push changes in {path}, which is too \
                     large to show, so it is not held and not allowed"
                ));
            }
        }
    }
    if diff.lines().any(|line| line.starts_with("Binary files ")) {
        // What git would not show as text is what a chat can hide a change in: never held on a
        // diff the person cannot read.
        return PushCheck::Refuse(format!(
            "the push changes {} in a way git shows as binary, so it cannot be shown and is not \
             allowed",
            files.join(", ")
        ));
    }
    if diff.trim().is_empty() && unshown.is_empty() {
        // A change git shows no lines at all for (an empty file added, say): nothing to read, so
        // nothing the person could approve knowingly. A chmod-only change to a `.yml` is not this
        // case: git prints `old mode` / `new mode` header lines, so it is held and shown.
        return PushCheck::Refuse(format!(
            "the push changes {} in a way that has no lines to show, so it is not held and not \
             allowed",
            files.join(", ")
        ));
    }
    // What the push sends is `base..tip` (#8275, R2-2): for a branch the forge has, `base` is its
    // tip there, not the default branch the CI files are judged against. So the summary, and
    // the count and paths prepare checks, are of that diff.
    let sent_from_branch;
    let sent: &[Counted] = match already {
        Some(already) => {
            sent_from_branch = match trees.counted(already, tip) {
                Ok(sent) => sent,
                Err(why) => {
                    return PushCheck::Refuse(format!(
                        "purlis could not count the lines the push sends: {why}"
                    ));
                }
            };
            &sent_from_branch
        }
        None => &counted,
    };
    let sent_paths: std::collections::HashSet<&str> =
        sent.iter().map(|file| file.path.as_str()).collect();
    let held: std::collections::HashSet<&str> = files.iter().map(String::as_str).collect();
    let unshown: std::collections::HashSet<&str> = unshown.iter().map(String::as_str).collect();
    let mut changes: Vec<ChangedFile> = sent
        .iter()
        .cloned()
        .chain(
            files
                .iter()
                .filter(|path| !sent_paths.contains(path.as_str()))
                .map(|path| Counted {
                    path: path.clone(),
                    lines: None,
                    gone: false,
                }),
        )
        .map(|Counted { path, lines, gone }| {
            // A file is a CI file here only where the push moves it and it differs from the
            // default branch: one the push reverts to the default branch's content is in
            // `changes` with `ci: false`, though its path is a CI file's (#8274).
            let ci = held.contains(path.as_str());
            let hidden = ci && unshown.contains(path.as_str());
            // An unshown file is counted by the patch it stands for, `against..tip`, never by
            // what the push sends: a workflow far from the default branch that gains one line is
            // not "+1 lines, too large to show" (Q340.6, #8298 R3-1). Each was counted above.
            let lines = if hidden {
                lines_of(&path).flatten()
            } else {
                lines
            };
            ChangedFile {
                shown: ci && !hidden,
                ci,
                added: lines.map(|(added, _)| added),
                removed: lines.map(|(_, removed)| removed),
                gone,
                path,
            }
        })
        .collect();
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes.dedup_by(|a, b| a.path == b.path);
    let others = changes.iter().filter(|file| !file.ci).count();
    let message = match trees.message(tip) {
        Ok(message) => message,
        Err(why) => {
            return PushCheck::Refuse(format!(
                "purlis could not read the commit message of {}: {why}",
                short(tip)
            ));
        }
    };
    PushCheck::Hold(CiDiff {
        against: against.clone(),
        files,
        diff,
        others,
        changes,
        message,
    })
}

fn short(sha: &HeadSha) -> &str {
    &sha.as_str()[..12]
}

/// Which paths are CI files: **a rule on the path alone** (ADR 0124, amended 2026-11-21). No file
/// is read to decide it: five rounds each found another input on which a YAML reader here and
/// GitLab's loader disagree, so what a pipeline includes is never worked out.
struct Matcher {
    /// A path that starts with one of these.
    prefixes: Vec<&'static str>,
    /// A path that is exactly one of these.
    exact: Vec<String>,
    /// Every file whose name ends in `.yml` or `.yaml`, in any case, anywhere in the tree. A
    /// GitLab `local:` include must be one, so this covers every include without reading any.
    any_yaml: bool,
    /// A file named `action.yml` or `action.yaml`, in any case, anywhere: a local action.
    any_action: bool,
}

/// Files beside the workflows that decide what runs or who approves it, on both forges.
const ALWAYS: &[&str] = &[
    "renovate.json",
    "renovate.json5",
    ".renovaterc",
    ".renovaterc.json",
    ".renovaterc.json5",
    ".gitlab/renovate.json",
    ".gitlab/renovate.json5",
    "CODEOWNERS",
    "docs/CODEOWNERS",
    ".gitlab/CODEOWNERS",
];

/// GitLab checks `File.basename(location).match?(/.+\.(yml|yaml)$/i)`, and Ruby's `$` matches at
/// any line end, so a basename is YAML if any `\n`-separated line of it ends in `.yml` or
/// `.yaml` (`ci/a.yml\nb` is). A name with a line break is then refused by the control-character
/// check at prepare time.
fn has_yaml_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.split('\n').any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.ends_with(".yml") || lower.ends_with(".yaml")
    })
}

impl Matcher {
    /// **GitHub**: everything under `.github/` (a workflow can reference a local action, a
    /// reusable workflow, a script or a template there, and Dependabot's and CODEOWNERS' files
    /// are there too), and a file named `action.yml` or `action.yaml` anywhere, which a
    /// `uses: ./path` can name. Dependency bots' configuration and CODEOWNERS elsewhere.
    fn github() -> Matcher {
        Matcher {
            prefixes: vec![".github/"],
            // `.github` itself (a symlink or a gitlink there) is an entry too.
            exact: ALWAYS
                .iter()
                .chain(&[".github"])
                .map(|path| (*path).to_owned())
                .collect(),
            any_yaml: false,
            any_action: true,
        }
    }

    /// **GitLab**: any `.yml` or `.yaml` file anywhere, the default pipeline file, and the
    /// project's configured pipeline file, whatever it is called. Beside the files both forges
    /// hold.
    fn gitlab(ci_config: Option<&str>) -> Matcher {
        let mut matcher = Matcher::github();
        matcher.any_yaml = true;
        matcher.exact.push(GITLAB_DEFAULT.to_owned());
        if let Some(path) = ci_config {
            // Skipped: `path@group/project` and an address, files this repository does not
            // hold. Every in-repo form of `ci_config_path` is YAML-named and so held by
            // `any_yaml` anyway; the exact entry only keeps the intent visible.
            if !path.contains('@') && !path.contains("://") && !path.is_empty() {
                matcher.exact.push(path.trim_start_matches('/').to_owned());
            }
        }
        matcher
    }

    fn matches(&self, path: &str) -> bool {
        let lower = path.to_ascii_lowercase();
        self.prefixes.iter().any(|prefix| lower.starts_with(prefix))
            || self
                .exact
                .iter()
                .any(|exact| exact.eq_ignore_ascii_case(path))
            || (self.any_yaml && has_yaml_name(path))
            || (self.any_action
                && path.rsplit('/').next().is_some_and(|name| {
                    name.eq_ignore_ascii_case("action.yml")
                        || name.eq_ignore_ascii_case("action.yaml")
                }))
    }
}

/// The most bytes of a listing of a tree's files, or of the paths a diff changes.
pub(super) const MOST_LISTING: usize = 16 * 1024 * 1024;

/// **The trees of a clone, read by git** (the standard tool): the diff of two commits' trees, the
/// patch of some paths of it, and a file at a commit.
pub struct GitTrees {
    clone: std::path::PathBuf,
}

impl GitTrees {
    /// Trees of the repository at `store`, **which only purlis writes**: the quarantine
    /// ([`super::Quarantine`]) or a test's own repository. **Never a chat's clone**, whose objects
    /// a chat can overwrite so that this shows other lines than the commit the forge receives;
    /// `no_chat_clone_is_read_for_a_held_act` fails on any other use in the source.
    pub fn of_trusted_store(store: impl Into<std::path::PathBuf>) -> GitTrees {
        let clone = store;
        GitTrees {
            clone: clone.into(),
        }
    }
}

impl GitTrees {
    /// git, read with nothing of the clone's own to say about what it shows: **replace refs are
    /// not followed** (a `refs/replace/<sha>` makes git read another object for a commit's id, so
    /// a tree diff of the real commits would be empty), and every call that shows a patch is
    /// `--text` (a `-diff` attribute in `.git/info/attributes` or a `.gitattributes` makes git
    /// print "Binary files differ" for a file whose lines are the change).
    ///
    /// Its output is held to `most` bytes: past them git is stopped and the answer is an error, so
    /// a huge patch, listing or blob is never held whole.
    pub(super) fn git_capped(&self, args: &[&str], most: usize) -> Result<String, String> {
        self.git_capped_bytes(args, most)
            .map(|out| String::from_utf8_lossy(&out).into_owned())
    }

    /// [`Self::git_capped`], the answer as git wrote it.
    fn git_capped_bytes(&self, args: &[&str], most: usize) -> Result<Vec<u8>, String> {
        self.git_within(args, most)?
            .ok_or_else(|| format!("git's answer is more than the {most} bytes purlis reads of it"))
    }

    /// git's answer, or `None` where it is more than `most` bytes: git is stopped there, so the
    /// caller says what the limit is for.
    pub(super) fn git_within(&self, args: &[&str], most: usize) -> Result<Option<Vec<u8>>, String> {
        use crate::worktree::git;
        let mut argv = vec![
            "--no-replace-objects",
            "-c",
            "core.attributesFile=/dev/null",
        ];
        argv.extend_from_slice(args);
        let done = git::run_capped_bytes(&self.clone, &argv, git::READ, most)
            .map_err(|why| why.to_string())?;
        let Some(done) = done else {
            return Ok(None);
        };
        if done.code == Some(0) {
            Ok(Some(done.out))
        } else {
            Err(String::from_utf8_lossy(&done.err)
                .trim()
                .lines()
                .next()
                .unwrap_or("git failed")
                .to_owned())
        }
    }
}

/// **No objects to read**: the trees of a held act that has no push's quarantine, which is every
/// act but a CI-file push. Every question is an error, never a read of a clone.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoClone;

impl Trees for NoClone {
    fn changed(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<String>, String> {
        Err("no clone".to_owned())
    }
    fn patch(&self, _: &HeadSha, _: &HeadSha, _: &[String]) -> Result<String, String> {
        Err("no clone".to_owned())
    }
}

impl Trees for GitTrees {
    /// A store that fetches nothing: a commit it lacks could not be looked at.
    fn compared(&self, compared: &HeadSha) -> Result<(), String> {
        self.git_capped(
            &[
                "cat-file",
                "-e",
                &format!("{}^{{commit}}", compared.as_str()),
            ],
            1024,
        )
        .map(|_| ())
        .map_err(|_| {
            format!(
                "purlis's copy of the repo does not have the forge's commit {} yet",
                short(compared)
            )
        })
    }

    fn changed(&self, against: &HeadSha, tip: &HeadSha) -> Result<Vec<String>, String> {
        // Both objects must be here: a commit the clone lacks has no tree to compare.
        for sha in [against, tip] {
            self.git_capped(
                &["cat-file", "-e", &format!("{}^{{commit}}", sha.as_str())],
                1024,
            )
            .map_err(|why| format!("the clone has no commit {}: {why}", short(sha)))?;
        }
        let out = self.git_capped(
            &[
                "diff-tree",
                "-r",
                "-z",
                "--raw",
                "--text",
                "--no-renames",
                "--no-textconv",
                "--no-ext-diff",
                against.as_str(),
                tip.as_str(),
            ],
            MOST_LISTING,
        )?;
        let mut paths = Vec::new();
        let mut tokens = out.split('\0').filter(|token| !token.is_empty());
        while let Some(meta) = tokens.next() {
            if !meta.starts_with(':') {
                return Err("git's diff was not in the form purlis reads".to_owned());
            }
            let path = tokens
                .next()
                .ok_or_else(|| "git's diff ended inside an entry".to_owned())?;
            if path.contains('\u{fffd}') {
                return Err("a changed path is not text purlis can read".to_owned());
            }
            paths.push(path.to_owned());
        }
        Ok(paths)
    }

    fn merge_base(&self, tip: &HeadSha, against: &HeadSha) -> Result<HeadSha, String> {
        let out = self.git_capped(&["merge-base", tip.as_str(), against.as_str()], 1024)?;
        HeadSha::try_from(out.trim())
            .map_err(|_| "git named no merge base purlis can read".to_owned())
    }

    fn patch(&self, against: &HeadSha, tip: &HeadSha, paths: &[String]) -> Result<String, String> {
        self.patch_within(against, tip, paths, MOST_DIFF)?
            .ok_or_else(|| {
                format!(
                    "the diff is more than the ask shows ({} KiB at most)",
                    MOST_DIFF / 1024
                )
            })
    }

    fn patch_within(
        &self,
        against: &HeadSha,
        tip: &HeadSha,
        paths: &[String],
        most: usize,
    ) -> Result<Option<String>, String> {
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        // Stopped past what the ask has room for, never buffered whole first.
        self.git_within(&patch_args(against, tip, &paths), most)
            .map(|out| out.map(|out| String::from_utf8_lossy(&out).into_owned()))
    }

    fn counted(&self, against: &HeadSha, tip: &HeadSha) -> Result<Vec<Counted>, String> {
        let out = self.git_capped(
            &[
                "diff-tree",
                "-r",
                "-z",
                "--raw",
                "--numstat",
                "--text",
                "--no-renames",
                "--no-textconv",
                "--no-ext-diff",
                against.as_str(),
                tip.as_str(),
            ],
            MOST_LISTING,
        )?;
        // First each entry as `:<modes> <shas> <status>\0<path>\0`, then each count as
        // `<added>\t<removed>\t<path>\0`, with `-` for each count of a binary file.
        let mut gone = std::collections::HashSet::new();
        let mut counted = Vec::new();
        let mut tokens = out.split('\0').filter(|token| !token.is_empty());
        while let Some(token) = tokens.next() {
            if let Some(meta) = token.strip_prefix(':') {
                let path = tokens
                    .next()
                    .ok_or_else(|| "git's diff ended inside an entry".to_owned())?;
                if meta.ends_with('D') {
                    gone.insert(path);
                }
                continue;
            }
            let mut fields = token.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Err("git's count was not in the form purlis reads".to_owned());
            };
            // Every path of the push is drawn by its summary (#8274), not only the CI files'.
            if path.contains('\u{fffd}') {
                return Err("a changed path is not text purlis can read".to_owned());
            }
            let lines = match (added.parse(), removed.parse()) {
                (Ok(added), Ok(removed)) => Some((added, removed)),
                _ if added == "-" && removed == "-" => None,
                _ => return Err("git's count was not a number".to_owned()),
            };
            counted.push(Counted {
                path: path.to_owned(),
                lines,
                gone: false,
            });
        }
        for file in &mut counted {
            file.gone = gone.contains(file.path.as_str());
        }
        Ok(counted)
    }

    fn sizes(
        &self,
        against: &HeadSha,
        tip: &HeadSha,
        paths: &[String],
    ) -> Result<Vec<(String, u64)>, String> {
        let wanted: std::collections::HashSet<&str> = paths.iter().map(String::as_str).collect();
        let mut sizes: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        for commit in [against, tip] {
            let mut args = vec![
                "--literal-pathspecs",
                "ls-tree",
                "-r",
                "-l",
                "-z",
                "--full-tree",
                commit.as_str(),
                "--",
            ];
            args.extend(paths.iter().map(String::as_str));
            let out = self.git_capped(&args, MOST_LISTING)?;
            // `<mode> <type> <object> <size>\t<path>\0`, the size `-` for what is not a blob.
            for entry in out.split('\0').filter(|entry| !entry.is_empty()) {
                let Some((meta, path)) = entry.split_once('\t') else {
                    return Err("git's listing was not in the form purlis reads".to_owned());
                };
                // A path below one asked for (a tree on one side) is not the entry asked for.
                if !wanted.contains(path) {
                    continue;
                }
                let size = match meta.split_whitespace().last() {
                    Some("-") => 0,
                    Some(size) => size
                        .parse::<u64>()
                        .map_err(|_| "git's size of a file was not a number".to_owned())?,
                    None => return Err("git's listing was not in the form purlis reads".to_owned()),
                };
                *sizes.entry(path.to_owned()).or_default() += size;
            }
        }
        // A path git listed at neither side is left out: it is ordered last, never first.
        Ok(paths
            .iter()
            .filter_map(|path| sizes.get(path).map(|size| (path.clone(), *size)))
            .collect())
    }

    fn message(&self, tip: &HeadSha) -> Result<String, String> {
        super::TipFiles::message(self, tip)
    }

    fn missing(&self, base: &HeadSha, tip: &HeadSha) -> Result<usize, String> {
        self.commits_missing(base, tip)
    }
}

/// git's arguments for the patch of `paths` between two trees, as the ask shows it.
fn patch_args<'a>(against: &'a HeadSha, tip: &'a HeadSha, paths: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "--literal-pathspecs",
        "diff-tree",
        "-r",
        "-p",
        "--text",
        "--no-renames",
        "--no-textconv",
        "--no-ext-diff",
        "--no-color",
        "--unified=3",
        against.as_str(),
        tip.as_str(),
        "--",
    ];
    args.extend_from_slice(paths);
    args
}

/// **A quarantine's trees that fetch a compared commit the quarantine lacks** (#8243), from the
/// forge with the route's own credential (`from`), as the gate fetched the base: an ask and a
/// press read the default branch's tip again, and main may have moved since the push was read.
///
/// Only a commit the forge reported is ever fetched ([`Trees::compared`]): never the
/// pushed tip, whose objects are the chat's pack alone. A fetch that fails leaves the push
/// refused as one purlis could not check; git's own words go to the log, not to the chat or the
/// person.
pub struct FetchingTrees {
    quarantine: std::sync::Arc<super::Quarantine>,
    from: Box<dyn super::BaseObjects + Send + Sync>,
}

impl FetchingTrees {
    /// The trees of `quarantine`, fetching what it lacks from `from`.
    pub fn new(
        quarantine: std::sync::Arc<super::Quarantine>,
        from: Box<dyn super::BaseObjects + Send + Sync>,
    ) -> Self {
        FetchingTrees { quarantine, from }
    }
}

impl Trees for FetchingTrees {
    fn compared(&self, compared: &HeadSha) -> Result<(), String> {
        match self.quarantine.has(compared) {
            Ok(()) => return Ok(()),
            Err(Some(why)) => {
                tracing::warn!(commit = %compared.as_str(), "git could not be asked for a commit: {why}");
                return Err(format!(
                    "git could not tell whether purlis has the forge's commit {}",
                    short(compared)
                ));
            }
            Err(None) => {}
        }
        self.quarantine
            .also_have(self.from.as_ref(), compared)
            .map_err(|why| {
                tracing::warn!(commit = %compared.as_str(), "a compared commit was not fetched: {why}");
                format!(
                    "it could not fetch the forge's commit {} to compare with",
                    short(compared)
                )
            })
    }

    fn changed(&self, against: &HeadSha, tip: &HeadSha) -> Result<Vec<String>, String> {
        self.quarantine.trees().changed(against, tip)
    }

    fn merge_base(&self, tip: &HeadSha, against: &HeadSha) -> Result<HeadSha, String> {
        self.quarantine.trees().merge_base(tip, against)
    }

    fn patch(&self, against: &HeadSha, tip: &HeadSha, paths: &[String]) -> Result<String, String> {
        self.quarantine.trees().patch(against, tip, paths)
    }

    fn patch_within(
        &self,
        against: &HeadSha,
        tip: &HeadSha,
        paths: &[String],
        most: usize,
    ) -> Result<Option<String>, String> {
        self.quarantine
            .trees()
            .patch_within(against, tip, paths, most)
    }

    fn counted(&self, against: &HeadSha, tip: &HeadSha) -> Result<Vec<Counted>, String> {
        self.quarantine.trees().counted(against, tip)
    }

    fn sizes(
        &self,
        against: &HeadSha,
        tip: &HeadSha,
        paths: &[String],
    ) -> Result<Vec<(String, u64)>, String> {
        self.quarantine.trees().sizes(against, tip, paths)
    }

    fn message(&self, tip: &HeadSha) -> Result<String, String> {
        self.quarantine.trees().message(tip)
    }

    fn missing(&self, base: &HeadSha, tip: &HeadSha) -> Result<usize, String> {
        self.quarantine.trees().missing(base, tip)
    }
}

impl GitTrees {
    /// How many commits `base` reaches that `tip` does not, as git counts them. A commit either
    /// side lacks is an error, never a count.
    pub(super) fn commits_missing(&self, base: &HeadSha, tip: &HeadSha) -> Result<usize, String> {
        let out = self
            .git_capped(
                &["rev-list", "--count", base.as_str(), "--not", tip.as_str()],
                64,
            )
            .map_err(|why| {
                format!(
                    "purlis could not tell whether {} contains {}: {why}",
                    short(tip),
                    short(base)
                )
            })?;
        out.trim()
            .parse()
            .map_err(|_| "git's count of commits was not a number".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{Counted, HeadSha, Kind, MOST_DIFF, Matcher, PushCheck, check_push};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A push of `files` GitLab CI files, each of whose patches is `each` bytes, counting how
    /// often git would be asked for a patch.
    struct Many {
        files: Vec<String>,
        each: usize,
        /// Files whose patch is this many bytes instead of `each`, by path.
        large: std::collections::HashMap<String, usize>,
        reads: AtomicUsize,
    }

    impl Many {
        fn new(files: usize, each: usize) -> Many {
            Many {
                files: (0..files).map(|n| format!("ci/{n:03}.yml")).collect(),
                each,
                large: std::collections::HashMap::new(),
                reads: AtomicUsize::new(0),
            }
        }

        /// `count` more files, each of whose patch is `bytes`.
        fn with_large(mut self, count: usize, bytes: usize) -> Many {
            for n in 0..count {
                let path = format!("ci/large-{n:03}.yml");
                self.large.insert(path.clone(), bytes);
                self.files.push(path);
            }
            self
        }

        fn each_of(&self, path: &str) -> usize {
            self.large.get(path).copied().unwrap_or(self.each)
        }
    }

    impl super::super::Trees for Many {
        fn changed(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<String>, String> {
            Ok(self.files.clone())
        }
        fn patch(&self, _: &HeadSha, _: &HeadSha, _: &[String]) -> Result<String, String> {
            unreachable!("read within a budget")
        }
        fn patch_within(
            &self,
            _: &HeadSha,
            _: &HeadSha,
            paths: &[String],
            most: usize,
        ) -> Result<Option<String>, String> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let patch: String = paths
                .iter()
                .map(|path| {
                    let head = format!("diff --git a/{path} b/{path}\n+");
                    let pad = self.each_of(path).saturating_sub(head.len() + 1);
                    format!("{head}{}\n", "x".repeat(pad))
                })
                .collect();
            Ok((patch.len() <= most).then_some(patch))
        }
        fn counted(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<Counted>, String> {
            Ok(self
                .files
                .iter()
                .map(|path| Counted {
                    path: path.clone(),
                    lines: Some((1, 0)),
                    gone: false,
                })
                .collect())
        }
        fn sizes(
            &self,
            _: &HeadSha,
            _: &HeadSha,
            paths: &[String],
        ) -> Result<Vec<(String, u64)>, String> {
            Ok(paths
                .iter()
                .map(|path| (path.clone(), self.each_of(path) as u64))
                .collect())
        }
        fn message(&self, _: &HeadSha) -> Result<String, String> {
            Ok("many".to_owned())
        }
    }

    fn ends() -> (HeadSha, HeadSha) {
        (
            HeadSha::try_from("a".repeat(40)).unwrap(),
            HeadSha::try_from("b".repeat(40)).unwrap(),
        )
    }

    #[test]
    fn many_small_ci_files_that_do_not_fit_together_are_refused_in_a_bounded_number_of_reads() {
        // 150 files of 4 KiB each, about 600 KiB in all: more than the ask shows, and each one fits
        // it alone, so none is "too large to show" (Q340.6). The push is refused, as before #8298.
        let many = Many::new(150, 4 * 1024);
        let (against, tip) = ends();
        let PushCheck::Refuse(why) = check_push(Kind::GitLab, None, &many, &against, &tip) else {
            panic!("refused")
        };
        assert!(why.contains("more than purlis shows"), "{why}");
        let reads = many.reads.load(Ordering::SeqCst);
        // One read of them all, then a halving search: never one per file.
        assert!(reads <= 1 + 8, "{reads} reads of git for 150 files");
    }

    #[test]
    fn small_filler_ci_files_never_push_a_small_real_change_out_as_too_large() {
        // 160 fillers of 1.7 KB fill what the ask shows, and the real change sorts after them.
        // Their paths are within the "CI files" row, so it is this rule that refuses, not that.
        let many = Many::new(160, 1700).with_large(1, 2048);
        let (against, tip) = ends();
        let PushCheck::Refuse(why) = check_push(Kind::GitLab, None, &many, &against, &tip) else {
            panic!("refused, never held with a small file said to be too large")
        };
        assert!(why.contains("than purlis shows"), "{why}");
    }

    #[test]
    fn a_few_unshown_small_files_are_each_read_alone_and_refuse_the_push() {
        // 64 of 4 KiB fill it exactly; the two more fit alone, so they are not too large to show.
        let many = Many::new(66, 4 * 1024);
        let (against, tip) = ends();
        let PushCheck::Refuse(why) = check_push(Kind::GitLab, None, &many, &against, &tip) else {
            panic!("refused")
        };
        assert!(why.contains("together are more than purlis shows"), "{why}");
        let reads = many.reads.load(Ordering::SeqCst);
        assert!(reads <= 1 + 7 + 2, "{reads} reads of git for 66 files");
    }

    #[test]
    fn files_too_large_alone_stay_unshown_up_to_eight_in_bounded_reads() {
        let many = Many::new(20, 1024).with_large(8, MOST_DIFF + 1);
        let (against, tip) = ends();
        let PushCheck::Hold(diff) = check_push(Kind::GitLab, None, &many, &against, &tip) else {
            panic!("held")
        };
        let unshown: Vec<&str> = diff
            .changes
            .iter()
            .filter(|file| file.ci && !file.shown)
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(unshown.len(), 8, "{unshown:?}");
        assert!(unshown.iter().all(|path| path.starts_with("ci/large-")));
        assert_eq!(diff.changes.iter().filter(|file| file.shown).count(), 20);
        let reads = many.reads.load(Ordering::SeqCst);
        // One whole read, at most log2(28) halvings, one read alone of each unshown file.
        assert!(reads <= 1 + 5 + 8, "{reads} reads of git for 28 files");
    }

    #[test]
    fn more_than_eight_files_too_large_to_show_refuse_the_push() {
        let many = Many::new(4, 1024).with_large(9, MOST_DIFF + 1);
        let (against, tip) = ends();
        let PushCheck::Refuse(why) = check_push(Kind::GitLab, None, &many, &against, &tip) else {
            panic!("refused")
        };
        assert!(why.contains("more than 8 CI files"), "{why}");
        let reads = many.reads.load(Ordering::SeqCst);
        assert!(
            reads <= 1 + 4,
            "{reads} reads: none alone once there are too many"
        );
    }

    #[test]
    fn a_basename_with_a_line_ending_in_yaml_is_yaml_to_gitlab_whatever_follows_the_line_break() {
        let gitlab = Matcher::gitlab(None);
        for path in [
            "ci/a.yml\nb",
            "ci/a.YAML\nb\nc",
            "ci/x\na.yml",
            "ci/a.yml\n",
        ] {
            assert!(gitlab.matches(path), "{path:?}");
        }
        for path in ["ci/a.txt\nb", "ci.yml/b", "ci/yml\n", "ci/a.yml.txt"] {
            assert!(!gitlab.matches(path), "{path:?}");
        }
    }

    #[test]
    fn dot_github_itself_and_the_always_list_match_in_any_case_on_both_forges() {
        for matcher in [Matcher::github(), Matcher::gitlab(None)] {
            for path in [
                ".github",
                ".GitHub",
                ".GITHUB/workflows/x",
                "codeowners",
                "Docs/CodeOwners",
                "RENOVATE.JSON5",
                ".gitlab/Renovate.json5",
                ".gitlab/renovate.json5",
            ] {
                assert!(matcher.matches(path), "{path}");
            }
            assert!(
                !matcher.matches("docs/.github"),
                "nested .github is not the entry"
            );
            assert!(!matcher.matches(".githubx"));
        }
    }
}
