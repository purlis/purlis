// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The cluster operator's doctor** (#2236): what a cluster lacks before purlis's cluster
//! operator is installed, one line per finding, each naming the next step. The checks and their
//! words live here alone: `purlis-cluster-operator doctor` asks the cluster through kube-rs, and
//! Pool setup's Check the cluster through the person's own `kubectl` (#4492), so the two say the
//! same of the same cluster.
//!
//! It also says where a cluster already holds something the install would refuse later: a
//! namespace outside `purlis-runners-*` that carries the operator's own mark, which opens the
//! operator's mint port to it.
//!
//! It asks the cluster's API server with the credentials of whoever runs it (their kubeconfig's
//! current context) and changes nothing: every request is a read, plus `SelfSubjectAccessReview`,
//! the question `kubectl auth can-i` asks, which the API server answers and keeps nothing of.
//!
//! The checks run against a [`Cluster`]: the operator's kube client and Pool setup's kubectl are
//! the real ones, and tests hand in their own.

use std::fmt;
use std::future::Future;

/// The upstream release the operator is tested against and the vendored definitions are from.
pub const VERSION: &str = "v1.0.6";

/// The digest of upstream's controller image at [`VERSION`], as Kubernetes' image promoter
/// published it (kubernetes/k8s.io, `registry.k8s.io/images/k8s-staging-agent-sandbox/images.yaml`).
/// The install names the controller by it: `operator/vendor/agent-sandbox/<version>/kustomization.yaml`
/// records it beside the vendored manifest, and a test of the operator holds the two equal.
pub const CONTROLLER_DIGEST: &str =
    "sha256:14c479c9e89ca87d05dfcf597840473c0196d6e6eec622a7959e72108d75b24e";

/// What every runner namespace's name starts with.
pub const NAMESPACE_PREFIX: &str = "purlis-runners-";

/// The label, and its value, on each runner namespace the operator makes.
pub const MANAGED_BY: (&str, &str) = ("app.kubernetes.io/managed-by", "purlis-cluster-operator");

/// The oldest Kubernetes purlis supports (spec #2041): pod user namespaces.
pub const MINIMUM: (u32, u32) = (1, 36);

/// The oldest Linux a runner's chats start on: the first with Landlock version 6, which purlis's
/// sandbox needs (`purlis_linux_sandbox::MIN_ABI`). A runner's container runs on its node's kernel.
pub const MINIMUM_KERNEL: (u32, u32) = (6, 12);

/// The definitions the pinned upstream release installs, each with the version purlis uses.
pub const AGENT_SANDBOX_DEFINITIONS: &[(&str, &str)] = &[
    ("sandboxes.agents.x-k8s.io", "v1beta1"),
    ("sandboxtemplates.extensions.agents.x-k8s.io", "v1beta1"),
    ("sandboxwarmpools.extensions.agents.x-k8s.io", "v1beta1"),
    ("sandboxclaims.extensions.agents.x-k8s.io", "v1beta1"),
];

/// Where upstream's controller runs, as its vendored manifest installs it.
pub const AGENT_SANDBOX_CONTROLLER: (&str, &str) =
    ("agent-sandbox-system", "agent-sandbox-controller");

/// Every cluster-scoped kind the install applies, as (API group, resource): the admin needs to
/// create and patch each (`kubectl apply --server-side`), and [`ROLE_RIGHTS`] besides.
pub const CLUSTER_SCOPED: &[(&str, &str)] = &[
    ("", "namespaces"),
    ("apiextensions.k8s.io", "customresourcedefinitions"),
    ("rbac.authorization.k8s.io", "clusterroles"),
    ("rbac.authorization.k8s.io", "clusterrolebindings"),
    (
        "admissionregistration.k8s.io",
        "validatingadmissionpolicies",
    ),
    (
        "admissionregistration.k8s.io",
        "validatingadmissionpolicybindings",
    ),
];

/// The verbs `kubectl apply --server-side` needs on an object it makes or changes.
const APPLY: [&str; 2] = ["create", "patch"];

/// What Kubernetes asks besides, of someone applying cluster roles and their bindings: `escalate`
/// to write a cluster role granting rights they do not hold, `bind` to bind one. Without them the
/// install's cluster roles are refused unless the admin already holds every right they grant.
pub const ROLE_RIGHTS: &[(&str, &str, &str)] = &[
    ("escalate", "rbac.authorization.k8s.io", "clusterroles"),
    ("bind", "rbac.authorization.k8s.io", "clusterroles"),
];

/// The Kubernetes version the API server reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: String,
    pub minor: String,
    pub git_version: String,
}

/// Upstream's controller ([`AGENT_SANDBOX_CONTROLLER`]), as its deployment shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    /// The images of its pod's containers.
    pub images: Vec<String>,
    /// How many of its replicas are ready.
    pub ready: i32,
}

/// A node, as its status shows it (`status.nodeInfo`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    /// Its operating system, `linux` or `windows`.
    pub system: String,
    /// Its kernel, as the node says it: `6.12.0-105.51.5.el9uek.x86_64`.
    pub kernel: String,
}

/// A question the cluster did not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unanswered {
    /// The person running doctor may not ask it.
    Forbidden,
    /// Anything else: the API server unreachable, a credential refused, a body not understood.
    Failed(String),
}

/// What the checks ask of a cluster. Every question only reads.
pub trait Cluster {
    /// Which cluster is asked, as the person knows it: its context and API server.
    fn asked(&self) -> String;
    /// The API server's Kubernetes version.
    fn version(&self) -> impl Future<Output = Result<Version, Unanswered>> + Send;
    /// The versions a custom resource definition serves, or `None` when there is no such
    /// definition.
    fn definition(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<Vec<String>>, Unanswered>> + Send;
    /// Upstream's controller, or `None` when it is not installed.
    fn controller(&self) -> impl Future<Output = Result<Option<Controller>, Unanswered>> + Send;
    /// Whether the person running doctor may `verb` a cluster-scoped `resource` of `group`.
    fn may(
        &self,
        verb: &str,
        group: &str,
        resource: &str,
    ) -> impl Future<Output = Result<bool, Unanswered>> + Send;
    /// The cluster's nodes.
    fn nodes(&self) -> impl Future<Output = Result<Vec<Node>, Unanswered>> + Send;
    /// The names of the namespaces that carry the operator's own mark, [`MANAGED_BY`].
    fn marked_namespaces(&self) -> impl Future<Output = Result<Vec<String>, Unanswered>> + Send;
}

/// One thing the cluster lacks, and the next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub lacks: String,
    pub next: String,
    /// Whether step 1 of the install, applying the pinned upstream release, is what it lacks:
    /// a cluster with nothing on it yet lacks that, and Pool setup's Install step applies it.
    pub install: bool,
}

impl Finding {
    pub fn new(lacks: impl Into<String>, next: impl Into<String>) -> Self {
        Finding {
            lacks: lacks.into(),
            next: next.into(),
            install: false,
        }
    }

    /// A finding the install's step 1 fixes.
    fn upstream(lacks: impl Into<String>, next: impl Into<String>) -> Self {
        Finding {
            install: true,
            ..Finding::new(lacks, next)
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "missing: {}. Next: {}.", self.lacks, self.next)
    }
}

/// What doctor found: what holds, and what the cluster lacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub holds: Vec<String>,
    /// What the person should know that stops nothing: a question that couldn't be asked, or a
    /// thing only part of the cluster lacks.
    pub notes: Vec<String>,
    pub findings: Vec<Finding>,
}

impl Report {
    /// Whether the cluster lacks anything, which is doctor's exit status.
    pub fn lacks_anything(&self) -> bool {
        !self.findings.is_empty()
    }

    fn lacks(&mut self, lacks: impl Into<String>, next: impl Into<String>) {
        self.findings.push(Finding::new(lacks, next));
    }

    fn lacks_upstream(&mut self, lacks: impl Into<String>, next: impl Into<String>) {
        self.findings.push(Finding::upstream(lacks, next));
    }

    /// Whether the cluster lacks something besides what the install's step 1 applies: what stops
    /// a set-up before anything changes (#2239).
    pub fn lacks_more_than_the_install(&self) -> bool {
        self.findings.iter().any(|finding| !finding.install)
    }

    fn holds(&mut self, line: impl Into<String>) {
        self.holds.push(line.into());
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for line in &self.holds {
            writeln!(f, "ok: {line}")?;
        }
        for line in &self.notes {
            writeln!(f, "note: {line}")?;
        }
        for finding in &self.findings {
            writeln!(f, "{finding}")?;
        }
        if self.findings.is_empty() {
            write!(
                f,
                "nothing missing: install the cluster operator as docs/cluster-operator.md says"
            )
        } else {
            write!(
                f,
                "{} missing: install the cluster operator once doctor finds nothing missing",
                self.findings.len()
            )
        }
    }
}

/// Step 1 of the install, the one command that applies the pinned upstream release, its
/// controller named by digest.
fn apply_upstream() -> String {
    format!("kubectl apply --server-side -k operator/vendor/agent-sandbox/{VERSION}")
}

/// The next step when the controller is not the pinned release by its digest.
fn apply_by_digest() -> String {
    format!(
        "apply the pinned release, which names its controller by digest: {}",
        apply_upstream()
    )
}

fn ask_again(error: &str) -> String {
    format!(
        "the cluster answered \"{error}\"; check that kubectl version answers for this context \
         (kubectl config current-context), then run doctor again"
    )
}

/// Every check, in order: Kubernetes, the nodes' kernels, upstream agent-sandbox, the rights to apply the install,
/// and the namespaces that carry the operator's mark.
pub async fn check(cluster: &impl Cluster) -> Report {
    let mut report = Report::default();
    report.holds(format!("asked {}", cluster.asked()));
    match cluster.version().await {
        Ok(version) => kubernetes(&mut report, &version),
        Err(Unanswered::Forbidden) => report.lacks(
            "permission to read the cluster's Kubernetes version",
            "ask a cluster admin to run doctor, or for the system:discovery role",
        ),
        // Nothing else would be answered either: one line, not a guess per check.
        Err(Unanswered::Failed(error)) => {
            report.lacks("an answer from the cluster's API server", ask_again(&error));
            return report;
        }
    }
    kernels(&mut report, cluster).await;
    upstream(&mut report, cluster).await;
    rights(&mut report, cluster).await;
    marks(&mut report, cluster).await;
    report
}

fn leading_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn kubernetes(report: &mut Report, version: &Version) {
    let (major, minor) = MINIMUM;
    let wanted = format!("Kubernetes {major}.{minor} or later");
    let shown = if version.git_version.is_empty() {
        format!("{}.{}", version.major, version.minor)
    } else {
        version.git_version.clone()
    };
    match (
        leading_number(&version.major),
        leading_number(&version.minor),
    ) {
        (Some(has_major), Some(has_minor)) if (has_major, has_minor) >= MINIMUM => {
            report.holds(format!("Kubernetes {shown}"));
        }
        (Some(_), Some(_)) => report.lacks(
            format!("{wanted}: this cluster runs {shown}"),
            format!(
                "upgrade the cluster to {wanted}; its pod user namespaces are what runners need"
            ),
        ),
        _ => report.lacks(
            format!("{wanted}: the API server reports a version doctor cannot read, \"{shown}\""),
            "check the version with kubectl version, and upgrade to 1.36 or later if it is older",
        ),
    }
}

/// **Whether the cluster's nodes run a kernel a runner's chats start on** ([`MINIMUM_KERNEL`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kernels {
    /// Every Linux node does.
    Hold { nodes: usize },
    /// Some do: a runner on one of the others starts no chat. Which those are, with their kernels.
    SomeOlder(String),
    /// None does.
    AllOlder(String),
    /// It couldn't be told, and why.
    NotChecked(String),
}

impl Kernels {
    /// What the nodes the cluster answered, or didn't, say of their kernels. Never a refusal where
    /// they couldn't be read: a teammate's sign-in may not list nodes.
    pub fn of(answered: Result<Vec<Node>, Unanswered>) -> Kernels {
        let nodes = match answered {
            Ok(nodes) => nodes,
            Err(Unanswered::Forbidden) => {
                return Kernels::NotChecked("your sign-in may not list nodes".into());
            }
            Err(Unanswered::Failed(error)) => {
                return Kernels::NotChecked(format!("the cluster answered \"{error}\""));
            }
        };
        // A runner's pod is a Linux one: no node of another system ever takes it.
        let nodes: Vec<Node> = nodes
            .into_iter()
            .filter(|node| node.system.is_empty() || node.system == "linux")
            .collect();
        if nodes.is_empty() {
            return Kernels::NotChecked("the cluster has no Linux node now".into());
        }
        let read: Vec<(&Node, Option<(u32, u32)>)> = nodes
            .iter()
            .map(|node| (node, kernel_of(&node.kernel)))
            .collect();
        let older: Vec<&Node> = read
            .iter()
            .filter(|(_, kernel)| kernel.is_some_and(|kernel| kernel < MINIMUM_KERNEL))
            .map(|(node, _)| *node)
            .collect();
        if older.len() == nodes.len() {
            return Kernels::AllOlder(named(&older));
        }
        if !older.is_empty() {
            return Kernels::SomeOlder(named(&older));
        }
        match read.iter().find(|(_, kernel)| kernel.is_none()) {
            Some((node, _)) => Kernels::NotChecked(format!(
                "node {} names a kernel that can't be read, \"{}\"",
                shown(&node.name),
                shown(&node.kernel)
            )),
            None => Kernels::Hold { nodes: nodes.len() },
        }
    }

    /// What the person should know, where the kernels don't all hold, as sentences.
    pub fn said(&self) -> Option<String> {
        let (major, minor) = MINIMUM_KERNEL;
        match self {
            Kernels::Hold { .. } => None,
            Kernels::SomeOlder(which) => Some(format!(
                "Runners need nodes with Linux {major}.{minor} or later, and some of this \
                 cluster's are older: {which}. A runner placed on one of those starts no chat. \
                 Move them to a newer node image, or keep runners off them with kubectl cordon"
            )),
            Kernels::AllOlder(which) => Some(format!(
                "Runners need nodes with Linux {major}.{minor} or later, and every node of this \
                 cluster is older: {which}. Every chat on a runner there would be refused, since \
                 purlis's sandbox needs Landlock version 6. Move the nodes to a newer node image"
            )),
            Kernels::NotChecked(why) => Some(format!(
                "Whether the nodes run Linux {major}.{minor} or later, which runners need, wasn't \
                 checked: {why}"
            )),
        }
    }
}

/// The most nodes a line names.
const NODES_NAMED: usize = 3;

/// `nodes` with their kernels, the first few by name.
fn named(nodes: &[&Node]) -> String {
    let first: Vec<String> = nodes
        .iter()
        .take(NODES_NAMED)
        .map(|node| format!("{} ({})", shown(&node.name), shown(&node.kernel)))
        .collect();
    let more = nodes.len().saturating_sub(NODES_NAMED);
    let first = first.join(", ");
    if more == 0 {
        first
    } else {
        format!("{first} and {more} more")
    }
}

/// The most characters shown of what a node says of itself.
const NODE_SAID: usize = 100;

/// `said`, a node's own word, as it is shown: printable ASCII, so it can't write a line of its own
/// or move a terminal's cursor.
fn shown(said: &str) -> String {
    said.chars()
        .take(NODE_SAID)
        .map(|c| {
            if c == ' ' || c.is_ascii_graphic() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// The major and minor of a kernel's release, `5.15.0-1064-oracle`.
fn kernel_of(release: &str) -> Option<(u32, u32)> {
    let mut parts = release.split('.');
    Some((
        leading_number(parts.next()?)?,
        leading_number(parts.next()?)?,
    ))
}

async fn kernels(report: &mut Report, cluster: &impl Cluster) {
    let (major, minor) = MINIMUM_KERNEL;
    let kernels = Kernels::of(cluster.nodes().await);
    match &kernels {
        Kernels::Hold { nodes } => {
            report.holds(format!(
                "Linux {major}.{minor} or later on every node ({nodes})"
            ));
        }
        Kernels::AllOlder(which) => report.lacks(
            format!("Linux {major}.{minor} or later on the nodes: every node is older, {which}"),
            "move the nodes to a node image with it; purlis's sandbox needs Landlock version 6, \
             so every chat on a runner there would be refused",
        ),
        Kernels::SomeOlder(_) | Kernels::NotChecked(_) => report.notes.extend(kernels.said()),
    }
}

async fn upstream(report: &mut Report, cluster: &impl Cluster) {
    let wanted = format!("upstream agent-sandbox {VERSION}");
    let mut present = 0;
    let mut absent = Vec::new();
    for &(name, version) in AGENT_SANDBOX_DEFINITIONS {
        match cluster.definition(name).await {
            Ok(Some(served)) => {
                present += 1;
                if !served.iter().any(|v| v == version) {
                    absent.push(format!("{name} serving {version}"));
                }
            }
            Ok(None) => absent.push(name.to_owned()),
            Err(Unanswered::Forbidden) => {
                report.lacks(
                    format!("permission to read customresourcedefinitions, to see whether {wanted} is installed"),
                    "run doctor as a cluster admin, or ask one for get on customresourcedefinitions.apiextensions.k8s.io",
                );
                return;
            }
            Err(Unanswered::Failed(error)) => {
                report.lacks(format!("an answer about {name}"), ask_again(&error));
                return;
            }
        }
    }
    let (namespace, name) = AGENT_SANDBOX_CONTROLLER;
    let controller = match cluster.controller().await {
        Ok(controller) => controller,
        Err(Unanswered::Forbidden) => {
            report.lacks(
                format!("permission to read deployments in {namespace}, to see which release of upstream agent-sandbox runs"),
                format!("run doctor as a cluster admin, or ask one for get on deployments.apps in {namespace}"),
            );
            return;
        }
        Err(Unanswered::Failed(error)) => {
            report.lacks(
                format!("an answer about deployment {namespace}/{name}"),
                ask_again(&error),
            );
            return;
        }
    };
    let has_controller = controller.is_some();
    let Some(controller) = controller.filter(|_| absent.is_empty()) else {
        let apply = format!("apply it, step 1 of the install: {}", apply_upstream());
        if present == 0 && !has_controller {
            report.lacks_upstream(format!("{wanted}: not installed"), apply);
        } else {
            if !has_controller {
                absent.push(format!("its controller, deployment {namespace}/{name}"));
            }
            report.lacks_upstream(
                format!("{wanted}: installed in part, without {}", absent.join(", ")),
                apply,
            );
        }
        return;
    };
    let image = controller
        .images
        .iter()
        .find(|image| image.contains(name))
        .or(controller.images.first());
    let Some(image) = image else {
        report.lacks_upstream(
            format!("{wanted}: doctor cannot tell which release runs, since deployment {namespace}/{name} names no image"),
            apply_by_digest(),
        );
        return;
    };
    let digest = digest_of(image);
    if digest != Some(CONTROLLER_DIGEST) {
        let next = apply_by_digest();
        match (tag_of(image), digest) {
            (Some(VERSION), None) => report.lacks_upstream(
                format!("{wanted}: its controller runs {VERSION} by its tag, not by the pinned release's digest"),
                next,
            ),
            (Some(VERSION), Some(digest)) => report.lacks_upstream(
                format!("{wanted}: its controller's image names {VERSION} at {digest}, which is not the pinned release's {CONTROLLER_DIGEST}"),
                next,
            ),
            (Some(release), _) => report.lacks_upstream(
                format!("{wanted}: the cluster runs {release}, and purlis is tested against {VERSION} only"),
                format!(
                    "check with whoever installed {release} that nothing else needs it, then apply the pinned release over it: {}",
                    apply_upstream()
                ),
            ),
            (None, _) => report.lacks_upstream(
                format!("{wanted}: doctor cannot tell which release runs, since the controller's image \"{image}\" names no tag and not the pinned digest"),
                next,
            ),
        }
        return;
    }
    if controller.ready < 1 {
        report.lacks(
            format!("{wanted}: its controller, deployment {namespace}/{name}, has no ready replica"),
            format!("see why with kubectl -n {namespace} describe deployment {name}, and run doctor again once it is ready"),
        );
    } else {
        report.holds(wanted);
    }
}

/// The digest of an image reference, `registry/repo@sha256:…` or `registry/repo:tag@sha256:…`.
fn digest_of(image: &str) -> Option<&str> {
    image.split_once('@').map(|(_, digest)| digest)
}

/// The tag of an image reference, `registry/repo:tag` or `registry/repo:tag@sha256:…`.
fn tag_of(image: &str) -> Option<&str> {
    let named = image.split('@').next().unwrap_or(image);
    let (_, tag) = named.rsplit_once(':')?;
    (!tag.contains('/')).then_some(tag)
}

async fn rights(report: &mut Report, cluster: &impl Cluster) {
    let applies = CLUSTER_SCOPED
        .iter()
        .flat_map(|&(group, resource)| APPLY.map(|verb| (verb, group, resource)));
    let mut denied = Vec::new();
    let mut roles_denied = Vec::new();
    let mut unasked = Vec::new();
    for (verb, group, resource) in applies.chain(ROLE_RIGHTS.iter().copied()) {
        let what = if group.is_empty() {
            format!("{verb} {resource}")
        } else {
            format!("{verb} {resource}.{group}")
        };
        match cluster.may(verb, group, resource).await {
            Ok(true) => {}
            Ok(false) if ROLE_RIGHTS.contains(&(verb, group, resource)) => roles_denied.push(what),
            Ok(false) => denied.push(what),
            Err(Unanswered::Forbidden) => unasked.push(what),
            Err(Unanswered::Failed(error)) => {
                report.lacks(
                    format!("an answer to whether you may {what}"),
                    ask_again(&error),
                );
                return;
            }
        }
    }
    if !unasked.is_empty() {
        report.lacks(
            format!(
                "permission to ask the cluster what you may do: you may not ask whether you may {}",
                unasked.join(", ")
            ),
            "run doctor as a cluster admin, or ask one for create on selfsubjectaccessreviews.authorization.k8s.io (the system:basic-user role)",
        );
    }
    if denied.is_empty() && roles_denied.is_empty() {
        if unasked.is_empty() {
            report.holds("you may apply the install's cluster-scoped definitions");
        }
        return;
    }
    let mut lacks =
        "permission to apply the install's cluster-scoped definitions: you may not".to_owned();
    if !denied.is_empty() {
        lacks.push(' ');
        lacks.push_str(&denied.join(", "));
    }
    if !roles_denied.is_empty() {
        if !denied.is_empty() {
            lacks.push(',');
        }
        lacks.push(' ');
        lacks.push_str(&roles_denied.join(", "));
        lacks.push_str(", unless you already hold every right the install's cluster roles grant");
    }
    let first = denied
        .first()
        .or(roles_denied.first())
        .cloned()
        .unwrap_or_default();
    report.lacks(
        lacks,
        format!(
            "run doctor as a cluster admin, or ask one for these rights; check each with kubectl auth can-i {first}"
        ),
    );
}

/// A namespace outside `purlis-runners-*` carrying the operator's mark: the mark opens the
/// operator's mint port to the namespace, and the policy on runner namespaces lets no one put it
/// there, so one found is from before the policy held and is told to drop it.
async fn marks(report: &mut Report, cluster: &impl Cluster) {
    let (key, value) = MANAGED_BY;
    let marked = match cluster.marked_namespaces().await {
        Ok(marked) => marked,
        Err(Unanswered::Forbidden) => {
            report.lacks(
                format!("permission to list namespaces, to see whether any outside {NAMESPACE_PREFIX}* carries the operator's mark ({key}={value})"),
                "run doctor as a cluster admin, or ask one for list on namespaces",
            );
            return;
        }
        Err(Unanswered::Failed(error)) => {
            report.lacks(
                "an answer about which namespaces carry the operator's mark",
                ask_again(&error),
            );
            return;
        }
    };
    for name in marked
        .iter()
        .filter(|name| !name.starts_with(NAMESPACE_PREFIX))
    {
        report.lacks(
            format!("the operator's mark on runner namespaces alone: namespace {name}, outside {NAMESPACE_PREFIX}*, carries {key}={value}, which opens the operator's mint port to it"),
            format!("remove the label (kubectl label namespace {name} {key}-)"),
        );
    }
}
