// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Every build file `release.yml` publishes carries a signed SLSA build provenance
//! attestation, made before anything is published and checked again on the bytes `publish`
//! uploads (#583).
//!
//! The attestation is what `gh attestation verify` checks: that a file came out of this
//! repository's `release.yml`, at a named commit. Signing it takes an OIDC token
//! (`id-token: write`) and storing it takes `attestations: write`. So exactly one job holds
//! them, it holds nothing else, and the jobs that hold a release key or can write the release
//! never get them. `publish` only READS attestations, to prove that what it is about to upload
//! is what was attested in this very run.
//!
//! The workflow is read by `workflow/mod.rs`, which the pinning and environment tests share.

use crate::workflow;

use workflow::{
    Job, downloads_by_name, job, release_jobs, run_lines, step_uses, workflow_permissions,
};

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Every flag a verification needs to be pinned to THIS run of THIS workflow, not merely to
/// "something this repository once built".
const RUN_PINNED: [&str; 6] = [
    r#"--repo "$GITHUB_REPOSITORY""#,
    r#"--signer-workflow "$GITHUB_REPOSITORY/.github/workflows/release.yml""#,
    r#"--signer-digest "$GITHUB_WORKFLOW_SHA""#,
    // The commit `plan` chose and every job built (`SHA`, below), which the provenance names.
    r#"--source-digest "$SHA""#,
    "--deny-self-hosted-runners",
    // On the stable channel only, and appended through this array.
    r#"ref=(--source-ref "$GITHUB_REF")"#,
];

/// The index of the job's step that runs `gh attestation verify`, after checking that it
/// carries every run-pinning flag and verifies every file in `dist/`.
fn run_pinned_verification(job: &Job) -> usize {
    let steps = job.steps();
    let (index, step) = steps
        .iter()
        .enumerate()
        .find(|(_, s)| s.iter().any(|l| l.contains("gh attestation verify")))
        .unwrap_or_else(|| panic!("job `{}` runs no `gh attestation verify`", job.name));
    let text = step.join("\n");
    assert!(
        text.contains("for f in dist/*; do"),
        "job `{}` verifies every file in dist/:\n{text}",
        job.name
    );
    for flag in RUN_PINNED {
        assert!(
            text.contains(flag),
            "job `{}`'s verification lacks `{flag}`:\n{text}",
            job.name
        );
    }
    // `SHA` is `plan`'s, in the job's own env, where no step can set another.
    assert!(
        job.body
            .iter()
            .any(|l| l == "      SHA: ${{ needs.plan.outputs.sha }}"),
        "job `{}` pins the source commit to something other than plan's sha",
        job.name
    );
    assert!(
        !job.body.iter().any(|l| l.starts_with("          SHA:")),
        "job `{}` has a step that sets its own SHA",
        job.name
    );
    assert!(
        text.contains(r#"[ "$CHANNEL" = stable ]"#) && text.contains(r#""${ref[@]}""#),
        "job `{}` pins the source ref on the stable channel:\n{text}",
        job.name
    );
    index
}

#[test]
fn the_provenance_job_attests_what_the_build_made_whenever_the_run_publishes() {
    let jobs = release_jobs();
    let provenance = job(&jobs, "provenance");

    assert!(
        provenance.needs().contains(&"build".to_owned()),
        "provenance needs {:?}; it attests the build's output, so it needs `build`",
        provenance.needs()
    );
    // Whatever became of the runner image (#2880).
    assert!(
        provenance
            .condition()
            .is_some_and(|said| said.contains("needs.keys.outputs.publish == 'true'")),
        "a published build is attested, and one published nowhere is not: {:?}",
        provenance.condition()
    );

    let steps = provenance.steps();
    let (attest_at, attest) = steps
        .iter()
        .enumerate()
        .find(|(_, s)| step_uses(s).is_some_and(|u| u.starts_with("actions/attest@")))
        .expect("the provenance job runs actions/attest");
    assert!(
        attest.iter().any(|l| l.trim() == "subject-path: dist/*"),
        "it attests every file the build jobs uploaded: {attest:#?}"
    );
    // Proved on the spot, the way a person installing it would: an attestation that does not
    // verify is not one.
    assert!(run_pinned_verification(provenance) > attest_at);
}

#[test]
fn publish_downloads_only_the_builds_and_verifies_them_before_it_uploads_anything() {
    let jobs = release_jobs();
    let publish = job(&jobs, "publish");
    assert!(
        publish.needs().contains(&"provenance".to_owned()),
        "publish needs {:?}; it must wait for `provenance`",
        publish.needs()
    );

    let steps = publish.steps();
    let verify_at = run_pinned_verification(publish);
    let first_upload = steps
        .iter()
        .position(|s| {
            s.iter().any(|l| {
                l.contains("gh release create")
                    || l.contains("gh release edit")
                    || l.contains("replace-release-assets.sh")
            })
        })
        .expect("publish uploads something");
    assert!(
        verify_at < first_upload,
        "publish verifies the provenance of what it uploads BEFORE it uploads it"
    );
}

#[test]
fn only_the_provenance_job_can_sign_and_publish_can_only_read() {
    let jobs = release_jobs();
    let provenance = job(&jobs, "provenance");
    assert_eq!(
        provenance.permissions(),
        Some(pairs(&[("attestations", "write"), ("id-token", "write")])),
        "the provenance job checks nothing out and writes nothing but the attestation"
    );
    assert!(
        !provenance.reads_a_secret() && !provenance.publishes(),
        "the job that signs provenance holds no release key and cannot publish"
    );
    assert_eq!(
        job(&jobs, "publish").permissions(),
        Some(pairs(&[("attestations", "read"), ("contents", "write")])),
        "publish writes the release and only reads attestations"
    );

    let signers: Vec<&str> = jobs
        .iter()
        .filter(|j| j.can_mint_an_oidc_token())
        .map(|j| j.name.as_str())
        .collect();
    // `runner-image` calls `runner-image.yml`, whose `index` signs the runner image keyless
    // with its OIDC token (#2749): an image signature, never provenance, in a job that holds no
    // secret and cannot write the release. `runner-image-dev-lane` calls
    // `runner-image-dev-lane.yml`, which signs the dev-lane image the same way (#9610).
    assert_eq!(
        signers,
        ["runner-image", "runner-image-dev-lane", "provenance"],
        "{signers:?}"
    );
    let attesters: Vec<&str> = jobs
        .iter()
        .filter(|j| {
            j.permissions()
                .is_some_and(|p| p.iter().any(|(k, v)| k == "attestations" && v == "write"))
        })
        .map(|j| j.name.as_str())
        .collect();
    // `runner-image` calls `runner-image.yml`, whose `attest` attests the runner image's own
    // provenance and SBOMs to the image in the registry (#2191), never a file of the release.
    // `runner-image-dev-lane` attests the dev-lane image's the same way (#9610).
    assert_eq!(
        attesters,
        ["runner-image", "runner-image-dev-lane", "provenance"],
        "{attesters:?}"
    );
}

#[test]
fn the_workflow_default_stays_read_only() {
    let text = workflow::read(&workflow::workflows_dir().join("release.yml"));
    assert_eq!(workflow_permissions(&text), pairs(&[("contents", "read")]));
}

/// What each build job uploads, by the exact name `build`, `runner-binaries` (each runner
/// platform's purlis and its signature, #723) and `sbom` give it.
const BUILD_ARTIFACTS: [&str; 6] = [
    "purlis-linux-x86_64-${{ needs.plan.outputs.version }}",
    "purlis-macos-arm64-${{ needs.plan.outputs.version }}",
    "purlis-runner-linux-aarch64-${{ needs.plan.outputs.version }}",
    "purlis-runner-linux-x86_64-${{ needs.plan.outputs.version }}",
    "purlis-runner-macos-arm64-${{ needs.plan.outputs.version }}",
    "purlis-sbom-${{ needs.plan.outputs.version }}",
];

/// What `manifest` uploads (#778), which `provenance` attests and `publish` verifies and uploads
/// with the builds.
const MANIFEST_ARTIFACT: &str = "purlis-manifest-${{ needs.plan.outputs.version }}";

/// The attestation's bundle, which `provenance` uploads and `publish` puts on the release (#1133).
const PROVENANCE_ARTIFACT: &str = "purlis-provenance-${{ needs.plan.outputs.version }}";

#[test]
fn provenance_and_publish_take_only_the_build_artifacts_by_their_exact_names() {
    let jobs = release_jobs();
    let mut attested: Vec<&str> = BUILD_ARTIFACTS.to_vec();
    attested.push(MANIFEST_ARTIFACT);
    attested.sort_unstable();
    assert_eq!(
        downloads_by_name(job(&jobs, "provenance")),
        attested,
        "job `provenance`"
    );
    let mut published = attested.clone();
    published.push(PROVENANCE_ARTIFACT);
    published.sort_unstable();
    assert_eq!(
        downloads_by_name(job(&jobs, "publish")),
        published,
        "job `publish`"
    );

    // The names those are: `build` names its artifact after the platform it built and the
    // version `plan` decided.
    let names = job(&jobs, "build")
        .steps()
        .into_iter()
        .find(|s| s[0].trim() == "- name: What this build is called")
        .expect("build names its artifact");
    let lines = run_lines(&names);
    for want in [
        "aarch64-apple-darwin) slug=macos-arm64; updater=darwin-aarch64 ;;",
        "x86_64-unknown-linux-gnu) slug=linux-x86_64; updater=linux-x86_64-appimage ;;",
    ] {
        assert!(lines.iter().any(|l| l == want), "{want} not in {lines:#?}");
    }
    // One `{ … } >> "$GITHUB_OUTPUT"` group writes the step's outputs (shellcheck SC2129), the
    // artifact's name among them. Read as one run of lines, so an echo moved out of the group,
    // where it would print to the log instead of becoming an output, fails here.
    let outputs = [
        "{",
        r#"echo "triple=$triple""#,
        r#"echo "slug=$slug""#,
        r#"echo "updater=$updater""#,
        r#"echo "artifact=$artifact""#,
        r#"} >> "$GITHUB_OUTPUT""#,
    ];
    assert!(
        lines.windows(outputs.len()).any(|w| w == outputs),
        "{outputs:#?} not one run of lines in {lines:#?}"
    );
    // A publish's macOS bundle is handed to `sign-macos` under an `-unsigned-` name, and
    // `purlis-macos-arm64-<version>`, the name every job that publishes downloads, is the one
    // that job uploads once it has signed (ADR 0042, amended 2026-11-25).
    let named = [
        r#"artifact="purlis-$slug-${VERSION}""#,
        r#"if [ "$slug" = macos-arm64 ] && [ "$PUBLISH" = true ]; then"#,
        r#"artifact="purlis-$slug-unsigned-${VERSION}""#,
        "fi",
    ];
    assert!(
        lines.windows(named.len()).any(|w| w == named),
        "{named:#?} not one run of lines in {lines:#?}"
    );
}
