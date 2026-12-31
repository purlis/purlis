// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A failed runner image never holds back a desktop release** (#2880). `release.yml` calls
//! `runner-image.yml` for each release it publishes (#2749); when that fails, the desktop is
//! still published: its manifest names no `runnerImage`, and every pool stays on the runner it
//! has. So the jobs after the image's ask for what they need by name, and never for the image.

use crate::workflow;

use workflow::{Job, job, release_jobs, run_lines, step_value};

/// The jobs the desktop's release waits on, but never the runner image's.
const RELEASE: [&str; 3] = ["manifest", "provenance", "publish"];

/// The job's `if:`, unwrapped from `${{ … }}`.
fn condition(job: &Job) -> String {
    let said = job.condition().unwrap_or_default();
    said.strip_prefix("${{")
        .and_then(|said| said.strip_suffix("}}"))
        .unwrap_or(said)
        .trim()
        .to_owned()
}

#[test]
fn the_desktop_is_published_whatever_became_of_the_runner_image() {
    let jobs = release_jobs();
    for name in RELEASE {
        let job = job(&jobs, name);
        let said = condition(job);
        // Run even where a job before it failed, unless the run was cancelled…
        assert!(said.starts_with("!cancelled() && "), "{name}: {said}");
        assert!(
            said.contains("needs.keys.outputs.publish == 'true'"),
            "{name}: {said}"
        );
        // …and only once each job it needs for the desktop has succeeded, the image's aside.
        // The gate is asked by its answer, `needs.gate.outputs.green`, not by its result: it
        // succeeds for a red `ci` too (`a_dev_build_compiles_before_the_gate_and_signs_after_it`).
        assert!(
            said.contains("needs.gate.outputs.green == 'true'"),
            "{name}: {said}"
        );
        for need in job.needs() {
            if need == "gate" {
                continue;
            }
            if need.starts_with("runner-image") {
                assert!(
                    !said.contains(&format!("needs.{need}.result")),
                    "{name} waits on {need}: {said}"
                );
            } else {
                assert!(
                    said.contains(&format!("needs.{need}.result == 'success'")),
                    "{name} does not ask for {need} by name: {said}"
                );
            }
        }
    }
    // The image's signature is made only for an image that was built.
    let signature = condition(job(&jobs, "runner-image-signature"));
    assert!(
        !signature.contains("always()") && !signature.contains("cancelled()"),
        "{signature}"
    );
}

#[test]
fn a_manifest_names_the_runner_image_only_where_it_was_signed() {
    let jobs = release_jobs();
    let manifest = job(&jobs, "manifest");
    let steps = manifest.steps();
    let download = steps
        .iter()
        .find(|step| {
            step_value(step, "with", "name")
                == Some("purlis-runner-image-${{ needs.plan.outputs.version }}")
        })
        .expect("the manifest downloads the runner image's line");
    assert_eq!(
        download
            .iter()
            .find_map(|line| line.trim().strip_prefix("if:"))
            .map(str::trim),
        Some("needs.runner-image-signature.result == 'success'")
    );
    let writes = steps
        .iter()
        .find(|step| step[0].contains("name: The manifest, and every check it has to pass first"))
        .expect("the manifest is written");
    assert_eq!(
        step_value(writes, "env", "RUNNER_IMAGE_SIGNED"),
        Some("${{ needs.runner-image-signature.result }}")
    );
    let script = run_lines(writes).join("\n");
    assert!(
        script.contains("if [ \"$RUNNER_IMAGE_SIGNED\" = success ]; then"),
        "{script}"
    );
    assert!(script.contains("\"${runner[@]}\""), "{script}");
}

/// **A dev-lane image that fails never holds back the release either** (#9610): the manifest
/// downloads its line only where it was signed, names it only then, and says on the run's
/// summary which images it names.
#[test]
fn a_manifest_names_the_dev_lane_image_only_where_it_was_signed() {
    let jobs = release_jobs();
    let manifest = job(&jobs, "manifest");
    assert!(
        manifest
            .needs()
            .contains(&"runner-image-dev-lane-signature".to_owned()),
        "{:?}",
        manifest.needs()
    );
    let steps = manifest.steps();
    let download = steps
        .iter()
        .find(|step| {
            step_value(step, "with", "name")
                == Some("purlis-runner-dev-lane-image-${{ needs.plan.outputs.version }}")
        })
        .expect("the manifest downloads the dev-lane image's line");
    assert_eq!(
        download
            .iter()
            .find_map(|line| line.trim().strip_prefix("if:"))
            .map(str::trim),
        Some("needs.runner-image-dev-lane-signature.result == 'success'")
    );
    let writes = steps
        .iter()
        .find(|step| step[0].contains("name: The manifest, and every check it has to pass first"))
        .expect("the manifest is written");
    assert_eq!(
        step_value(writes, "env", "DEV_LANE_IMAGE_SIGNED"),
        Some("${{ needs.runner-image-dev-lane-signature.result }}")
    );
    let script = run_lines(writes).join("\n");
    assert!(
        script.contains("if [ \"$DEV_LANE_IMAGE_SIGNED\" = success ]; then")
            && script.contains("runner+=(--dev-lane-image runner/dev-lane-image.txt)"),
        "{script}"
    );
    assert!(script.contains("$GITHUB_STEP_SUMMARY"), "{script}");
}

/// The dev-lane image is built on the runner image the release made, and signed as the
/// dev-lane image, never as the runner image (#9610).
#[test]
fn the_dev_lane_image_is_built_on_the_releases_runner_image_and_signed_as_its_kind() {
    let jobs = release_jobs();
    let call = job(&jobs, "runner-image-dev-lane");
    assert_eq!(call.needs(), ["gate", "plan", "keys", "runner-image"]);
    assert!(
        call.body
            .iter()
            .any(|l| l.trim() == "uses: ./.github/workflows/runner-image-dev-lane.yml"),
        "{:?}",
        call.body
    );
    assert!(
        call.body
            .iter()
            .any(|l| l.trim() == "runner: ${{ needs.runner-image.outputs.image }}"),
        "{:?}",
        call.body
    );
    let signature = job(&jobs, "runner-image-dev-lane-signature");
    let script: String = signature
        .steps()
        .iter()
        .flat_map(|step| run_lines(step))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        script.contains("runner/dev-lane-image.txt \"$VERSION\" --dev-lane"),
        "{script}"
    );
}
