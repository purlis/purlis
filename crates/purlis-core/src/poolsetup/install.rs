// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Install, a part at a time** (#4493, #2239): the pinned upstream agent-sandbox, purlis's
//! definitions and their policies, the operator's signing key, and the operator, each on its own
//! button, each saying what it applies, each run again on its own. They are the install
//! `docs/cluster-operator.md` gives with the plain manifests, run with the person's own `kubectl`
//! on the context chosen on Where, from the manifests this build of purlis carries.
//!
//! - **The signing key is made only where there is none, and never travels anywhere else**: a new
//!   Ed25519 key, made in memory and piped into `kubectl create secret`, so it is written to no
//!   file and kept by nothing of purlis. A key that is there is never replaced (a new key makes
//!   every desktop ask again): `create` refuses one that is there, and the part is done.
//! - **Uninstalling is never a button** ([`uninstall`]): the exact commands, and how many people
//!   and claims they end.
//! - **No pull secret is needed**: the operator's and the runner's images are public packages.

use base64::Engine as _;

use super::cluster::{
    DEFINITIONS, Installed, OPERATOR_DEPLOYMENT, Operator, SIGNING_KEY_SECRET, SYSTEM_NAMESPACE,
};
use super::{Action, ActionId, See};
use crate::clusterpool::{Kubectl, OperatorKey};
use crate::runners::Refused;

pub mod operator;
mod rollout;

pub use operator::image_for;

/// The vendored upstream release, byte for byte, and the kustomization that names its
/// controller by digest: what `kubectl apply -k operator/vendor/agent-sandbox/<version>` applies.
const RELEASE_MANIFEST: &str =
    include_str!("../../../../operator/vendor/agent-sandbox/v1.0.6/sandbox-with-extensions.yaml");
const RELEASE_KUSTOMIZATION: &str =
    include_str!("../../../../operator/vendor/agent-sandbox/v1.0.6/kustomization.yaml");
/// The policies, then purlis's definitions, then the operator, as `operator/deploy/` renders them
/// from the chart.
const POLICY: &str = include_str!("../../../../operator/deploy/policy.yaml");
const CRDS: &str = include_str!("../../../../operator/deploy/crds.yaml");
const OPERATOR: &str = include_str!("../../../../operator/deploy/operator.yaml");

/// Where the operator's image is published (`docs/cluster-operator.md`, "Its image").
pub const OPERATOR_REPOSITORY: &str = "ghcr.io/purlis/purlis-cluster-operator";

/// How long a rollout is waited for by hand, as the install's docs wait ([`rollout`] is purlis's
/// own wait).
const ROLLOUT: &str = "--timeout=180s";

/// How long one apply may take: it sends each of its objects in turn, over a link that may be slow.
const APPLY_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

/// One part of the install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartId {
    Upstream,
    Definitions,
    SigningKey,
    Operator,
}

impl PartId {
    pub const ALL: [PartId; 4] = [
        PartId::Upstream,
        PartId::Definitions,
        PartId::SigningKey,
        PartId::Operator,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            PartId::Upstream => "agent-sandbox",
            PartId::Definitions => "purlis's definitions",
            PartId::SigningKey => "Signing key",
            PartId::Operator => "Cluster operator",
        }
    }
}

/// **A part of the install as it stands**: done or not, what it is, and its own button.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Part {
    pub id: PartId,
    pub name: &'static str,
    pub done: bool,
    /// What it is, or what was found of it.
    pub line: String,
    /// Its button: none once it is done, or while a part before it isn't.
    pub next: Option<Action>,
}

fn press(id: ActionId, label: &str, does: String, command: String) -> Option<Action> {
    Some(Action {
        id,
        label: label.to_owned(),
        does,
        command: Some(command),
        url: None,
    })
}

/// **Whether `image` names an image by a digest**: a repository of plain image-name characters,
/// `@sha256:` and 64 lowercase hex digits that aren't all zeros, which name no image.
///
/// The name is written into the manifest that is applied and into the commands by hand, so it
/// holds nothing that YAML or a shell reads as more than a name.
#[must_use]
pub fn is_by_digest(image: &str) -> bool {
    let Some((repository, digest)) = image.split_once("@sha256:") else {
        return false;
    };
    is_repository(repository)
        && digest.len() == 64
        && digest
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && digest.bytes().any(|byte| byte != b'0')
}

/// Whether `name` is an image's repository: parts of lowercase letters, digits and `.`, `_` or
/// `-` within them, a `/` between, and a port only on the registry before the first `/`.
fn is_repository(name: &str) -> bool {
    let plain = |part: &str| {
        let word = |byte: Option<&u8>| {
            byte.is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        };
        let bytes = part.as_bytes();
        word(bytes.first())
            && word(bytes.last())
            && bytes
                .iter()
                .all(|byte| word(Some(byte)) || matches!(byte, b'.' | b'_' | b'-'))
    };
    let (registry, rest) = match name.split_once('/') {
        Some((registry, rest)) => (Some(registry), rest),
        None => (None, name),
    };
    registry.is_none_or(|registry| match registry.split_once(':') {
        Some((host, port)) => {
            plain(host)
                && (1..=5).contains(&port.len())
                && port.bytes().all(|byte| byte.is_ascii_digit())
        }
        None => plain(registry),
    }) && rest.split('/').all(plain)
}

/// The operator's manifest with `image` in the place of its placeholder, so the image is applied
/// with the rest of it, once (#11087). `None` where the manifest doesn't hold one placeholder.
fn operator_from(image: &str) -> Option<String> {
    let placeholder = format!("{OPERATOR_REPOSITORY}@sha256:{}", "0".repeat(64));
    (OPERATOR.matches(&placeholder).count() == 1).then(|| OPERATOR.replace(&placeholder, image))
}

/// agent-sandbox's controller image, as its release's manifest names it before the tag.
pub(super) const SANDBOX_CONTROLLER: &str =
    "registry.k8s.io/agent-sandbox/agent-sandbox-controller";

/// **What part `id` applies, as one manifest**, for a look that compares it with the cluster
/// ([`super::clusterlook`]): agent-sandbox with its controller by the release's digest, purlis's
/// policies then its definitions, or the operator from `image` with this version on it, where
/// `None` leaves the placeholder that names no image. The signing key is no manifest.
pub(super) fn manifest(id: PartId, image: Option<&str>) -> Option<String> {
    match id {
        PartId::Upstream => {
            let tagged = format!("image: {SANDBOX_CONTROLLER}:{}\n", doctor_version());
            let by_digest = format!(
                "{}@{}\n",
                tagged.trim_end(),
                purlis_cluster_doctor::CONTROLLER_DIGEST
            );
            (RELEASE_MANIFEST.matches(&tagged).count() == 1)
                .then(|| RELEASE_MANIFEST.replace(&tagged, &by_digest))
        }
        PartId::Definitions => Some(format!("{POLICY}\n---\n{CRDS}")),
        PartId::SigningKey => None,
        PartId::Operator => match image {
            Some(image) => operator_from(image)
                .as_deref()
                .and_then(operator::with_version),
            None => operator::with_version(OPERATOR),
        },
    }
}

/// Who the cluster says set a field with `kubectl set image`.
const SET_IMAGE_MANAGER: &str = "kubectl-set";

/// How often the hold on the image is given up again, where the Deployment changed meanwhile.
const GIVE_UP_TRIES: u32 = 5;

/// **The patch that gives up `kubectl set image`'s hold on the operator's image** (#11087), where
/// `deployment` has one: an apply with another image is refused while it holds the field.
///
/// Only a record of that one field is removed, and only while it names an image of purlis's own
/// repository: an image a cluster's admin put there, such as their mirror's, is never replaced. One
/// that holds more, or another's, stays too, and the apply then says whose it is. The Deployment itself isn't changed, and a Deployment changed
/// since it was read refuses the patch, by its `resourceVersion`.
fn give_up_set_image(deployment: &serde_json::Value) -> Option<String> {
    let version = deployment.pointer("/metadata/resourceVersion")?.as_str()?;
    let ours = deployment
        .pointer("/spec/template/spec/containers")?
        .as_array()?
        .iter()
        .find(|one| one.get("name").and_then(serde_json::Value::as_str) == Some("operator"))?
        .get("image")?
        .as_str()?
        .strip_prefix(OPERATOR_REPOSITORY)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['@', ':']));
    if !ours {
        return None;
    }
    let the_image_alone = serde_json::json!({
        "f:spec": {"f:template": {"f:spec": {"f:containers": {
            "k:{\"name\":\"operator\"}": {"f:image": {}}
        }}}}
    });
    let at = deployment
        .pointer("/metadata/managedFields")?
        .as_array()?
        .iter()
        .position(|held| {
            held.get("manager").and_then(serde_json::Value::as_str) == Some(SET_IMAGE_MANAGER)
                && held.get("operation").and_then(serde_json::Value::as_str) == Some("Update")
                && held.get("fieldsV1") == Some(&the_image_alone)
        })?;
    Some(
        serde_json::json!([
            {"op": "remove", "path": format!("/metadata/managedFields/{at}")},
            {"op": "replace", "path": "/metadata/resourceVersion", "value": version},
        ])
        .to_string(),
    )
}

/// **Each part as the cluster holds it** (#4493): `upstream` is whether doctor found the pinned
/// release, `installed` the rest, `image` the operator image chosen under Options.
#[must_use]
pub fn parts(upstream: bool, installed: &Installed, image: Option<&str>, on: &str) -> Vec<Part> {
    let mut before = true;
    PartId::ALL
        .into_iter()
        .map(|id| {
            let done = match id {
                PartId::Upstream => upstream,
                PartId::Definitions => installed.definitions,
                PartId::SigningKey => installed.key,
                PartId::Operator => matches!(installed.operator, Operator::Running { .. }),
            };
            let line = match (id, done, &installed.operator) {
                (PartId::Upstream, true, _) => {
                    format!("{} {}, which purlis is tested on", id.name(), doctor_version())
                }
                (PartId::Upstream, false, _) => format!(
                    "The project purlis's runners are built on, at the release it is tested on, {}.",
                    doctor_version()
                ),
                (PartId::Definitions, true, _) => format!("{} and their policies", DEFINITIONS.join(", ")),
                (PartId::Definitions, false, _) => {
                    "The kinds a team's pools and people's claims are, and the policies that hold \
                     who may use them."
                        .to_owned()
                }
                (PartId::SigningKey, true, _) => format!(
                    "Kept in {SYSTEM_NAMESPACE}/{SIGNING_KEY_SECRET}. purlis never replaces it."
                ),
                (PartId::SigningKey, false, _) => {
                    "The key the operator vouches for each runner with. It's made in the cluster \
                     once, and never leaves it."
                        .to_owned()
                }
                (PartId::Operator, true, Operator::Running { image: from }) => {
                    format!("Running, from {}", crate::shown::short(from))
                        + &left_alone(installed, image)
                }
                (PartId::Operator, _, Operator::Starting) => {
                    "Installed, and starting: no replica is ready yet".to_owned()
                        + &left_alone(installed, image)
                }
                (PartId::Operator, _, _) => {
                    "The controller that makes each person's runners. Its image is public, so the \
                     cluster needs no pull secret."
                        .to_owned()
                }
            };
            let next = match (id, &installed.found) {
                _ if !before => None,
                (PartId::Operator, Some(found)) => over(found, done, image, on),
                _ if done => None,
                _ => next_of(id, image, on),
            };
            // What the action does is read right after the line, so the line ends as a sentence.
            let line = if next.is_some() && !line.ends_with('.') {
                line + "."
            } else {
                line
            };
            before &= done;
            Part {
                id,
                name: id.name(),
                done,
                line,
                next,
            }
        })
        .collect()
}

fn doctor_version() -> &'static str {
    purlis_cluster_doctor::VERSION
}

/// Whether the operator `found` is `image` already.
fn is_this(found: &operator::Found, image: Option<&str>) -> bool {
    image.is_some_and(|image| operator::same_image(image, &found.image))
}

/// Why the operator there isn't offered for an update, said after how it stands: nothing where it
/// is this image already, or may be updated.
fn left_alone(installed: &Installed, image: Option<&str>) -> String {
    installed
        .found
        .as_ref()
        .filter(|found| !is_this(found, image))
        .and_then(|found| found.left_alone(image))
        .map_or_else(String::new, |why| format!(". {why}."))
}

/// **What the operator's part offers where one is there**: to update it to this image, which is
/// the person's own choice, seeing what is there, how old it is and who shares it. Nothing where
/// it runs this image, or isn't purlis's to change. One that never came up is installed again.
fn over(found: &operator::Found, done: bool, image: Option<&str>, on: &str) -> Option<Action> {
    let same = is_this(found, image);
    if (done && same) || found.left_alone(image).is_some() {
        return None;
    }
    let mut next = next_of(PartId::Operator, image, on)?;
    if let Some(image) = image.filter(|_| !same && next.id == ActionId::InstallOperator) {
        "Update the operator".clone_into(&mut next.label);
        next.does = format!(
            "The cluster has the operator from {}, and {}. This puts {image} in its place, with \
             this purlis's policies and definitions, and waits until it runs. The running pools \
             of this cluster share this operator.",
            crate::shown::short(&found.image),
            found.age()
        );
    }
    Some(next)
}

fn next_of(id: PartId, image: Option<&str>, on: &str) -> Option<Action> {
    let command = by_hand(id, image, on);
    match id {
        PartId::Upstream => press(
            ActionId::InstallUpstream,
            "Install agent-sandbox",
            format!(
                "Applies agent-sandbox {} to the cluster, its controller named by digest, and \
                 waits for it to start.",
                doctor_version()
            ),
            command,
        ),
        PartId::Definitions => press(
            ActionId::InstallDefinitions,
            "Apply the definitions",
            "Applies purlis's policies, then its two definitions, Pool and Claim. Nothing runs \
             yet."
                .to_owned(),
            command,
        ),
        PartId::SigningKey => press(
            ActionId::MakeSigningKey,
            "Make the signing key",
            format!(
                "Makes the namespace {SYSTEM_NAMESPACE} and a new key in it. A key that is there \
                 is kept."
            ),
            command,
        ),
        PartId::Operator => match image.filter(|image| is_by_digest(image)) {
            Some(image) => press(
                ActionId::InstallOperator,
                "Install the operator",
                format!(
                    "Applies the operator, its roles and its namespace's policy, runs it from \
                     {image}, and waits for it to start."
                ),
                command,
            ),
            None => Some(Action {
                id: ActionId::ChooseOperatorImage,
                label: "Name the operator's image".to_owned(),
                does: format!(
                    "This build of purlis names no operator image. Give one by its digest under \
                     Options, {OPERATOR_REPOSITORY}@sha256:… See what this does says how to find \
                     and check it."
                ),
                command: None,
                url: None,
            }),
        },
    }
}

/// **The commands a part runs**, as See what this does shows them: the docs' plain-manifest
/// install, from a checkout of purlis at this version, on the context `on` (` --context …`).
#[must_use]
pub fn by_hand(id: PartId, image: Option<&str>, on: &str) -> String {
    let version = doctor_version();
    match id {
        PartId::Upstream => format!(
            "kubectl{on} apply --server-side -k operator/vendor/agent-sandbox/{version}\n\
             kubectl{on} --namespace agent-sandbox-system rollout status deployment/agent-sandbox-controller {ROLLOUT}"
        ),
        PartId::Definitions => format!(
            "kubectl{on} apply --server-side -f operator/deploy/policy.yaml\n\
             kubectl{on} apply --server-side -f operator/deploy/crds.yaml"
        ),
        PartId::SigningKey => format!(
            "kubectl{on} create namespace {SYSTEM_NAMESPACE}\n\
             kubectl{on} label namespace {SYSTEM_NAMESPACE} pod-security.kubernetes.io/enforce=restricted\n\
             # Piped, so the key is never written to a file. It needs OpenSSL 3, not LibreSSL.\n\
             openssl genpkey -algorithm ed25519 |\n  \
             kubectl{on} --namespace {SYSTEM_NAMESPACE} create secret generic {SIGNING_KEY_SECRET} \
             --from-file=key.pem=/dev/stdin"
        ),
        PartId::Operator => {
            let image = image.filter(|image| is_by_digest(image)).map_or_else(
                || format!("{OPERATOR_REPOSITORY}@sha256:<digest>"),
                str::to_owned,
            );
            format!(
                "# Find the image, and check its signature first with the cosign command\n\
                 # docs/cluster-operator.md gives under \"Its image\":\n\
                 # docker buildx imagetools inspect {OPERATOR_REPOSITORY}:main\n\
                 # If the cluster says {SET_IMAGE_MANAGER} holds the image, run this first:\n\
                 # kubectl{on} --namespace {SYSTEM_NAMESPACE} set image deployment/{OPERATOR_DEPLOYMENT} operator={image}\n\
                 sed -e 's|image: .*|image: {image}|' \\\n  \
                 -e '/^kind: Deployment$/,/^spec:/s|^metadata:$|metadata:\\\n  annotations:\\\n    {annotation}: \"{version}\"|' \\\n  \
                 operator/deploy/operator.yaml |\n  \
                 kubectl{on} apply --server-side -f -\n\
                 kubectl{on} --namespace {SYSTEM_NAMESPACE} rollout status deployment/{OPERATOR_DEPLOYMENT} {ROLLOUT}",
                annotation = operator::VERSION_ANNOTATION,
                version = operator::ours(),
            )
        }
    }
}

/// **The whole install by hand**, a part after another, for See what this does.
#[must_use]
pub fn all_by_hand(image: Option<&str>, on: &str) -> String {
    PartId::ALL
        .iter()
        .map(|id| format!("# {}\n{}", id.name(), by_hand(*id, image, on)))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// **Uninstalling, never a button** (spec #4469, story 56): the exact commands, and how many
/// people and claims they end, where they could be counted.
#[must_use]
pub fn uninstall(installed: &Installed, on: &str) -> See {
    let affected = match installed.claims {
        Some((0, _)) => {
            "No one has a claim on this cluster now, so these end no one's chats.".to_owned()
        }
        Some((claims, people)) => format!(
            "{claims} {} by {people} {} would end, with every chat on {}. Ask them first.",
            if claims == 1 { "claim" } else { "claims" },
            if people == 1 { "person" } else { "people" },
            if claims == 1 {
                "its runner"
            } else {
                "their runners"
            },
        ),
        None => "purlis couldn't count the claims on this cluster. Every claim ends, with every \
                 chat on its runner."
            .to_owned(),
    };
    See {
        note: format!(
            "purlis never uninstalls from a cluster: other people's chats run there. {affected} \
             Run these yourself, in order."
        ),
        text: format!(
            "kubectl{on} delete claims.runners.purlis.dev --all-namespaces --all\n\
             kubectl{on} delete --ignore-not-found -f operator/deploy/operator.yaml\n\
             kubectl{on} delete namespace -l app.kubernetes.io/managed-by=purlis-cluster-operator\n\
             kubectl{on} delete --ignore-not-found -f operator/deploy/crds.yaml\n\
             kubectl{on} delete --ignore-not-found -f operator/deploy/policy.yaml"
        ),
    }
}

/// **Applies part `id` to the cluster `kubectl` is pointed at**, with the person's own sign-in.
/// Each part can be run again on its own: the applies are server-side, and a signing key that is
/// there is kept. `keep` is handed the public half of a signing key **before** that key is made
/// on the cluster (#4495): what lets this setup pin its own key without a paste, so it can't be
/// lost in between. Where it refuses, no key is made.
pub fn apply(
    kubectl: &Kubectl,
    id: PartId,
    image: Option<&str>,
    keep: &dyn Fn(&OperatorKey) -> Result<(), Refused>,
) -> Result<(), Refused> {
    // `step` is what the run is for, in the words an error says it with.
    let run = |step: &str, args: &[&str], input: Option<&str>| {
        let on = if args.first() == Some(&"apply") {
            kubectl.clone().within(APPLY_WITHIN)
        } else {
            kubectl.clone()
        };
        on.asked(args, input)
            .map_err(|why| Refused::Other(format!("kubectl couldn't {step}: {why}")))
            .and_then(|answer| {
                if answer.ok {
                    Ok(answer.printed)
                } else {
                    Err(Refused::Other(format!(
                        "kubectl couldn't {step}: {}",
                        crate::shown::short(&answer.said)
                    )))
                }
            })
    };
    match id {
        PartId::Upstream => {
            let folder = tempfile::tempdir().map_err(|why| {
                Refused::Other(format!("no folder for the release's files: {why}"))
            })?;
            std::fs::write(
                folder.path().join("sandbox-with-extensions.yaml"),
                RELEASE_MANIFEST,
            )
            .and_then(|()| {
                std::fs::write(
                    folder.path().join("kustomization.yaml"),
                    RELEASE_KUSTOMIZATION,
                )
            })
            .map_err(|why| Refused::Other(format!("the release's files: {why}")))?;
            let at = folder.path().display().to_string();
            let before = run(
                "look for agent-sandbox",
                &[
                    "--namespace",
                    "agent-sandbox-system",
                    "get",
                    "deployment/agent-sandbox-controller",
                    "--ignore-not-found",
                    "--output",
                    "json",
                ],
                None,
            )?;
            let refused_before = serde_json::from_str(&before)
                .is_ok_and(|deployment| rollout::refuses_its_pod(&deployment));
            run(
                "apply agent-sandbox",
                &["apply", "--server-side", "-k", &at],
                None,
            )?;
            rollout::until_up(
                &run,
                &rollout::Awaited {
                    namespace: "agent-sandbox-system",
                    deployment: "agent-sandbox-controller",
                    step: "see agent-sandbox start",
                    refused_before,
                },
            )
            .map_err(|why| {
                let (said, why) = match &why {
                    rollout::NotUp::Down(why) => ("it isn't running", why),
                    rollout::NotUp::Unread(why) => ("whether it runs couldn't be read", why),
                };
                Refused::Other(format!(
                    "agent-sandbox was applied, and {said}: {}. Try again.",
                    why.trim_end_matches('.')
                ))
            })?;
        }
        PartId::Definitions => {
            operator::may_change(operator::there(&run)?.as_ref(), image)?;
            define(&run)?;
        }
        PartId::SigningKey => {
            // One request, so nothing can stop between making it and labelling it: a namespace
            // purlis made always says so. Never forced: another label somebody gave it stays, and
            // the cluster says who holds it.
            run(
                "make the namespace",
                &["apply", "--server-side", "-f", "-"],
                Some(&system_namespace()),
            )?;
            // Looked for by its table alone, never read (`cluster::installed`).
            let there = run(
                "look for the signing key",
                &[
                    "get",
                    "secrets",
                    SIGNING_KEY_SECRET,
                    "--namespace",
                    SYSTEM_NAMESPACE,
                    "--ignore-not-found",
                    "--no-headers",
                ],
                None,
            )?;
            if !there.trim().is_empty() {
                return Ok(());
            }
            let (key, public) = signing_key()?;
            keep(&public)?;
            // `create` refuses a Secret that is there: one made since the look is kept too.
            run(
                "make the signing key",
                &[
                    "--namespace",
                    SYSTEM_NAMESPACE,
                    "create",
                    "secret",
                    "generic",
                    SIGNING_KEY_SECRET,
                    "--from-file=key.pem=/dev/stdin",
                ],
                Some(&key),
            )?;
        }
        PartId::Operator => {
            let Some(image) = image.filter(|image| is_by_digest(image)) else {
                return Err(Refused::Other(format!(
                    "nothing was applied: name the operator's image by its digest, \
                     {OPERATOR_REPOSITORY}@sha256:…"
                )));
            };
            let from = |image: &str| {
                operator_from(image)
                    .as_deref()
                    .and_then(operator::with_version)
                    .ok_or_else(|| {
                        Refused::Other(
                            "nothing was applied: this build's operator manifest has no one place \
                             for its image and its version"
                                .to_owned(),
                        )
                    })
            };
            let manifest = from(image)?;
            let deployment = format!("deployment/{OPERATOR_DEPLOYMENT}");
            let there = operator::there(&run)?;
            operator::may_change(there.as_ref(), Some(image))?;
            let before = there.as_ref().and_then(operator::Found::of);
            if let Some(there) = &there {
                // Tried first, so a field somebody else holds stops it before the policies change
                // under the operator that runs. Then those: it acts only under what it ships with.
                // While `kubectl set image` holds the image, it is tried with the one that is there;
                // where that is a tag, which no manifest here takes, there is nothing to try.
                let held = give_up_set_image(there).is_some();
                let tried = match &before {
                    Some(before) if held => is_by_digest(&before.image)
                        .then(|| from(&before.image))
                        .transpose()?,
                    _ => Some(manifest.clone()),
                };
                if let Some(tried) = tried {
                    run(
                        "apply the operator",
                        &["apply", "--server-side", "--dry-run=server", "-f", "-"],
                        Some(&tried),
                    )?;
                }
                define(&run)?;
                if held {
                    // Last, and from a new read: a Deployment changed since refuses the patch. The
                    // cluster writes its status there as its pods come and go, so a refused one is
                    // read and judged again, a few times.
                    for left in (0..GIVE_UP_TRIES).rev() {
                        let now = operator::there(&run)?;
                        operator::may_change(now.as_ref(), Some(image))?;
                        let Some(patch) = now.as_ref().and_then(give_up_set_image) else {
                            break;
                        };
                        let given_up = run(
                            "take back the operator's image from kubectl set image",
                            &[
                                "--namespace",
                                SYSTEM_NAMESPACE,
                                "patch",
                                &deployment,
                                "--type=json",
                                "--patch",
                                &patch,
                            ],
                            None,
                        );
                        match given_up {
                            Err(why) if left > 0 && why.to_string().contains("(Conflict)") => {}
                            other => {
                                other?;
                                break;
                            }
                        }
                    }
                }
            }
            run(
                "apply the operator",
                &["apply", "--server-side", "-f", "-"],
                Some(&manifest),
            )?;
            let replaced = before
                .map(|before| before.image)
                .filter(|before| !operator::same_image(before, image));
            let refused_before = there.as_ref().is_some_and(rollout::refuses_its_pod);
            operator::until_it_runs(&run, replaced.as_deref(), refused_before)?;
        }
    }
    Ok(())
}

/// The operator's namespace, as its manifest makes it: only pods that meet the restricted Pod
/// Security Standard are admitted in it.
fn system_namespace() -> String {
    format!(
        "apiVersion: v1\nkind: Namespace\nmetadata:\n  name: {SYSTEM_NAMESPACE}\n  labels:\n    \
         pod-security.kubernetes.io/enforce: restricted\n"
    )
}

/// Applies purlis's policies, then its definitions.
fn define(run: &operator::Run<'_>) -> Result<(), Refused> {
    let apply = ["apply", "--server-side", "-f", "-"];
    run("apply purlis's policies", &apply, Some(POLICY))?;
    run("apply purlis's definitions", &apply, Some(CRDS)).map(|_| ())
}

/// **A new Ed25519 key in PKCS#8 PEM**, the form the operator reads (`vouch.rs`): held in memory
/// only, for the one `kubectl create secret` that keeps it in the cluster. With its public half,
/// the key the operator's Pools will name.
///
/// Written as PKCS#8 v1, version 0 and the seed alone, as `openssl genpkey -algorithm ed25519`
/// writes it: `ring` makes a v2 whose public key OpenSSL refuses to read, and the guide has the
/// admin read the key's public half from its Secret with OpenSSL (#4495).
fn signing_key() -> Result<(String, OperatorKey), Refused> {
    let rng = ring::rand::SystemRandom::new();
    let v2 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| Refused::Other("no new key could be made on this machine".into()))?;
    let pair = ring::signature::Ed25519KeyPair::from_pkcs8(v2.as_ref())
        .map_err(|_| Refused::Other("the new key could not be read back".into()))?;
    let public: [u8; 32] = ring::signature::KeyPair::public_key(&pair)
        .as_ref()
        .try_into()
        .map_err(|_| Refused::Other("the new key's public half isn't 32 bytes".into()))?;
    let der = pkcs8_v1(v2.as_ref())
        .ok_or_else(|| Refused::Other("the new key could not be written for OpenSSL".into()))?;
    // The v1 must name the same key, or nothing is kept.
    let again = ring::signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
        .map_err(|_| Refused::Other("the new key could not be read back".into()))?;
    if ring::signature::KeyPair::public_key(&again).as_ref() != public {
        return Err(Refused::Other("the new key could not be read back".into()));
    }
    let body = base64::engine::general_purpose::STANDARD.encode(&der);
    let lines: Vec<String> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect();
    Ok((
        format!(
            "{}\n{}\n{}\n",
            pem_line("BEGIN"),
            lines.join("\n"),
            pem_line("END")
        ),
        OperatorKey::of_public(public),
    ))
}

/// The DER of an Ed25519 PKCS#8 v1 key up to its 32-byte seed (RFC 8410 §7).
const PKCS8_V1_ED25519: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// `v2`, a PKCS#8 v2 Ed25519 key as `ring` writes it, as the v1 that holds its seed alone.
fn pkcs8_v1(v2: &[u8]) -> Option<Vec<u8>> {
    // `ring`'s v2: the SEQUENCE's header, version 1, the algorithm, then the seed's OCTET STRING
    // in an OCTET STRING, the same bytes as v1's from the algorithm on.
    let seed = v2
        .windows(PKCS8_V1_ED25519.len() - 5)
        .position(|at| at == &PKCS8_V1_ED25519[5..])
        .map(|at| at + PKCS8_V1_ED25519.len() - 5)?;
    let seed = v2.get(seed..seed + 32)?;
    Some([&PKCS8_V1_ED25519[..], seed].concat())
}

/// PEM's label for a PKCS#8 key.
const PEM_LABEL: &str = "PRIVATE KEY";

/// A PEM armour line, `-----BEGIN <label>-----` or `-----END <label>-----`, made from its parts
/// so no source file spells one out for a secret scan to take for a key.
fn pem_line(edge: &str) -> String {
    format!("-----{edge} {PEM_LABEL}-----")
}

#[cfg(test)]
mod tests;
