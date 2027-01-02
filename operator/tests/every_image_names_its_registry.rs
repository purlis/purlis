// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Every image the install runs is named with its registry. A cluster on cri-o may refuse a short
//! name (`purlis/purlis-cluster-operator`), which containerd, and so kind, completes to Docker
//! Hub: no kind run can find one.

mod common;

use purlis_cluster_operator::upstream::VERSION;
use serde_json::Value;
use std::path::PathBuf;

/// Whether `image` starts with a registry's host: a name with a dot or a port, or `localhost`.
fn names_its_registry(image: &str) -> bool {
    image
        .split_once('/')
        .is_some_and(|(host, _)| host == "localhost" || host.contains(['.', ':']))
}

/// Every string a document holds under the key `image`, however deep.
fn images_in(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, held) in fields {
                match held.as_str() {
                    Some(image) if key == "image" => found.push(image.to_owned()),
                    _ => images_in(held, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| images_in(item, found)),
        _ => {}
    }
}

#[test]
fn a_short_name_is_told_from_one_with_its_registry() {
    for short in [
        "busybox",
        "busybox:1.37",
        "purlis/purlis-cluster-operator",
        "library/busybox@sha256:00",
    ] {
        assert!(!names_its_registry(short), "{short}");
    }
    for whole in [
        "ghcr.io/purlis/purlis-runner@sha256:00",
        "localhost:5001/purlis-runner",
        "localhost/purlis-runner",
        "registry:5000/purlis-runner",
    ] {
        assert!(names_its_registry(whole), "{whole}");
    }
}

#[test]
fn every_image_the_install_runs_names_its_registry() {
    let operator = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let upstream = operator.join("vendor/agent-sandbox").join(VERSION);

    // The plain manifest, which `the_chart.rs` holds to what the chart renders.
    for manifest in [
        operator.join("deploy/operator.yaml"),
        upstream.join("sandbox-with-extensions.yaml"),
    ] {
        let mut images = Vec::new();
        for document in common::yaml_documents(&manifest) {
            images_in(&document, &mut images);
        }
        assert!(!images.is_empty(), "no image in {}", manifest.display());
        for image in images {
            assert!(
                names_its_registry(&image),
                "{} runs {image}, a short name: start it with its registry",
                manifest.display()
            );
        }
    }

    // What upstream's controller is renamed to as it is installed.
    let record = common::yaml_documents(&upstream.join("kustomization.yaml"));
    for image in record[0]["images"].as_array().expect("images") {
        for key in ["name", "newName"] {
            if let Some(name) = image[key].as_str() {
                assert!(names_its_registry(name), "{key} {name} is a short name");
            }
        }
    }
}
