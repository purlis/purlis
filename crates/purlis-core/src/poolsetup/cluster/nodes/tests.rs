// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use purlis_cluster_doctor::{Kernels, MINIMUM_KERNEL};

#[cfg(unix)]
use super::super::Asked;
#[cfg(unix)]
use crate::clusterpool::Kubectl;

/// Doctor's oldest kernel is the one the sandbox itself says it needs.
#[test]
fn the_oldest_kernel_is_the_one_the_sandbox_needs() {
    let (major, minor) = MINIMUM_KERNEL;
    let needs = purlis_linux_sandbox::NEEDS_LANDLOCK;
    assert!(needs.contains(&format!("Linux {major}.{minor}")), "{needs}");
}

/// A stand-in kubectl whose `get nodes` runs `answer`, and whose `auth can-i` says `may`.
#[cfg(unix)]
fn answering(dir: &std::path::Path, answer: &str, may: &str) -> Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncase \"$*\" in\n*'auth can-i list nodes'*) {may};;\n\
             *'get nodes --output jsonpath='*) {answer};;\n*) exit 3;;\nesac\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Kubectl::at(script)
}

#[cfg(unix)]
fn kernels(answer: &str, may: &str) -> Kernels {
    let dir = tempfile::tempdir().unwrap();
    super::kernels(&answering(dir.path(), answer, may), "oke")
}

#[cfg(unix)]
#[test]
fn a_nodes_kernel_is_read_from_kubectls_line_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let lines = r"printf '10.0.10.4\tlinux\t5.15.0-309.180.4.el8uek.x86_64\n10.0.10.5\tlinux\t6.12.0-105.51.5.el9uek.x86_64\n'";
    let kubectl = answering(dir.path(), lines, "echo yes");
    let nodes = super::listed(&Asked {
        kubectl: &kubectl,
        context: "oke",
        server: None,
    })
    .unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].name, "10.0.10.4");
    assert_eq!(nodes[0].system, "linux");
    assert_eq!(nodes[0].kernel, "5.15.0-309.180.4.el8uek.x86_64");
    let Kernels::SomeOlder(which) = super::kernels(&kubectl, "oke") else {
        panic!("one node is older");
    };
    assert!(which.contains("10.0.10.4"), "{which}");
    assert!(!which.contains("10.0.10.5"), "{which}");
}

#[cfg(unix)]
#[test]
fn nodes_the_person_may_not_list_are_not_checked() {
    let refused = "echo 'Error from server (Forbidden): nodes is forbidden' >&2; exit 1";
    let said = kernels(refused, "echo no; exit 1").said().unwrap();
    assert!(said.contains("your sign-in may not list nodes"), "{said}");
    assert!(said.contains("wasn't checked"), "{said}");
    assert!(matches!(
        kernels("echo 'i/o timeout' >&2; exit 1", "echo yes"),
        Kernels::NotChecked(why) if why.contains("i/o timeout")
    ));
}
