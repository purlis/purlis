// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A try of a send goes on from what the runner holds of it** (#9355, D10 of the
//! code-to-runners design): the bundle keeps one name and one SHA-256 across its tries, and each
//! try after the first asks the runner how much it holds. What it holds is sent past only where
//! it hashes as this machine's own bytes do; otherwise the send starts over.

use std::io::Read;
use std::path::{Path, PathBuf};

use purlis_session_protocol::code::{BundleSha256, Moved, SendId};
use sha2::{Digest, Sha256};

use crate::hostedsessions::{HostLink, NotSent, Resumable};

/// One bundle's send, across its tries.
pub(crate) struct Naming {
    id: SendId,
    sha256: BundleSha256,
    bundle: PathBuf,
    /// What the last try moved: `None` before the first.
    last: Option<Moved>,
}

/// The SHA-256 of the first `bytes` of the file at `path`, and how many of them it holds.
fn hashed(path: &Path, bytes: u64) -> std::io::Result<(u64, BundleSha256)> {
    let mut file = std::fs::File::open(path)?.take(bytes);
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut read = 0;
    loop {
        let more = file.read(&mut buffer)?;
        if more == 0 {
            return Ok((read, BundleSha256(hash.finalize().into())));
        }
        hash.update(&buffer[..more]);
        read += more as u64;
    }
}

/// Where in the bundle at `bundle` a try starts, the runner holding `held` bytes hashing to
/// `sha256`: there, or `None` for its first byte.
fn starts_at(bundle: &Path, held: u64, sha256: BundleSha256) -> Option<u64> {
    (held > 0 && hashed(bundle, held).is_ok_and(|ours| ours == (held, sha256))).then_some(held)
}

impl Naming {
    /// A new name for the bundle at `bundle`; `None` where it cannot be read or named, and the
    /// send goes without resume.
    pub(crate) fn of(bundle: &Path) -> Option<Naming> {
        Some(Naming {
            id: SendId::random().ok()?,
            sha256: hashed(bundle, u64::MAX).ok()?.1,
            bundle: bundle.to_path_buf(),
            last: None,
        })
    }

    /// The id its tries go by.
    pub(crate) fn id(&self) -> SendId {
        self.id
    }

    /// **The name of a bundle kept from an earlier send** (#9356), under the id it went by: the
    /// runner is asked what it holds before the first try too.
    pub(crate) fn kept(id: SendId, bundle: &Path) -> Option<Naming> {
        Some(Naming {
            id,
            last: Some(Moved::default()),
            ..Naming::of(bundle)?
        })
    }

    /// This try, `answered` being how the runner answered `code_resume`, where it was asked.
    fn try_from(&mut self, answered: Option<(u64, BundleSha256)>) -> Resumable {
        let from = answered.and_then(|(held, sha256)| starts_at(&self.bundle, held, sha256));
        let restarted = from.is_none() && self.last.as_ref().is_some_and(|last| last.bytes() > 0);
        let moved = Moved::default();
        self.last = Some(moved.clone());
        Resumable {
            id: self.id,
            sha256: self.sha256,
            from,
            moved,
            restarted,
        }
    }
}

/// **The next try of `naming`'s send**: the first as it is, each later one from what the runner
/// says it holds. `None` for a send with no name, or a runner that resumes none.
pub(crate) fn next(
    naming: &mut Option<Naming>,
    link: &HostLink,
) -> Result<Option<Resumable>, NotSent> {
    let Some(naming) = naming.as_mut().filter(|_| link.runner_resumes()) else {
        return Ok(None);
    };
    let answered = match naming.last {
        Some(_) => Some(link.code_resume(naming.id)?),
        None => None,
    };
    Ok(Some(naming.try_from(answered)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLE: &[u8] = b"a bundle of thirty-two bytes....";

    fn sha(bytes: &[u8]) -> BundleSha256 {
        BundleSha256(Sha256::digest(bytes).into())
    }

    /// R-069: both ways, and the count never drops on a resume.
    #[test]
    fn a_resume_sends_from_the_offset_or_from_zero_and_the_count_never_drops() {
        let folder = tempfile::tempdir().unwrap();
        let bundle = folder.path().join("a.bundle");
        std::fs::write(&bundle, BUNDLE).unwrap();
        let mut naming = Naming::of(&bundle).expect("named");

        let first = naming.try_from(None);
        assert_eq!((first.from, first.restarted), (None, false));
        first.moved.add(12);

        let resumed = naming.try_from(Some((10, sha(&BUNDLE[..10]))));
        assert_eq!((resumed.from, resumed.restarted), (Some(10), false));
        assert_eq!(resumed.id, first.id);
        resumed.moved.add(10);

        let another = naming.try_from(Some((10, sha(b"other bytes"))));
        assert_eq!((another.from, another.restarted), (None, true));
    }

    /// A runner that claims more than the bundle holds is sent it from the start.
    #[test]
    fn a_runner_that_holds_more_than_the_bundle_is_sent_it_from_the_start() {
        let folder = tempfile::tempdir().unwrap();
        let bundle = folder.path().join("a.bundle");
        std::fs::write(&bundle, BUNDLE).unwrap();

        assert_eq!(starts_at(&bundle, 33, sha(BUNDLE)), None);
        assert_eq!(starts_at(&bundle, 32, sha(BUNDLE)), Some(32));
        assert_eq!(starts_at(&bundle, 0, sha(b"")), None);
    }
}
