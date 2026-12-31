// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const IMAGE: &str = "ghcr.io/purlis/purlis-cluster-operator@sha256:6a06111c3b0a8600feadb270aec771dc239bf407b25625f93f44ab00e11f4d3c";

fn nothing() -> Installed {
    Installed {
        definitions: false,
        key: false,
        operator: Operator::Absent,
        claims: Some((0, 0)),
        claims_in_force_in: None,
    }
}

fn next_ids(parts: &[Part]) -> Vec<Option<ActionId>> {
    parts
        .iter()
        .map(|part| part.next.as_ref().map(|next| next.id))
        .collect()
}

#[test]
fn on_a_cluster_with_nothing_only_the_first_part_has_a_button() {
    let parts = parts(false, &nothing(), Some(IMAGE), "");
    assert_eq!(
        next_ids(&parts),
        [Some(ActionId::InstallUpstream), None, None, None]
    );
    assert!(parts.iter().all(|part| !part.done));
}

#[test]
fn each_part_is_offered_once_those_before_it_are_done() {
    let installed = Installed {
        definitions: true,
        ..nothing()
    };
    let parts = parts(true, &installed, Some(IMAGE), "");
    assert_eq!(
        next_ids(&parts),
        [None, None, Some(ActionId::MakeSigningKey), None]
    );
}

#[test]
fn a_signing_key_that_is_there_is_done_and_offers_no_button() {
    let installed = Installed {
        definitions: true,
        key: true,
        ..nothing()
    };
    let parts = parts(true, &installed, Some(IMAGE), "");
    let key = &parts[2];
    assert!(key.done);
    assert!(key.next.is_none());
    assert!(key.line.contains("never replaces"), "{}", key.line);
    assert_eq!(
        parts[3].next.as_ref().unwrap().id,
        ActionId::InstallOperator
    );
}

#[test]
fn the_operator_waits_for_its_image_by_digest() {
    let installed = Installed {
        definitions: true,
        key: true,
        ..nothing()
    };
    for image in [
        None,
        Some("ghcr.io/purlis/purlis-cluster-operator:main"),
        Some("ghcr.io/purlis/purlis-cluster-operator@sha256:abc"),
        Some(
            "ghcr.io/purlis/purlis-cluster-operator@sha256:\
             0000000000000000000000000000000000000000000000000000000000000000",
        ),
    ] {
        let parts = parts(true, &installed, image, "");
        assert_eq!(
            parts[3].next.as_ref().unwrap().id,
            ActionId::ChooseOperatorImage,
            "{image:?}"
        );
    }
}

#[test]
fn each_button_says_what_it_runs_from_the_same_source_as_see_what_this_does() {
    let installed = Installed {
        definitions: true,
        key: true,
        ..nothing()
    };
    let on = " --context kind-team";
    let parts = parts(true, &installed, Some(IMAGE), on);
    let command = parts[3].next.as_ref().unwrap().command.clone().unwrap();
    assert_eq!(command, by_hand(PartId::Operator, Some(IMAGE), on));
    assert!(
        command.contains(&format!("sed 's|image: .*|image: {IMAGE}|'")),
        "{command}"
    );
    assert_eq!(OPERATOR.matches("image:").count(), 1, "sed names one image");
    assert!(all_by_hand(Some(IMAGE), on).contains(&command));
}

#[test]
fn uninstalling_is_commands_that_say_how_many_people_and_claims_they_end() {
    let installed = Installed {
        claims: Some((3, 2)),
        ..nothing()
    };
    let undo = uninstall(&installed, "");
    assert!(
        undo.note.contains("3 claims by 2 people would end"),
        "{}",
        undo.note
    );
    assert!(undo.note.contains("never uninstalls"), "{}", undo.note);
    assert!(
        undo.text
            .starts_with("kubectl delete claims.runners.purlis.dev")
    );
    let none = uninstall(&nothing(), "");
    assert!(none.note.contains("end no one's chats"), "{}", none.note);
}

#[test]
fn a_new_signing_key_is_an_ed25519_key_in_pkcs8_pem() {
    let (key, public) = signing_key().unwrap();
    let body: String = key
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    assert!(key.starts_with(&format!("{}\n", pem_line("BEGIN"))));
    assert!(key.ends_with(&format!("{}\n", pem_line("END"))));
    let der = base64::engine::general_purpose::STANDARD
        .decode(body)
        .unwrap();
    // PKCS#8 v1, as `openssl genpkey -algorithm ed25519` writes it: version 0 and the 32-byte
    // seed, no public key. OpenSSL refuses the v2 ring writes, and the guide's step 6 has the
    // admin read the key's public half with OpenSSL (#4495).
    assert_eq!(der.len(), 48, "{der:02x?}");
    assert_eq!(
        der[..16],
        [
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20
        ]
    );
    // As the operator reads it (vouch.rs).
    let pair = ring::signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der).unwrap();
    // Its public half is the key the operator's Pools will name (#4495).
    assert_eq!(
        public,
        crate::clusterpool::OperatorKey::of_public(
            ring::signature::KeyPair::public_key(&pair)
                .as_ref()
                .try_into()
                .unwrap()
        )
    );
    assert_ne!(signing_key().unwrap().0, key, "each key is new");
}

/// A stand-in kubectl recording each run's words and what it was handed, which says a Secret is
/// there where `secret_there` is.
#[cfg(unix)]
fn recording(dir: &std::path::Path, secret_there: bool) -> Kubectl {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("kubectl");
    let secret = if secret_there {
        "purlis-cluster-operator-signing-key   Opaque   1     3d"
    } else {
        ""
    };
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *"get secrets"*) printf '%s' '{secret}' ;;
  *"create secret"*) cat > '{handed}' ;;
  *"-f -"*) cat > /dev/null ;;
  *"get namespace"*) ;;
  *) ;;
esac
"#,
            ran = dir.join("ran").display(),
            handed = dir.join("handed").display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    Kubectl::at(script).with_context("kind-team")
}

#[cfg(unix)]
#[test]
fn a_signing_key_that_is_there_is_kept_and_no_key_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let keep = |_: &OperatorKey| panic!("a key that is there was made by no one here");
    let kubectl = recording(dir.path(), true);
    apply(&kubectl, PartId::SigningKey, None, &keep).unwrap();
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    assert!(!ran.contains("create secret"), "{ran}");
    assert!(!dir.path().join("handed").exists());
}

#[cfg(unix)]
#[test]
fn a_new_signing_key_goes_to_the_cluster_on_stdin_and_nowhere_else() {
    let dir = tempfile::tempdir().unwrap();
    let kept = std::cell::Cell::new(false);
    let keep = |_: &OperatorKey| {
        // Kept before the key is on the cluster, so nothing in between can lose it.
        assert!(!dir.path().join("handed").exists());
        kept.set(true);
        Ok(())
    };
    let kubectl = recording(dir.path(), false);
    apply(&kubectl, PartId::SigningKey, None, &keep).unwrap();
    assert!(kept.get(), "the key made here is said");
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    let create = ran
        .lines()
        .find(|line| line.contains("create secret"))
        .expect("a secret made");
    assert!(
        create.ends_with(
            "--namespace purlis-system create secret generic \
             purlis-cluster-operator-signing-key --from-file=key.pem=/dev/stdin"
        ),
        "{create}"
    );
    // The key's words are on no command line, only what kubectl was handed.
    let handed = std::fs::read_to_string(dir.path().join("handed")).unwrap();
    assert!(handed.starts_with(&pem_line("BEGIN")));
    assert!(!ran.contains(PEM_LABEL));
    // Every run was on the chosen context.
    assert!(
        ran.lines()
            .all(|line| line.starts_with("--context kind-team ")),
        "{ran}"
    );
}

#[cfg(unix)]
#[test]
fn no_signing_key_is_made_where_its_public_half_cant_be_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keep = |_: &OperatorKey| Err(Refused::Other("the disk is full".to_owned()));
    let kubectl = recording(dir.path(), false);
    let why = apply(&kubectl, PartId::SigningKey, None, &keep).unwrap_err();
    assert!(why.to_string().contains("the disk is full"), "{why}");
    assert!(!dir.path().join("handed").exists());
}

/// Keeps nothing: for the parts that make no key.
#[cfg(unix)]
const NO_KEY: &dyn Fn(&OperatorKey) -> Result<(), Refused> = &|_| Ok(());

#[cfg(unix)]
#[test]
fn the_operator_is_refused_without_its_image_and_nothing_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = recording(dir.path(), false);
    let refused = apply(&kubectl, PartId::Operator, None, NO_KEY).unwrap_err();
    assert!(
        refused.to_string().contains("nothing was applied"),
        "{refused}"
    );
    assert!(!dir.path().join("ran").exists());
}

#[cfg(unix)]
#[test]
fn upstream_is_applied_from_the_release_this_build_carries_and_waited_on() {
    let dir = tempfile::tempdir().unwrap();
    let kubectl = recording(dir.path(), false);
    apply(&kubectl, PartId::Upstream, None, NO_KEY).unwrap();
    let ran = std::fs::read_to_string(dir.path().join("ran")).unwrap();
    let lines: Vec<&str> = ran.lines().collect();
    assert!(
        lines[0].starts_with("--context kind-team apply --server-side -k /"),
        "{ran}"
    );
    assert!(
        lines[1].contains("rollout status deployment/agent-sandbox-controller"),
        "{ran}"
    );
    // The kustomization names the controller by the digest doctor checks for.
    assert!(RELEASE_KUSTOMIZATION.contains(purlis_cluster_doctor::CONTROLLER_DIGEST));
}

#[test]
fn the_policy_on_claims_pool_setup_waits_for_is_the_one_the_install_applies() {
    let name = format!("  name: {}\n", super::super::cluster::CLAIMS_POLICY);
    assert!(
        POLICY.matches(&name).count() >= 2,
        "operator/deploy/policy.yaml names no policy and binding {}",
        super::super::cluster::CLAIMS_POLICY
    );
}

#[test]
fn an_image_is_a_plain_repository_and_a_digest_that_names_something() {
    let digest = "a".repeat(64);
    for repository in [
        "ghcr.io/purlis/purlis-cluster-operator",
        "localhost:5001/purlis-cluster-operator",
        "registry.example.com:443/team_a/purlis.operator",
        "operator",
    ] {
        assert!(
            is_by_digest(&format!("{repository}@sha256:{digest}")),
            "{repository}"
        );
    }
    for repository in [
        "",
        "/operator",
        "ghcr.io//operator",
        "ghcr.io/operator/",
        "ghcr.io/Purlis/operator",
        "ghcr.io/purlis/operator:main",
        "ghcr.io:port/operator",
        "ghcr.io:/operator",
        "ghcr.io/purlis/operator name",
        "ghcr.io/purlis/operator\nname",
        "ghcr.io/purlis/operator'",
        "ghcr.io/purlis/operator|",
        "ghcr.io/purlis/operator@sha256",
    ] {
        assert!(
            !is_by_digest(&format!("{repository}@sha256:{digest}")),
            "{repository:?}"
        );
    }
    for digest in ["0".repeat(64), "A".repeat(64), "a".repeat(63)] {
        assert!(!is_by_digest(&format!("ghcr.io/purlis/o@sha256:{digest}")));
    }
}

/// A Deployment whose fields `held` names the holders of, as `--show-managed-fields` prints one.
fn held_by(held: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"metadata": {"resourceVersion": "42", "managedFields": held}})
}

/// What `kubectl set image` holds after it named the operator's image.
fn set_image_holds() -> serde_json::Value {
    serde_json::json!({
        "manager": "kubectl-set", "operation": "Update", "apiVersion": "apps/v1",
        "fieldsType": "FieldsV1",
        "fieldsV1": {"f:spec": {"f:template": {"f:spec": {"f:containers": {
            "k:{\"name\":\"operator\"}": {"f:image": {}}
        }}}}}
    })
}

#[test]
fn only_set_images_hold_on_the_image_alone_is_given_up() {
    let applied =
        serde_json::json!({"manager": "kubectl", "operation": "Apply", "fieldsV1": {"f:spec": {}}});
    let patch = give_up_set_image(&held_by(serde_json::json!([applied, set_image_holds()])));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&patch.unwrap()).unwrap(),
        serde_json::json!([
            {"op": "remove", "path": "/metadata/managedFields/1"},
            {"op": "replace", "path": "/metadata/resourceVersion", "value": "42"},
        ])
    );
    let mut anothers = set_image_holds();
    anothers["manager"] = "team-gitops".into();
    let mut more = set_image_holds();
    more["fieldsV1"]["f:spec"]["f:replicas"] = serde_json::json!({});
    for held in [applied, anothers, more] {
        assert_eq!(
            give_up_set_image(&held_by(serde_json::json!([held]))),
            None,
            "{held}"
        );
    }
}

/// The runs of installing the operator on a cluster that answers `deployment` for the one there,
/// and the manifest it was handed.
#[cfg(unix)]
fn installing_over(deployment: &str) -> (Vec<String>, String) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    std::fs::write(at("there"), deployment).unwrap();
    std::fs::write(
        at("kubectl"),
        format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *" get deployment/"*) cat '{there}' ;;
  *"-f -"*) cat >> '{handed}' ;;
esac
"#,
            ran = at("ran").display(),
            there = at("there").display(),
            handed = at("handed").display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(at("kubectl"), std::fs::Permissions::from_mode(0o755)).unwrap();
    apply(
        &Kubectl::at(at("kubectl")).with_context("kind-team"),
        PartId::Operator,
        Some(IMAGE),
        NO_KEY,
    )
    .unwrap();
    let ran = std::fs::read_to_string(at("ran")).unwrap();
    (
        ran.lines().map(str::to_owned).collect(),
        std::fs::read_to_string(at("handed")).unwrap(),
    )
}

#[cfg(unix)]
#[test]
fn the_operator_is_applied_once_with_its_image_in_the_manifest() {
    let (ran, manifest) = installing_over("");
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert!(ran[1].ends_with("apply --server-side -f -"), "{ran:?}");
    assert!(ran[2].contains("rollout status"), "{ran:?}");
    assert_eq!(
        manifest.matches(&format!("image: {IMAGE}\n")).count(),
        1,
        "{manifest}"
    );
    assert!(!manifest.contains(&"0".repeat(64)), "{manifest}");
}

#[cfg(unix)]
#[test]
fn an_operator_whose_image_was_set_by_hand_is_installed_again() {
    let there = held_by(serde_json::json!([set_image_holds()])).to_string();
    let (ran, _) = installing_over(&there);
    assert_eq!(ran.len(), 4, "{ran:?}");
    assert!(
        ran[1].contains("patch deployment/purlis-cluster-operator --type=json"),
        "{ran:?}"
    );
    assert!(ran[2].ends_with("apply --server-side -f -"), "{ran:?}");
    assert!(
        ran.iter().all(|line| !line.contains("force")),
        "nobody's field is forced: {ran:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_refused_run_is_said_by_what_it_was_for() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("kubectl");
    std::fs::write(
        &script,
        "#!/bin/sh\ncase \"$*\" in *rollout*) echo 'timed out' >&2; exit 1 ;; esac\ncat > /dev/null\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let refused = apply(&Kubectl::at(&script), PartId::Operator, Some(IMAGE), NO_KEY).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "kubectl couldn't see the operator start: timed out"
    );
}
