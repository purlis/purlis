// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a project may open on this machine** (ADR 0035, ADR 0134; #10618): the one gate
//! every opener passes, the desktop's window and a home with no window alike.
//!
//! A project opens only where this machine's store holds the person's yes to exactly what the
//! project contributes now. What is judged is read once, and the record that read gave is the one
//! the opener runs ([`Passed::record`], charter-app#123): nothing is read a second time, so
//! nothing starts that was not judged.
//!
//! **Every unreadable state asks.** No config home, a store that cannot be read, a platform with
//! no store: silence is never a yes.

use std::io;
use std::path::{Path, PathBuf};

use crate::machine;

/// What the person is asked about, when a project must be approved before it opens.
#[derive(Debug)]
pub struct Asking {
    /// The project's root as purlis resolved it: canonical, and the spelling the approval is
    /// recorded against. Never the one the caller typed: an approval filed under one spelling of
    /// a directory and read back under another is an approval nobody gets to use.
    pub root: PathBuf,
    /// What it would contribute, as it is on this disk at this instant.
    pub contributes: machine::Contribution,
    /// Whether nothing has approved it, or it now does more than what was approved, and, for the
    /// second, every way it differs.
    pub consent: machine::Consent,
}

impl Asking {
    /// Whether nothing has approved this project at all, rather than its having changed since it
    /// was approved: "open this?", and not "this is not what you said yes to".
    pub fn first(&self) -> bool {
        matches!(self.consent, machine::Consent::New)
    }
}

/// A project that may open now. Made by this module alone, so an opener that takes one cannot
/// be reached around the gate.
#[derive(Debug)]
pub struct Passed {
    root: PathBuf,
    record: Result<crate::reopen::Record, io::Error>,
    unfiled: Option<io::Error>,
}

impl Passed {
    /// Its root, as [`project_at`] resolved it.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Why the person's yes could not be written down, where it could not: the project opens,
    /// and is asked about again next time. A platform with no store is not a fault, and is none.
    pub fn unfiled(&self) -> Option<&io::Error> {
        self.unfiled.as_ref()
    }

    /// The record of its chats that was judged: the one to start from.
    pub fn record(self) -> Result<crate::reopen::Record, io::Error> {
        self.record
    }
}

/// What the gate makes of a project.
#[derive(Debug)]
pub enum Gate {
    /// It may open.
    Passes(Passed),
    /// The person is asked first. Nothing was attached, started or recorded.
    Asks(Asking),
}

/// The project a path names, resolved to the one spelling everything downstream uses.
///
/// **`find_root`, never `resolve`.** `resolve` honours the root variable of the environment, so
/// "open this folder" would answer with a different directory whenever it happened to be set.
/// `find_root` walks up from the directory itself and looks at nothing else.
///
/// **Canonicalised first, and a symlink is followed rather than refused**, the other way round
/// from [`machine::still_a_plane`], deliberately. A path the person picks right now has no
/// approval behind it yet, so approving what it really points at is honest. A remembered path
/// that has become a link has one, for whatever it pointed at before, so that one is dropped.
pub fn project_at(root: &Path) -> Result<PathBuf, String> {
    let shown = crate::shown::short(&root.display().to_string());
    let here = root
        .canonicalize()
        .map_err(|why| format!("purlis cannot open {shown}: {why}"))?;
    crate::plane::find_root(&here).map_err(|_| {
        format!(
            "{shown} is not a plane: purlis found no {} or {} there or in any directory above \
             it",
            crate::names::PLANE_MANIFEST.reads[0],
            crate::names::PLANE_MANIFEST.write,
        )
    })
}

/// The question about `root`, which contributes `contributes` as just read, when the store in
/// `config` does not already hold the yes to it.
pub fn asking_of(
    config: Option<&Path>,
    root: &Path,
    contributes: machine::Contribution,
) -> Option<Asking> {
    // An unreadable store reads as an empty one, whose consent is `New`.
    let consent = config.map_or(machine::Consent::New, |config| {
        machine::read(config).store.consent(root, &contributes)
    });
    consent.must_ask().then(|| Asking {
        root: root.to_path_buf(),
        contributes,
        consent,
    })
}

/// Whether the project at `root`, as [`project_at`] resolved it, may open now, by the store in
/// `config`.
pub fn pass(config: Option<&Path>, root: &Path) -> Gate {
    let reading = machine::Contribution::read(root);
    match asking_of(config, root, reading.contributes) {
        Some(asking) => Gate::Asks(asking),
        None => Gate::Passes(Passed {
            root: root.to_path_buf(),
            record: reading.record,
            unfiled: None,
        }),
    }
}

/// **The person's yes to the project at `root`, having been shown `shown`**, recorded in
/// `config`.
///
/// The project is read again and compared with `shown`: between the ask and the answer anything
/// on this machine can rewrite its settings or its reopen record, and nothing is approved that
/// was not shown. The record compared is the record that runs.
///
/// The answer is the consent, and the store is where it is remembered: where it cannot be
/// written down the project opens, and is asked about again ([`Passed::unfiled`]).
pub fn approve(
    config: Option<&Path>,
    root: &Path,
    shown: &machine::Contribution,
) -> Result<Passed, String> {
    approve_with(config, root, shown, || {})
}

/// **`contributes`, as a person is shown it on another device**: everything the approval is of,
/// by the names the store keeps it under.
pub fn as_shown(contributes: &machine::Contribution) -> serde_json::Value {
    // Every field named, so one added later is shown and digested or does not compile.
    let machine::Contribution {
        plugins,
        env,
        starts,
        profiles,
        grants,
        fonts,
    } = contributes;
    serde_json::json!({
        "plugins": plugins,
        "env": env,
        "starts": starts,
        "profiles": profiles,
        "grants": grants,
        "fonts": fonts,
    })
}

/// **What names exactly the project `project` at `root`, contributing `contributes`**: the SHA-256
/// of all three. A device sends it back as the person's yes, which is to that project, in that
/// folder, as it was shown.
pub fn digest_of(project: &str, root: &Path, contributes: &machine::Contribution) -> String {
    use sha2::{Digest, Sha256};
    // The folder's own bytes, in hexadecimal: no two folders are said alike.
    let asked = serde_json::json!({
        "project": project,
        "root": crate::extension::hex(root.as_os_str().as_encoded_bytes()),
        "contributes": as_shown(contributes),
    });
    crate::extension::hex(&Sha256::digest(asked.to_string().as_bytes()))
}

/// [`approve`], for a device that was shown what `digest` names ([`digest_of`]), of the project
/// whose id is `project`.
pub fn approve_the_shown(
    config: Option<&Path>,
    project: &str,
    root: &Path,
    digest: &str,
) -> Result<Passed, String> {
    approving(
        config,
        root,
        |now| digest_of(project, root, now) == digest,
        || {},
    )
}

/// [`approve`], with a seam between the read and the record of it, for a test to land a write in.
#[doc(hidden)]
pub fn approve_with(
    config: Option<&Path>,
    root: &Path,
    shown: &machine::Contribution,
    between: impl FnOnce(),
) -> Result<Passed, String> {
    approving(config, root, |now| now == shown, between)
}

fn approving(
    config: Option<&Path>,
    root: &Path,
    was_shown: impl FnOnce(&machine::Contribution) -> bool,
    between: impl FnOnce(),
) -> Result<Passed, String> {
    let reading = machine::Contribution::read(root);
    if !was_shown(&reading.contributes) {
        return Err(format!(
            "{} changed while you were reading it, so nothing was approved and nothing was \
             opened. Open it again to see what it contributes now.",
            crate::shown::short(&root.display().to_string())
        ));
    }
    between();
    let unfiled = config.and_then(|config| {
        let when = crate::halt::now();
        machine::update(config, |store| {
            store.approve(root, when, reading.contributes);
        })
        .err()
        .filter(|why| why.kind() != io::ErrorKind::Unsupported)
    });
    Ok(Passed {
        root: root.to_path_buf(),
        record: reading.record,
        unfiled,
    })
}

#[cfg(all(test, unix))]
mod tests;
