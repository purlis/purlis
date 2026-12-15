// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A successor runner is seeded from its predecessor** (#9358, D13 of the code-to-runners
//! effort): one repository of a project, from one runner's home to another's on the same host.
//! Red: a naive stand-in, so the tests compile and fail for what they check.

use std::path::{Path, PathBuf};

use super::{Ref, Refused, held_refs, run};

/// What [`seed`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seeded {
    /// The repository is made on the successor, holding these branches.
    Branches(Vec<Ref>),
    /// Something is at the repository's place on the successor already, and it is left as it is.
    LeftAlone,
}

/// Seeds `repo` of the project at `into` from the same repository of the project at `from`.
pub fn seed(from: &Path, into: &Path, repo: &str) -> Result<Seeded, Refused> {
    let source = from.join(repo);
    let at = into.join(repo);
    std::fs::create_dir_all(&at).map_err(|why| Refused::Git(why.to_string()))?;
    run(&at, &["init", "--quiet"])?;
    let source = source.to_string_lossy().into_owned();
    let ran = run(&at, &["fetch", "--quiet", &source, "+refs/*:refs/*"])?;
    if !ran.ok() {
        return Err(Refused::Git(ran.err));
    }
    held_refs(&at).map(Seeded::Branches)
}

/// Where a seed of the repository at `at` is made before it is put there.
pub(crate) fn staged_beside(at: &Path) -> PathBuf {
    let name = at
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    at.with_file_name(format!(".purlis-seed-{name}"))
}
