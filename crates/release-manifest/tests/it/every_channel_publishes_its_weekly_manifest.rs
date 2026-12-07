// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each channel's publish uploads its weekly manifest beside its manifest, and both last (OB-17).
//!
//! `release-manifest` writes the two from one string; this checks the workflow uploads both (from
//! `dist`, where `publish` verified their provenance with the builds, #778),
//! after every asset they name, so the first update check of a week never reads a manifest
//! that is missing or one that names a bundle not uploaded yet.

use purlis_core::updates::{Channel, DEV_TAG};

fn release_yml() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../.github/workflows/release.yml"
    );
    std::fs::read_to_string(path).expect("release.yml is in the repository")
}

#[test]
fn every_channel_uploads_its_weekly_manifest_with_its_manifest_after_its_assets() {
    let workflow = release_yml();
    for (channel, tag) in [(Channel::Stable, "\"$TAG\""), (Channel::Dev, DEV_TAG)] {
        let manifests = format!(
            "tools/replace-release-assets.sh {tag} dist/{} dist/{}",
            channel.manifest(),
            channel.weekly_manifest()
        );
        let assets = format!("tools/replace-release-assets.sh {tag} \"${{assets[@]}}\"");
        let at = workflow
            .find(&manifests)
            .unwrap_or_else(|| panic!("release.yml has no `{manifests}`"));
        let after = workflow[..at]
            .rfind(&assets)
            .or_else(|| workflow[..at].rfind("gh release create"));
        assert!(
            after.is_some(),
            "{} is uploaded before the assets it names",
            channel.name()
        );
    }
}

/// **A dev publish uploads the build's own manifest with `dev.json`, after its assets** (#8650):
/// the name `Channel::release_endpoint` reads on the `dev` release, so a desktop the channel
/// has moved past still finds its own version's runner image.
#[test]
fn a_dev_publish_uploads_its_own_manifest_with_the_channels() {
    let workflow = release_yml();
    let manifests = format!(
        "tools/replace-release-assets.sh {DEV_TAG} dist/{} dist/{} dist/{}",
        Channel::Dev.manifest(),
        Channel::Dev.weekly_manifest(),
        Channel::Dev.release_manifest("$VERSION"),
    );
    let at = workflow
        .find(&manifests)
        .unwrap_or_else(|| panic!("release.yml has no `{manifests}`"));
    let assets = format!("tools/replace-release-assets.sh {DEV_TAG} \"${{assets[@]}}\"");
    assert!(
        workflow[..at].rfind(&assets).is_some(),
        "the dev build's own manifest is uploaded before the assets it names"
    );
}
