// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner image of a release** (#2749, ruled 2026-10-20): what a Docker pool of purlis's
//! own image moves to after the desktop updates.
//!
//! A release builds purlis's runner image with the version it stamps its app with, and the
//! update manifest names it: `"runnerImage": {"image": "<name>@sha256:<digest>", "signature":
//! "<base64 minisign signature>"}`, beside `version` (`crates/release-manifest`). The manifest
//! itself is not signed, so the image's line is: by the updater's own key, the one the app ships
//! and checks every bundle with (ADR 0042), with the release's version in its trusted comment,
//! as a bundle's is. [`of_this_version`] takes the image only where all of that holds, so a
//! manifest served by anyone else names no image a pool would run.
//!
//! **A release names two images** (#9610): the runner image, and the dev-lane image built on it
//! with a build toolchain, each under a key of its own ([`Kind::key`]). Both are in purlis's one
//! package, so a line alone does not say which it is: the trusted comment of its signature does,
//! as its `file:` field ([`Kind::signed_as`]), and [`of_this_version_as`] takes an image only
//! under the key its signature names. Neither can stand in for the other.

use crate::dockerpool::Image;

/// Which of a release's two images (#9610).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    /// The runner image: `purlis serve` and what a chat runs with. A pool whose row names no
    /// kind is of it.
    #[default]
    Runner,
    /// The dev-lane image: the runner image with the toolchain a chat that builds code needs
    /// (`runner-image/dev.Dockerfile`).
    DevLane,
}

impl Kind {
    /// The update manifest's key for it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Runner => "runnerImage",
            Self::DevLane => "devLaneImage",
        }
    }

    /// The `file:` its signature's trusted comment names, which the updater key's signature
    /// covers: what says which image a line is.
    pub const fn signed_as(self) -> &'static str {
        match self {
            Self::Runner => "runner-image",
            Self::DevLane => "dev-lane-image",
        }
    }

    /// What a sentence calls it: `runner image`, `dev-lane image`.
    pub const fn said(self) -> &'static str {
        match self {
            Self::Runner => "runner image",
            Self::DevLane => "dev-lane image",
        }
    }

    /// **What a pool's row says it as** (`imageKind`, #9610): `dev-lane`; `runner`, which a row
    /// leaves out, being what a row without it is.
    pub const fn row(self) -> &'static str {
        match self {
            Self::Runner => "runner",
            Self::DevLane => "dev-lane",
        }
    }

    /// The kind a pool's row says, [`Kind::row`]: `None` for anything else.
    pub fn from_row(said: &str) -> Option<Kind> {
        [Self::Runner, Self::DevLane]
            .into_iter()
            .find(|kind| kind.row() == said)
    }
}

/// The manifest's key for the runner image.
pub const KEY: &str = Kind::Runner.key();

/// **The label purlis's runner image says its runner contract in** (#10066, ruled 2026-12-20):
/// `runner-image/Dockerfile` sets it to [`contract`], and an image built on it (the dev-lane
/// image) keeps it.
pub const CONTRACT_LABEL: &str = "dev.purlis.runner-contract";

/// **What a desktop asks of its pool's runner beyond the two protocols' majors** (#10066): one
/// more whenever a desktop needs of a runner what an older runner image cannot do, so that every
/// pool's runner is made again at the next update. Nothing else makes a pool's runner again on
/// an update: a newer image alone does not.
///
/// Raising it is the one way a release reaches the runners updates keep, so it rises with:
///
/// - a fix of the runner image's own security: a CVE in its base, or the base's weekly pin
///   (`runner-image/base.json`), which carries those fixes;
/// - any fix of the runner's security in purlis itself, the `purlis` the image runs;
/// - any change to the plugin the image carries (`/usr/local/lib/purlis/plugin`, from
///   `app/src-tauri/plugin`), whose skills and hooks would otherwise go stale on kept runners;
/// - anything else a desktop needs that an older runner image cannot do.
///
/// Raise it, and the `runner-image/Dockerfile` label with it, in the same pull request. A test
/// fails at each change to the Dockerfile or the plugin until `runner-image/contract.sha256` is
/// written again, so each such change is a decision about this number.
pub const RUNNER_CONTRACT: u16 = 2;

/// **The runner contract of this build** (#10066): the session protocol's major, the host link's
/// and [`RUNNER_CONTRACT`], as `session-1.link-1.runner-2`. A pool's runner whose image's
/// [`CONTRACT_LABEL`] says the same is kept after an update ([`crate::pools::follow_when_needed`]).
pub fn contract() -> String {
    format!(
        "session-{}.link-{}.runner-{RUNNER_CONTRACT}",
        purlis_session_protocol::session::VERSION.major,
        purlis_session_protocol::hostlink::VERSION.major,
    )
}

/// **The runner image the update manifest `manifest` names for `version`**, checked with the
/// updater's public key `pubkey` (the base64 `tauri.conf.json` carries): `None` where the
/// manifest is of another version or names none, as a release from before #2749 does.
///
/// Refused, in a sentence, where it names one that is not signed by that key over its exact
/// line, is signed for another version, is not named by its digest, or is not purlis's own
/// runner image.
pub fn of_this_version(
    manifest: &serde_json::Value,
    pubkey: &str,
    version: &str,
) -> Result<Option<Image>, String> {
    of_this_version_as(Kind::Runner, manifest, pubkey, version)
}

/// [`of_this_version`], for the image of `kind` (#9610): the one under its key, signed as that
/// kind. `None` where the manifest names none, as a release whose dev-lane image failed, or
/// one from before it, does.
pub fn of_this_version_as(
    kind: Kind,
    manifest: &serde_json::Value,
    pubkey: &str,
    version: &str,
) -> Result<Option<Image>, String> {
    if manifest.get("version").and_then(serde_json::Value::as_str) != Some(version) {
        return Ok(None);
    }
    let key = kind.key();
    let Some(named) = manifest.get(key) else {
        return Ok(None);
    };
    let text = |field: &str| {
        named
            .get(field)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("the update manifest's {key} has no {field}"))
    };
    let (line, signature) = (text("image")?, text("signature")?);
    verified(kind, pubkey, signature, line.as_bytes(), version)?;
    let image = Image::pinned(line).map_err(|why| why.0)?;
    if !image.is_purlis_own() {
        return Err(format!(
            "the update manifest names {line} as this version's {}, which is not purlis's own",
            kind.said()
        ));
    }
    Ok(Some(image))
}

/// **The runner image a new pool is offered** (the person's ruling of 2026-10-30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offered {
    /// This version's own.
    Ours(Image),
    /// A newer version's, named by the manifest of the channel's newest release: an update of
    /// purlis to `version` is waiting.
    Newer { image: Image, version: String },
    /// None: the manifest names none for its version, or is of an older version than this one.
    None,
}

/// **The runner image the update manifest `manifest` offers a new pool of this version,
/// `ours`**, checked with the updater's public key `pubkey`: this version's own, where the
/// manifest is of this version; or, where it is of a newer one, that version's, checked
/// exactly as [`of_this_version`] checks this version's, for the manifest's version. Refused
/// where the manifest names no version, or an image that check refuses.
pub fn offered(manifest: &serde_json::Value, pubkey: &str, ours: &str) -> Result<Offered, String> {
    offered_as(Kind::Runner, manifest, pubkey, ours)
}

/// [`offered`], for the image of `kind` (#9610): a pool that builds code is offered the dev-lane
/// image, checked as [`of_this_version_as`] checks it, and none where the release names none,
/// never the runner image in its place.
pub fn offered_as(
    kind: Kind,
    manifest: &serde_json::Value,
    pubkey: &str,
    ours: &str,
) -> Result<Offered, String> {
    let version = manifest
        .get("version")
        .and_then(serde_json::Value::as_str)
        .ok_or("the update manifest names no version")?;
    if version == ours {
        let image = of_this_version_as(kind, manifest, pubkey, ours)?;
        return Ok(image.map_or(Offered::None, Offered::Ours));
    }
    let newer = match (
        semver::Version::parse(version),
        semver::Version::parse(ours),
    ) {
        (Ok(theirs), Ok(ours)) => theirs > ours,
        _ => false,
    };
    if !newer {
        return Ok(Offered::None);
    }
    Ok(match of_this_version_as(kind, manifest, pubkey, version)? {
        Some(image) => Offered::Newer {
            image,
            version: version.to_owned(),
        },
        None => Offered::None,
    })
}

/// **Whether a runner of purlis `theirs` is behind this desktop's `ours`** (#8650): older by
/// semver, so the follow to this version's image moves it forward. One that is newer, or whose
/// version is not one, is not.
pub fn behind(theirs: &str, ours: &str) -> bool {
    match (semver::Version::parse(theirs), semver::Version::parse(ours)) {
        (Ok(theirs), Ok(ours)) => theirs < ours,
        _ => false,
    }
}

/// Whether `signature`, base64 of a minisign signature file, is the updater key `pubkey`'s
/// over `signed`, for `version` by its trusted comment's `version:` field, and as the image of
/// `kind` by its `file:` field.
fn verified(
    kind: Kind,
    pubkey: &str,
    signature: &str,
    signed: &[u8],
    version: &str,
) -> Result<(), String> {
    use base64::Engine as _;
    let said = kind.said();
    let text = |b64: &str, what: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| format!("the {what} is not base64 text"))
    };
    let key = minisign_verify::PublicKey::decode(&text(pubkey, "updater's public key")?)
        .map_err(|why| format!("the updater's public key could not be read: {why}"))?;
    let signature =
        minisign_verify::Signature::decode(&text(signature, &format!("{said}'s signature"))?)
            .map_err(|why| format!("the {said}'s signature could not be read: {why}"))?;
    key.verify(signed, &signature, false).map_err(|why| {
        format!("the {said}'s signature is not the updater key's over its line: {why}")
    })?;
    let field = |name: &str| {
        signature
            .trusted_comment()
            .split('\t')
            .find_map(|field| field.strip_prefix(name))
            .map(str::to_owned)
    };
    let signed_for = field("version:");
    if signed_for.as_deref() != Some(version) {
        return Err(format!(
            "the {said} is signed for {}, not for {version}",
            signed_for.as_deref().unwrap_or("no version")
        ));
    }
    let signed_as = field("file:");
    if signed_as.as_deref() != Some(kind.signed_as()) {
        return Err(format!(
            "the update manifest names as its {said} an image signed as {}, not as {}",
            signed_as.as_deref().unwrap_or("nothing"),
            kind.signed_as()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
