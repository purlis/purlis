// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use base64::Engine as _;

use super::*;

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

struct Key(minisign::KeyPair);

impl Key {
    fn new() -> Key {
        Key(minisign::KeyPair::generate_unencrypted_keypair().unwrap())
    }

    fn public(&self) -> String {
        b64(self.0.pk.to_box().unwrap().into_string().as_bytes())
    }

    /// A signature of `line` as the release makes one: the updater's key, `version` in its
    /// trusted comment.
    fn sign(&self, line: &str, version: &str) -> String {
        self.sign_as(Kind::Runner, line, version)
    }

    /// A signature of `line` as the release makes one for the image of `kind`: its `file:` in
    /// the trusted comment beside the version.
    fn sign_as(&self, kind: Kind, line: &str, version: &str) -> String {
        let file = kind.signed_as();
        let trusted = format!("timestamp:1790077121\tfile:{file}\tversion:{version}");
        let signature = minisign::sign(
            None,
            &self.0.sk,
            std::io::Cursor::new(line.as_bytes()),
            Some(&trusted),
            Some("signature from tauri secret key"),
        )
        .unwrap();
        b64(signature.into_string().as_bytes())
    }
}

fn manifest(version: &str, image: &str, signature: &str) -> serde_json::Value {
    serde_json::json!({
        "version": version,
        "platforms": {},
        "runnerImage": { "image": image, "signature": signature },
    })
}

#[test]
fn the_runner_image_the_updater_key_signed_for_this_version_is_taken() {
    let key = Key::new();
    let found = of_this_version(
        &manifest("0.4.2-dev.17", IMAGE, &key.sign(IMAGE, "0.4.2-dev.17")),
        &key.public(),
        "0.4.2-dev.17",
    )
    .unwrap();
    assert_eq!(found.unwrap().as_str(), IMAGE);
}

#[test]
fn a_manifest_of_another_version_or_with_no_runner_image_names_none() {
    let key = Key::new();
    let signed = key.sign(IMAGE, "0.4.2-dev.18");
    assert_eq!(
        of_this_version(
            &manifest("0.4.2-dev.18", IMAGE, &signed),
            &key.public(),
            "0.4.2-dev.17"
        ),
        Ok(None)
    );
    assert_eq!(
        of_this_version(
            &serde_json::json!({ "version": "0.4.2-dev.17" }),
            &key.public(),
            "0.4.2-dev.17"
        ),
        Ok(None)
    );
}

#[test]
fn a_runner_image_not_signed_by_the_updater_key_for_this_version_over_its_line_is_refused() {
    let (key, other) = (Key::new(), Key::new());
    let version = "0.4.2-dev.17";
    let another = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    for (named, signature) in [
        // Another key's.
        (IMAGE, other.sign(IMAGE, version)),
        // Another line's: the image swapped for another under the same signature.
        (another, key.sign(IMAGE, version)),
        // Another version's.
        (IMAGE, key.sign(IMAGE, "0.4.2-dev.16")),
        // No signature.
        (IMAGE, String::new()),
    ] {
        assert!(
            of_this_version(
                &manifest(version, named, &signature),
                &key.public(),
                version
            )
            .is_err(),
            "{named} {signature}"
        );
    }
}

#[test]
fn a_signed_image_that_is_not_purlis_own_or_not_pinned_is_refused() {
    let key = Key::new();
    let version = "0.4.2";
    for line in [
        "registry.example/team/runner@sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
        "ghcr.io/purlis/purlis-runner:main",
    ] {
        assert!(
            of_this_version(
                &manifest(version, line, &key.sign(line, version)),
                &key.public(),
                version
            )
            .is_err(),
            "{line}"
        );
    }
}

/// Both of a release's images, each under its key and signed as its kind (#9610).
fn both(version: &str, runner: (&str, &str), dev_lane: (&str, &str)) -> serde_json::Value {
    serde_json::json!({
        "version": version,
        "platforms": {},
        "runnerImage": { "image": runner.0, "signature": runner.1 },
        "devLaneImage": { "image": dev_lane.0, "signature": dev_lane.1 },
    })
}

const DEV_LANE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn a_release_names_its_dev_lane_image_beside_its_runner_image() {
    let key = Key::new();
    let version = "0.5.2-dev.3001";
    let doc = both(
        version,
        (IMAGE, &key.sign_as(Kind::Runner, IMAGE, version)),
        (DEV_LANE, &key.sign_as(Kind::DevLane, DEV_LANE, version)),
    );
    let runner = of_this_version_as(Kind::Runner, &doc, &key.public(), version).unwrap();
    let dev_lane = of_this_version_as(Kind::DevLane, &doc, &key.public(), version).unwrap();
    assert_eq!(runner.unwrap().as_str(), IMAGE);
    assert_eq!(dev_lane.unwrap().as_str(), DEV_LANE);
    assert_eq!(
        of_this_version(&doc, &key.public(), version)
            .unwrap()
            .unwrap()
            .as_str(),
        IMAGE
    );
}

/// **Neither image stands in for the other** (#9610): both are in one package, so only the
/// signature's `file:` says which a line is. The runner image's line under the dev-lane key, or
/// the dev-lane image's under the runner's, signed by the right key for the right version, is
/// refused.
#[test]
fn an_image_signed_as_one_kind_is_refused_under_the_others_key() {
    let key = Key::new();
    let version = "0.5.2-dev.3001";
    let swapped = both(
        version,
        (DEV_LANE, &key.sign_as(Kind::DevLane, DEV_LANE, version)),
        (IMAGE, &key.sign_as(Kind::Runner, IMAGE, version)),
    );
    for kind in [Kind::Runner, Kind::DevLane] {
        let refused = of_this_version_as(kind, &swapped, &key.public(), version).unwrap_err();
        assert!(refused.contains("signed as"), "{kind:?}: {refused}");
    }
    // A signature whose trusted comment names no file at all is no kind's.
    let unnamed = {
        let trusted = format!("timestamp:1790077121\tversion:{version}");
        let signature = minisign::sign(
            None,
            &key.0.sk,
            std::io::Cursor::new(IMAGE.as_bytes()),
            Some(&trusted),
            None,
        )
        .unwrap();
        b64(signature.into_string().as_bytes())
    };
    assert!(of_this_version(&manifest(version, IMAGE, &unnamed), &key.public(), version).is_err());
}

/// A release whose dev-lane image failed names only its runner image (#9610), and one from
/// before it the same: no dev-lane image, and the runner image as before.
#[test]
fn a_manifest_with_no_dev_lane_image_names_none_and_keeps_its_runner_image() {
    let key = Key::new();
    let version = "0.5.2-dev.3001";
    let doc = manifest(version, IMAGE, &key.sign(IMAGE, version));
    assert_eq!(
        of_this_version_as(Kind::DevLane, &doc, &key.public(), version),
        Ok(None)
    );
    assert_eq!(
        of_this_version_as(Kind::Runner, &doc, &key.public(), version)
            .unwrap()
            .unwrap()
            .as_str(),
        IMAGE
    );
}

/// **A new pool is offered this version's image, or a newer version's from the channel's newest
/// manifest** (the person's ruling of 2026-10-30, round 2): a machine behind its channel, as a
/// dev machine is after every merge, is still offered a verified image, said to be that
/// version's.
#[test]
fn a_new_pool_is_offered_this_versions_image_or_the_channels_newer_one() {
    let key = Key::new();
    let ours = "0.4.2-dev.17";
    assert_eq!(
        offered(
            &manifest(ours, IMAGE, &key.sign(IMAGE, ours)),
            &key.public(),
            ours
        ),
        Ok(Offered::Ours(Image::pinned(IMAGE).unwrap()))
    );
    let newer = "0.4.2-dev.18";
    assert_eq!(
        offered(
            &manifest(newer, IMAGE, &key.sign(IMAGE, newer)),
            &key.public(),
            ours
        ),
        Ok(Offered::Newer {
            image: Image::pinned(IMAGE).unwrap(),
            version: newer.to_owned()
        })
    );
}

/// **What a manifest offers is held as strictly as this version's image is**: one signed by
/// another key, for another version than the manifest's, or over another line is refused.
#[test]
fn a_newer_versions_image_is_checked_as_strictly_as_this_versions() {
    let (key, other) = (Key::new(), Key::new());
    let (ours, newer) = ("0.4.2", "0.4.3");
    for signature in [
        other.sign(IMAGE, newer),
        key.sign(IMAGE, ours),
        key.sign("ghcr.io/purlis/purlis-runner:main", newer),
        String::new(),
    ] {
        assert!(
            offered(&manifest(newer, IMAGE, &signature), &key.public(), ours).is_err(),
            "{signature}"
        );
    }
}

/// **None is offered from a manifest that names none, or is of an older version**; one that
/// names no version is refused.
#[test]
fn none_is_offered_from_a_manifest_with_no_image_or_of_an_older_version() {
    let key = Key::new();
    let ours = "0.4.2";
    for version in [ours, "0.4.3"] {
        assert_eq!(
            offered(
                &serde_json::json!({ "version": version }),
                &key.public(),
                ours
            ),
            Ok(Offered::None)
        );
    }
    let older = "0.4.1";
    assert_eq!(
        offered(
            &manifest(older, IMAGE, &key.sign(IMAGE, older)),
            &key.public(),
            ours
        ),
        Ok(Offered::None)
    );
    assert!(offered(&serde_json::json!({}), &key.public(), ours).is_err());
}

/// **Only a runner of an older purlis is behind** (#8650): moving one that is newer, or whose
/// version is not one, to this desktop's image would take it back, so neither is.
#[test]
fn only_a_runner_of_an_older_purlis_is_behind() {
    assert!(behind("0.5.2-dev.2685", "0.5.2-dev.2719"));
    assert!(behind("0.5.1", "0.5.2-dev.2719"));
    assert!(!behind("0.5.2-dev.2723", "0.5.2-dev.2719"));
    assert!(!behind("0.5.2-dev.2719", "0.5.2-dev.2719"));
    assert!(!behind("not a version", "0.5.2-dev.2719"));
}

/// **purlis's runner image says this build's runner contract** (#10066): the label its
/// Dockerfile sets is what a desktop of the same commit keeps a pool's runner by, so a change of
/// either protocol's major, or of [`RUNNER_CONTRACT`], fails here until the label says it too.
#[test]
fn the_runner_image_says_the_runner_contract_of_its_own_build() {
    let dockerfile = include_str!("../../../../runner-image/Dockerfile");
    let said: Vec<&str> = dockerfile
        .lines()
        .filter_map(|line| line.trim().strip_prefix("LABEL "))
        .filter_map(|label| label.trim().strip_prefix(&format!("{CONTRACT_LABEL}=")))
        .collect();
    assert_eq!(said, vec![format!("\"{}\"", contract())], "{dockerfile}");
}

#[test]
fn the_runner_contract_names_both_protocols_majors_and_the_runners_own() {
    assert_eq!(contract(), "session-1.link-1.runner-1");
}

/// **What a kept runner runs, beside what this build would make, is held by the runner
/// contract** (#10066): an update keeps a runner whose image says this build's contract, so a
/// change to the runner image's own file or to the plugin it carries reaches no kept runner
/// unless [`RUNNER_CONTRACT`] rises. The digest of both is recorded beside the contract it was
/// recorded under, in `runner-image/contract.sha256`, and this fails at each change until that
/// record is written again: a decision, with [`RUNNER_CONTRACT`]'s rule before it.
#[test]
fn the_runner_image_and_its_plugin_change_only_with_the_runner_contract_recorded() {
    use sha2::Digest as _;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![std::path::PathBuf::from("runner-image/Dockerfile")];
    let mut folders = vec![std::path::PathBuf::from("app/src-tauri/plugin")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(root.join(&folder)).unwrap() {
            let entry = entry.unwrap();
            let path = folder.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut digest = sha2::Sha256::new();
    for file in &files {
        let named = file.to_string_lossy().replace('\\', "/");
        digest.update(named.as_bytes());
        digest.update([0]);
        digest.update(std::fs::read(root.join(file)).unwrap());
        digest.update([0]);
    }
    let hex: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let now = format!("runner-{RUNNER_CONTRACT} {hex}");
    let recorded =
        std::fs::read_to_string(root.join("runner-image/contract.sha256")).unwrap_or_default();
    assert_eq!(
        recorded.trim_end(),
        now,
        "runner-image/Dockerfile or app/src-tauri/plugin changed since runner-image/contract.sha256 \
         was recorded. An update keeps a runner of this contract, so this change reaches no kept \
         runner. Where it should (a fix to the runner's security, its base, or the plugin's \
         skills or hooks), raise RUNNER_CONTRACT in crates/purlis-core/src/runnerimage.rs and the \
         Dockerfile's label first (docs/runner-image.md). Then write this line into the record:\n{now}"
    );
}
