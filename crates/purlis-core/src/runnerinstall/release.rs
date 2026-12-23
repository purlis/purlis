// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A release's runner asset, brought to the desktop and verified** (ADR 0042, ADR 0078 §5): what
//! a native SSH host is sent (#10266). Its signature is read first, then the asset, both over
//! HTTPS alone, and nothing is handed on that [`super::verify`] did not take.

use super::{Target, Verified, asset_url, verify};
use crate::profilestore::installs::Fetch;

/// The updater's public key, as `app/src-tauri/tauri.conf.json` carries it: base64 of a minisign
/// public key file.
pub const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFENTdFNzcxREM2RDhBRjEKUldUeGltM2NjZWRYcmFiREoxM2hWc2VRSWFoYUs0QjZFSVBRMEw0Rk1sOGtJY1pyNUVhTTBteDkK";

/// The largest asset read, several times any release's.
const MOST_ASSET_BYTES: u64 = 512 << 20;

/// The largest signature read: one is a few hundred bytes.
const MOST_SIGNATURE_BYTES: u64 = 16 << 10;

/// **The asset of `version` for `target`**, read through `fetch` and verified with `public_key`,
/// or why there is none to install.
pub fn asset(
    fetch: &dyn Fetch,
    public_key: &str,
    version: &str,
    target: Target,
) -> Result<(Verified, Vec<u8>), String> {
    let url = asset_url(version, target);
    let read = |url: &str, most: u64| {
        let mut into = Vec::new();
        fetch
            .fetch(url, most, &mut into)
            .map(|()| into)
            .map_err(|why| {
                format!(
                    "purlis couldn't download its version {version} for {} to put on that \
                     machine: {why}",
                    target.said()
                )
            })
    };
    let signature = String::from_utf8(read(&format!("{url}.sig"), MOST_SIGNATURE_BYTES)?)
        .map_err(|_| "the runner's signature is not text".to_owned())?;
    let bytes = read(&url, MOST_ASSET_BYTES)?;
    verify(public_key, &bytes, &signature, version, target).map(|verified| (verified, bytes))
}

#[cfg(test)]
mod tests;
