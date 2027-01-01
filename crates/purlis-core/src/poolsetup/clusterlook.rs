// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A look at a cluster before purlis is set up on it**: what is there, what is missing and what
//! stands in the way, so that a plan can be made from it. It changes nothing on the cluster.
//!
//! - **"Not there", "not allowed" and "no answer" are three answers** ([`Answer`]), of every
//!   question. A refusal is told by what the cluster says of the person's rights. kubectl's words
//!   are read once: to tell that they may not ask of their rights at all.
//! - **What an install applies is compared by the cluster itself**: a server-side dry run of
//!   each object, which the cluster stores nothing of, against the object as it is. So one that
//!   was edited, or is an older purlis's, is seen, field by field, with who holds each.
//! - **A node is never said to hold a sandbox**: what reading can't prove is
//!   [`Holds::NotKnownUntilTried`].
//! - **Few runs of kubectl**, since each signs in again: about ten, whatever the cluster holds.
//! - Field values are never kept, and the signing key's Secret is only looked for by its table.

use std::collections::BTreeSet;
use std::time::Duration;

use purlis_cluster_doctor as doctor;
use serde_json::{Value, json};

use super::cluster::{
    DEFINITIONS, OPERATOR_DEPLOYMENT, READ_WITHIN, SIGNING_KEY_SECRET, SYSTEM_NAMESPACE,
};
use super::install::operator::Found;
use super::install::{self, PartId};
use crate::clusterpool::Kubectl;

mod compare;
mod leftovers;
mod namespaces;

pub use compare::Change;
pub use leftovers::{ClaimAt, Leftovers, Recorded};
pub use namespaces::{Used, Whose};

/// How long a run that asks about each object in turn may take: some 30 to 80 requests, over a
/// link that may be slow.
const MANY_WITHIN: Duration = Duration::from_secs(120);

/// The most read of one run: agent-sandbox's definitions alone are over a megabyte as JSON.
const MOST_PRINTED: u64 = 32 * 1024 * 1024;

/// **What a question of the cluster came back with.** That a thing isn't there is an answer, and
/// so only ever inside [`Answer::Told`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer<T> {
    Told(T),
    /// The person's sign-in may not see it.
    NotAllowed,
    /// Nothing that says one or the other: no answer in time, or a run that failed, in its words.
    NoAnswer(String),
}

impl<T> Answer<T> {
    #[must_use]
    pub fn told(&self) -> Option<&T> {
        match self {
            Answer::Told(told) => Some(told),
            Answer::NotAllowed | Answer::NoAnswer(_) => None,
        }
    }

    fn map<U>(self, change: impl FnOnce(T) -> U) -> Answer<U> {
        match self {
            Answer::Told(told) => Answer::Told(change(told)),
            Answer::NotAllowed => Answer::NotAllowed,
            Answer::NoAnswer(why) => Answer::NoAnswer(why),
        }
    }
}

/// What a look is taken with.
#[derive(Debug, Clone, Copy)]
pub struct With<'a> {
    /// The folder this machine keeps its pools in.
    pub config: &'a std::path::Path,
    /// This desktop's device id, by which it knows its own claims.
    pub desktop: Option<&'a str>,
    /// The operator image an install would apply, by digest. Without one, whichever image the
    /// operator there has isn't compared.
    pub image: Option<&'a str>,
    /// How long one run may take ([`super::cluster::Reaching::within`]).
    pub run: Duration,
}

/// **A cluster as it was looked at.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// The API server the context names, and the namespace a claim would be made in.
    pub server: Option<String>,
    pub namespace: String,
    /// Which cluster it is: the uid of its `kube-system` namespace.
    pub cluster: Answer<String>,
    /// Who the cluster says the person is.
    pub account: Answer<String>,
    pub version: Answer<Kubernetes>,
    pub nodes: Answer<Vec<Node>>,
    pub storage: Answer<Vec<StorageClass>>,
    pub rights: Rights,
    /// agent-sandbox, purlis's definitions with their policies, and the operator.
    pub parts: Vec<Part>,
    /// The namespaces an install uses, agent-sandbox's and purlis's, and whose each is.
    pub namespaces: Vec<Used>,
    /// Whether the operator's signing key is there. What it holds is never asked.
    pub signing_key: Answer<bool>,
    /// How agent-sandbox's controller names its image, where it is there.
    pub upstream: Answer<Option<ImageNamed>>,
    pub operator: Answer<Option<Operator>>,
    pub leftovers: Answer<Leftovers>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kubernetes {
    /// As the API server says it.
    pub version: String,
    /// Whether it is one purlis supports; `None` where it can't be read as a version.
    pub supported: Option<bool>,
}

/// A node, as it says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub system: String,
    pub arch: String,
    pub kernel: String,
    /// Its container runtime with its version: `cri-o://1.36.1`.
    pub runtime: String,
    pub holds: Holds,
}

/// **Whether a runner on a node can hold a sandboxed chat**, as far as reading tells. There is no
/// yes: only a command run there proves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holds {
    /// No runner is placed there.
    NotLinux,
    /// Its kernel is older than the sandbox needs.
    TooOld,
    NotKnownUntilTried(Vec<Untried>),
}

/// What of a node only a command run there proves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Untried {
    /// Its kernel's version couldn't be read.
    Kernel,
    /// Whether Landlock is turned on there: `/sys/kernel/security/lsm` says, and no node does.
    Landlock,
    /// Whether its runtime lets the sandbox work: purlis's runners are tested on containerd.
    Runtime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageClass {
    pub name: String,
    pub default: bool,
}

/// One thing the person's sign-in may do or not, as the cluster answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Right {
    pub verb: String,
    pub group: String,
    pub resource: String,
    pub namespace: Option<String>,
    /// The one object it is asked of, where it isn't asked of every one.
    pub name: Option<String>,
    /// `Told(false)` where the cluster says no; [`Answer::NotAllowed`] where the person may not
    /// even ask it.
    pub answer: Answer<bool>,
}

/// Every right that was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rights(pub Vec<Right>);

/// One part of an install and each object it applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub id: PartId,
    pub objects: Vec<Object>,
}

/// **One object an install applies**: whether it is there, and what applying it would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub kind: String,
    pub name: String,
    pub namespace: Option<String>,
    pub there: Answer<Option<There>>,
    pub trial: Trial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    /// Who else than the install holds a field of it, status apart: a field somebody added is in
    /// no [`Trial::Changes`], since an apply leaves it.
    pub other_managers: Vec<String>,
}

/// **What the cluster answered to a dry run of applying an object.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trial {
    /// Applying it changes nothing.
    Same,
    /// It would change these: the object there was edited, or is another version's.
    Changes(Vec<Change>),
    /// The cluster takes it. It isn't there, or couldn't be read to compare.
    Takes,
    /// Not tried: the namespace it goes in isn't there yet.
    NotTried,
    /// The person's sign-in may not apply it, so it can't be compared either.
    NotAllowed,
    /// An admission webhook there takes no dry run, of it or of one applied with it, so the cluster
    /// refused to try: kubectl's words. Applying it may well pass, and whether it is the same isn't
    /// known.
    CantBeTried(String),
    /// The cluster answers, and refused it, or one applied with it: kubectl's words.
    Refused(String),
    NoAnswer(String),
}

/// How a controller's image is named, against the release purlis is tested on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageNamed {
    ByDigest,
    /// The release's tag alone, which a registry may move.
    ByTag,
    Another,
}

/// The operator that is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operator {
    pub found: Found,
    pub ready: bool,
    pub age: Age,
}

/// How old an operator is against this purlis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    Same,
    Older,
    Newer,
    /// It doesn't tell its version.
    Unknown,
}

/// **What stops a set-up, as far as the look can tell.** A question without an answer is none of
/// these, but for a cluster that answers nothing: it is unknown, in its own place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InTheWay {
    /// The cluster gave no answer, or not to this sign-in.
    NoAnswer(String),
    OldKubernetes(String),
    /// Every Linux node's kernel is older than the sandbox needs.
    OldKernels,
    /// It has no storage class, so no runner gets a volume.
    NoStorage,
    /// agent-sandbox is there, and isn't the release purlis is tested on: others may depend on it.
    AnotherUpstream,
    /// A namespace an install uses is there, and is somebody else's: whoever runs it can read what
    /// is put there, the signing key included.
    NotOurs {
        namespace: String,
        held_by: Vec<String>,
    },
    /// Something that is missing, and that the person's sign-in may not make.
    MissingRights(Vec<Right>),
    /// The cluster refused what this part applies.
    Refused {
        part: PartId,
        said: String,
    },
}

impl Rights {
    /// Whether the person may `verb` that, as the cluster answered.
    #[must_use]
    pub fn may(
        &self,
        verb: &str,
        group: &str,
        resource: &str,
        namespace: Option<&str>,
        name: Option<&str>,
    ) -> Answer<bool> {
        self.find(verb, group, resource, namespace, name)
            .map_or_else(
                || Answer::NoAnswer("it wasn't asked".to_owned()),
                |right| right.answer.clone(),
            )
    }

    fn find(
        &self,
        verb: &str,
        group: &str,
        resource: &str,
        namespace: Option<&str>,
        name: Option<&str>,
    ) -> Option<&Right> {
        self.0.iter().find(|right| {
            right.verb == verb
                && right.group == group
                && right.resource == resource
                && right.namespace.as_deref() == namespace
                && right.name.as_deref() == name
        })
    }

    fn ask(
        &mut self,
        verb: &str,
        group: &str,
        resource: &str,
        namespace: Option<&str>,
        name: Option<&str>,
    ) {
        if self.find(verb, group, resource, namespace, name).is_none() {
            self.0.push(Right {
                verb: verb.to_owned(),
                group: group.to_owned(),
                resource: resource.to_owned(),
                namespace: namespace.map(str::to_owned),
                name: name.map(str::to_owned),
                answer: Answer::NoAnswer("the cluster didn't answer it".to_owned()),
            });
        }
    }
}

impl Right {
    /// The question as Kubernetes takes it.
    fn asked(&self) -> Value {
        let mut of = json!({"verb": self.verb, "resource": self.resource});
        if !self.group.is_empty() {
            of["group"] = self.group.as_str().into();
        }
        if let Some(namespace) = &self.namespace {
            of["namespace"] = namespace.as_str().into();
        }
        if let Some(name) = &self.name {
            of["name"] = name.as_str().into();
        }
        of
    }
}

/// What a run printed, as the objects in it, and why it failed where it did: what it printed
/// before then still counts.
#[derive(Debug, Clone, Default)]
struct Printed {
    objects: Vec<Value>,
    failed: Option<String>,
    /// Whether it failed only as an admission webhook takes no dry run ([`takes_no_dry_run`]).
    no_dry_run: bool,
}

/// The cluster, as a look asks it.
struct Asking<'a> {
    on: &'a Kubectl,
    many: Kubectl,
}

impl Asking<'_> {
    /// A run about one thing.
    fn text(&self, args: &[&str]) -> Result<String, String> {
        ran(self.on, args, None).and_then(|(printed, failed)| match failed {
            Some(why) => Err(why),
            None => Ok(printed),
        })
    }

    /// A run about many things, as the objects it printed: one after another, or in a list.
    fn json(&self, args: &[&str], input: Option<&str>) -> Printed {
        let (printed, said) = match answered(&self.many, args, input) {
            Ok(answered) => answered,
            Err(why) => {
                return Printed {
                    failed: Some(why),
                    ..Printed::default()
                };
            }
        };
        let no_dry_run = said.as_deref().is_some_and(takes_no_dry_run);
        let mut failed = said.as_deref().map(crate::shown::short);
        let mut objects = Vec::new();
        for one in serde_json::Deserializer::from_str(&printed).into_iter::<Value>() {
            match one {
                Ok(mut one) => match one.get_mut("items").map(Value::take) {
                    Some(Value::Array(items)) => objects.extend(items),
                    _ => objects.push(one),
                },
                Err(_) => {
                    let why = || format!("kubectl {} did not answer JSON", args[0]);
                    failed.get_or_insert_with(why);
                    break;
                }
            }
        }
        Printed {
            objects,
            failed,
            no_dry_run,
        }
    }
}

/// What a run printed, and what it said where it failed, cut to be shown; else why there was no
/// run to speak of.
fn ran(
    on: &Kubectl,
    args: &[&str],
    input: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let (printed, said) = answered(on, args, input)?;
    Ok((printed, said.as_deref().map(crate::shown::short)))
}

/// [`ran`], with all a failed run said.
fn answered(
    on: &Kubectl,
    args: &[&str],
    input: Option<&str>,
) -> Result<(String, Option<String>), String> {
    let answer = on
        .answered(&on.args(args), input, MOST_PRINTED)
        .map_err(|why| crate::shown::short(&why.to_string()))?;
    let failed = (!answer.ok).then(|| {
        if answer.said.is_empty() {
            format!("kubectl {} failed, and didn't say why", args[0])
        } else {
            answer.said
        }
    });
    Ok((answer.printed, failed))
}

/// **Whether `said`, all a failed dry run said, is only that an admission webhook takes none**:
/// the API server then asks it nothing and refuses the dry run, which says nothing of the apply
/// itself. Every error must be that one, a line each, whole: a webhook's own refusal says
/// `denied the request` after its name, whatever words follow.
///
/// The words are as remembered of Kubernetes, and weren't checked against its source or a cluster.
/// Should they differ, it stays a refusal.
fn takes_no_dry_run(said: &str) -> bool {
    const WEBHOOK: &str = "admission webhook \"";
    let is = |line: &str| {
        let Some(said) = line.strip_prefix("Error from server (BadRequest): ") else {
            return false;
        };
        // kubectl may say first what it was doing: `error when creating "STDIN": `.
        said.split_once(WEBHOOK).is_some_and(|(before, named)| {
            (before.is_empty() || before.starts_with("error when "))
                && named
                    .split_once('"')
                    .is_some_and(|(_, after)| after.trim_end() == " does not support dry run")
        })
    };
    let mut errors = said
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with("Warning: "))
        .peekable();
    errors.peek().is_some() && errors.all(is)
}

fn listed_in(items: Vec<Value>) -> String {
    json!({"apiVersion": "v1", "kind": "List", "items": items}).to_string()
}

fn name_of(object: &Value) -> Option<&str> {
    object.pointer("/metadata/name").and_then(Value::as_str)
}

/// One object of a manifest this build carries.
#[derive(Debug, Clone)]
struct Shipped {
    part: PartId,
    version: String,
    kind: String,
    name: String,
    namespace: Option<String>,
    manifest: String,
}

/// How the API names each kind an install applies.
const RESOURCES: [(&str, &str); 10] = [
    ("Namespace", "namespaces"),
    ("CustomResourceDefinition", "customresourcedefinitions"),
    ("ClusterRole", "clusterroles"),
    ("ClusterRoleBinding", "clusterrolebindings"),
    ("ValidatingAdmissionPolicy", "validatingadmissionpolicies"),
    (
        "ValidatingAdmissionPolicyBinding",
        "validatingadmissionpolicybindings",
    ),
    ("Deployment", "deployments"),
    ("Service", "services"),
    ("ServiceAccount", "serviceaccounts"),
    ("NetworkPolicy", "networkpolicies"),
];

fn resource_of(kind: &str) -> &'static str {
    RESOURCES
        .iter()
        .find(|(one, _)| *one == kind)
        .map_or("", |(_, resource)| *resource)
}

impl Shipped {
    /// The object of `document`, by its own top lines: these are this build's own manifests, so
    /// each is written plainly.
    fn of(part: PartId, document: &str) -> Option<Shipped> {
        let top = |field: &str| {
            let said = |line: &str| Some(line.strip_prefix(field)?.trim().to_owned());
            document.lines().find_map(said)
        };
        let metadata = |field: &str| {
            document
                .lines()
                .skip_while(|line| *line != "metadata:")
                .skip(1)
                .take_while(|line| line.is_empty() || line.starts_with([' ', '#']))
                .find_map(|line| Some(line.strip_prefix(field)?.trim().to_owned()))
        };
        Some(Shipped {
            part,
            version: top("apiVersion: ")?,
            kind: top("kind: ")?,
            name: metadata("  name: ")?,
            namespace: metadata("  namespace: "),
            manifest: document.to_owned(),
        })
    }

    fn group(&self) -> &str {
        self.version.split_once('/').map_or("", |(group, _)| group)
    }

    fn may(&self, rights: &Rights, verb: &str) -> Answer<bool> {
        rights.may(
            verb,
            self.group(),
            resource_of(&self.kind),
            self.namespace.as_deref(),
            None,
        )
    }

    fn is(&self, object: &Value) -> bool {
        let said = |at: &str| object.pointer(at).and_then(Value::as_str);
        said("/kind") == Some(self.kind.as_str())
            && said("/metadata/name") == Some(self.name.as_str())
            && said("/metadata/namespace") == self.namespace.as_deref()
    }

    fn named(&self) -> Value {
        let mut metadata = json!({"name": self.name});
        if let Some(namespace) = &self.namespace {
            metadata["namespace"] = namespace.as_str().into();
        }
        json!({"apiVersion": self.version, "kind": self.kind, "metadata": metadata})
    }
}

/// The namespaces an install uses, agent-sandbox's then purlis's.
const USED: [&str; 2] = [doctor::AGENT_SANDBOX_CONTROLLER.0, SYSTEM_NAMESPACE];

/// The parts that are manifests.
const PARTS: [PartId; 3] = [PartId::Upstream, PartId::Definitions, PartId::Operator];

fn shipped(image: Option<&str>) -> Vec<Shipped> {
    PARTS
        .into_iter()
        .filter_map(|part| Some((part, install::manifest(part, image)?)))
        .flat_map(|(part, manifest)| {
            manifest
                .split("\n---\n")
                .filter_map(|document| Shipped::of(part, document))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// **Looks at the cluster `on` is pointed at** ([`super::cluster::Reaching::on`]). Every run only
/// reads, but for two that Kubernetes answers and stores nothing of: the questions of the
/// person's rights, and the dry run.
#[must_use]
pub fn read(on: &Kubectl, with: &With<'_>) -> Look {
    read_within(on, with, READ_WITHIN)
}

/// [`read`], all its runs together held to `all`: what is left once it is up has no answer.
fn read_within(on: &Kubectl, with: &With<'_>, all: Duration) -> Look {
    let on = on.clone().within(with.run).all_within(all);
    let many = on.clone().within(MANY_WITHIN.max(with.run));
    let asking = Asking { on: &on, many };
    let view = asking
        .text(&["config", "view", "--minify", "--output", "json"])
        .ok()
        .and_then(|view| serde_json::from_str::<Value>(&view).ok())
        .unwrap_or_default();
    let said = |at: &str| view.pointer(at).and_then(Value::as_str);
    let server = said("/clusters/0/cluster/server").map(crate::shown::short);
    let namespace = said("/contexts/0/context/namespace")
        .filter(|namespace| crate::clusterpool::is_label(namespace))
        .unwrap_or("default")
        .to_owned();
    let image = with.image.filter(|image| install::is_by_digest(image));
    let shipped = shipped(image);
    let version = kubernetes(&asking);
    let account = match &version {
        Answer::NoAnswer(why) => Answer::NoAnswer(why.clone()),
        _ => on.whoami().map_or_else(
            |why| Answer::NoAnswer(crate::shown::short(&why.to_string())),
            Answer::Told,
        ),
    };
    if let Answer::NoAnswer(why) = &account {
        return unanswered(server, namespace, version, why, &shipped);
    }
    let kept = leftovers::Kept::read(with.config);
    let rights = rights(&asking, &shipped, &namespace, kept.as_ref().ok());
    let (cluster, live) = there(&asking, &rights, &shipped);
    let trials = trials(&asking, &rights, &shipped, &live, image.is_some());
    let signing_key = signing_key(&asking, &rights);
    let (nodes, storage) = nodes_and_storage(&asking, &rights);
    let defined = DEFINITIONS.map(|name| {
        let at = shipped.iter().position(|one| one.name == name)?;
        live[at].told().map(Option::is_some)
    });
    let leftovers = match (&cluster, kept) {
        (_, Err(why)) => Answer::NoAnswer(crate::shown::short(&why)),
        (Answer::Told(uid), Ok(kept)) => Answer::Told(leftovers::read(
            &asking,
            &rights,
            with.desktop,
            kept,
            uid,
            defined,
        )),
        (Answer::NotAllowed, _) => Answer::NotAllowed,
        (Answer::NoAnswer(why), _) => Answer::NoAnswer(why.clone()),
    };
    let deployment = |name: &str| {
        shipped
            .iter()
            .position(|one| one.kind == "Deployment" && one.name == name)
            .map_or_else(
                || Answer::NoAnswer("this build carries none".to_owned()),
                |at| live[at].clone(),
            )
    };
    let upstream = deployment(doctor::AGENT_SANDBOX_CONTROLLER.1)
        .map(|there| there.map(|there| image_named(&there)));
    let operator = match deployment(OPERATOR_DEPLOYMENT) {
        Answer::Told(Some(there)) => Found::of(&there).map_or_else(
            || Answer::NoAnswer("its Deployment has no container purlis can read".to_owned()),
            |found| Answer::Told(Some(operator(found, &there, image))),
        ),
        other => other.map(|_| None),
    };
    // What an install puts in each namespace: agent-sandbox as this release has it, and the
    // signing key or the operator.
    let its_release = upstream
        .clone()
        .map(|named| named.is_some_and(|named| named != ImageNamed::Another));
    let its_operator = deployment(OPERATOR_DEPLOYMENT)
        .map(|there| there.is_some_and(|there| namespaces::is_the_operator(&there)));
    let holds = [
        its_release,
        namespaces::either(signing_key.clone(), its_operator),
    ];
    let namespaces = USED
        .into_iter()
        .zip(holds)
        .filter_map(|(name, holds)| {
            let is = |one: &Shipped| one.kind == "Namespace" && one.name == name;
            let there = live[shipped.iter().position(is)?].clone();
            Some(Used {
                name: name.to_owned(),
                whose: there.map(|there| there.map(|there| namespaces::whose(&there, &holds))),
            })
        })
        .collect();
    let there = live.into_iter().map(|live| {
        live.map(|live| {
            live.map(|live| There {
                other_managers: compare::other_managers(&live),
            })
        })
    });
    let parts = parts(&shipped, there.zip(trials).collect());
    Look {
        server,
        namespace,
        cluster,
        account,
        version,
        nodes,
        storage,
        rights,
        parts,
        namespaces,
        signing_key,
        upstream,
        operator,
        leftovers,
    }
}

fn parts(shipped: &[Shipped], found: Vec<(Answer<Option<There>>, Trial)>) -> Vec<Part> {
    let mut parts = PARTS.map(|id| Part {
        id,
        objects: Vec::new(),
    });
    for (one, (there, trial)) in shipped.iter().zip(found) {
        if let Some(part) = parts.iter_mut().find(|part| part.id == one.part) {
            part.objects.push(Object {
                kind: one.kind.clone(),
                name: one.name.clone(),
                namespace: one.namespace.clone(),
                there,
                trial,
            });
        }
    }
    parts.into()
}

/// The look at a cluster that answered nothing, or not to this sign-in: nothing more is asked.
fn unanswered(
    server: Option<String>,
    namespace: String,
    version: Answer<Kubernetes>,
    why: &str,
    shipped: &[Shipped],
) -> Look {
    let why = || why.to_owned();
    let found = shipped
        .iter()
        .map(|_| (Answer::NoAnswer(why()), Trial::NoAnswer(why())))
        .collect();
    Look {
        server,
        namespace,
        version,
        cluster: Answer::NoAnswer(why()),
        account: Answer::NoAnswer(why()),
        nodes: Answer::NoAnswer(why()),
        storage: Answer::NoAnswer(why()),
        rights: Rights::default(),
        parts: parts(shipped, found),
        namespaces: USED
            .map(|name| Used {
                name: name.to_owned(),
                whose: Answer::NoAnswer(why()),
            })
            .into(),
        signing_key: Answer::NoAnswer(why()),
        upstream: Answer::NoAnswer(why()),
        operator: Answer::NoAnswer(why()),
        leftovers: Answer::NoAnswer(why()),
    }
}

fn kubernetes(asking: &Asking<'_>) -> Answer<Kubernetes> {
    let (printed, failed) = match ran(asking.on, &["version", "--output", "json"], None) {
        Ok(answered) => answered,
        Err(why) => return Answer::NoAnswer(why),
    };
    let json: Value = serde_json::from_str(&printed).unwrap_or_default();
    let said = |field: &str| {
        json.pointer(&format!("/serverVersion/{field}"))
            .and_then(Value::as_str)
    };
    let Some(version) = said("gitVersion") else {
        return Answer::NoAnswer(
            failed.unwrap_or_else(|| "kubectl version named no server version".to_owned()),
        );
    };
    let number = |field: &str| {
        let digits = said(field)?.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse::<u32>().ok()
    };
    Answer::Told(Kubernetes {
        version: crate::shown::short(version),
        supported: number("major")
            .zip(number("minor"))
            .map(|has| has >= doctor::MINIMUM),
    })
}

/// Asks every right in one run: what an install needs, what this look reads, and what a pool and
/// a runner on it need.
fn rights(
    asking: &Asking<'_>,
    shipped: &[Shipped],
    namespace: &str,
    kept: Option<&leftovers::Kept>,
) -> Rights {
    let mut rights = Rights::default();
    for one in shipped {
        for verb in ["get", "create", "patch"] {
            let within = one.namespace.as_deref();
            rights.ask(verb, one.group(), resource_of(&one.kind), within, None);
        }
    }
    for (verb, group, resource) in doctor::ROLE_RIGHTS {
        rights.ask(verb, group, resource, None, None);
    }
    let system = Some(SYSTEM_NAMESPACE);
    rights.ask("get", "", "secrets", system, Some(SIGNING_KEY_SECRET));
    rights.ask("create", "", "secrets", system, None);
    for within in [doctor::AGENT_SANDBOX_CONTROLLER.0, SYSTEM_NAMESPACE] {
        rights.ask("list", "", "pods", Some(within), None);
        rights.ask("list", "", "events", Some(within), None);
    }
    rights.ask("list", "", "nodes", None, None);
    rights.ask("list", "storage.k8s.io", "storageclasses", None, None);
    for verb in ["create", "get", "use", "list"] {
        rights.ask(verb, leftovers::GROUP, "pools", None, None);
    }
    rights.ask("list", leftovers::GROUP, "claims", None, None);
    for verb in ["create", "get", "patch", "delete"] {
        rights.ask(verb, leftovers::GROUP, "claims", Some(namespace), None);
    }
    for (resource, within, name) in kept.map(leftovers::Kept::named).unwrap_or_default() {
        rights.ask("get", leftovers::GROUP, resource, within, Some(name));
    }
    let questions = rights
        .0
        .iter()
        .map(|right| {
            json!({
                "apiVersion": "authorization.k8s.io/v1",
                "kind": "SelfSubjectAccessReview",
                "spec": {"resourceAttributes": right.asked()},
            })
        })
        .collect();
    let answered = asking.json(
        &["create", "-f", "-", "--output", "json"],
        Some(&listed_in(questions)),
    );
    // The API server's own word for a request it refuses, as kubectl passes it on.
    let may_not_ask = answered
        .failed
        .as_deref()
        .is_some_and(|why| why.contains("(Forbidden)"));
    for right in &mut rights.0 {
        // By the question each answer repeats, so none is taken for another's.
        let asked = right.asked();
        let status = answered
            .objects
            .iter()
            .find(|one| one.pointer("/spec/resourceAttributes") == Some(&asked))
            .and_then(|one| one.get("status"));
        right.answer = match status {
            Some(status) if status.get("allowed") == Some(&Value::Bool(true)) => Answer::Told(true),
            // A no that comes with a failure to decide is no answer.
            Some(status) => status
                .get("evaluationError")
                .and_then(Value::as_str)
                .filter(|why| !why.is_empty())
                .map_or(Answer::Told(false), |why| {
                    Answer::NoAnswer(crate::shown::short(why))
                }),
            // Asking is a right of its own, which a cluster may keep from a sign-in.
            None if may_not_ask => Answer::NotAllowed,
            None => Answer::NoAnswer(
                answered
                    .failed
                    .clone()
                    .unwrap_or_else(|| "the cluster didn't answer it".to_owned()),
            ),
        };
    }
    rights
}

/// Which cluster it is, and each shipped object as it stands there, in one run.
fn there(
    asking: &Asking<'_>,
    rights: &Rights,
    shipped: &[Shipped],
) -> (Answer<String>, Vec<Answer<Option<Value>>>) {
    let readable = |one: &Shipped| one.may(rights, "get") != Answer::Told(false);
    let namespaces = rights.may("get", "", "namespaces", None, None) != Answer::Told(false);
    let mut named: Vec<Value> = shipped
        .iter()
        .filter(|one| readable(one))
        .map(Shipped::named)
        .collect();
    if namespaces {
        named.push(json!({
            "apiVersion": "v1", "kind": "Namespace", "metadata": {"name": "kube-system"}
        }));
    }
    let printed = if named.is_empty() {
        Printed::default()
    } else {
        asking.json(
            &[
                "get",
                "-f",
                "-",
                "--ignore-not-found",
                "--show-managed-fields",
                "--output",
                "json",
            ],
            Some(&listed_in(named)),
        )
    };
    let uid = printed
        .objects
        .iter()
        .find(|one| {
            one.get("kind").and_then(Value::as_str) == Some("Namespace")
                && name_of(one) == Some("kube-system")
        })
        .and_then(|one| one.pointer("/metadata/uid"))
        .and_then(Value::as_str)
        .filter(|uid| crate::clusterpool::is_uid(uid));
    let cluster = match (uid, &printed.failed) {
        (Some(uid), _) => Answer::Told(uid.to_owned()),
        (None, _) if !namespaces => Answer::NotAllowed,
        (None, Some(why)) => Answer::NoAnswer(why.clone()),
        (None, None) => Answer::NoAnswer("the cluster did not say which cluster it is".to_owned()),
    };
    let live = shipped
        .iter()
        .map(|one| {
            let found = printed.objects.iter().find(|object| one.is(object));
            match (found, &printed.failed) {
                (Some(found), _) => Answer::Told(Some(found.clone())),
                _ if !readable(one) => Answer::NotAllowed,
                (None, Some(why)) => Answer::NoAnswer(why.clone()),
                (None, None) => Answer::Told(None),
            }
        })
        .collect();
    (cluster, live)
}

/// The operator's image, as a change names it.
const OPERATOR_IMAGE: &str = "spec.template.spec.containers[operator].image";

/// **Has the cluster try every shipped object**, storing none, and compares each answer with what
/// is there. One run for all; where it is refused, one for each part, so a refusal of one part
/// says nothing of another.
fn trials(
    asking: &Asking<'_>,
    rights: &Rights,
    shipped: &[Shipped],
    live: &[Answer<Option<Value>>],
    image: bool,
) -> Vec<Trial> {
    let no_namespace: BTreeSet<&str> = shipped
        .iter()
        .zip(live)
        .filter(|(one, live)| one.kind == "Namespace" && **live == Answer::Told(None))
        .map(|(one, _)| one.name.as_str())
        .collect();
    let untried: Vec<Option<Trial>> = shipped
        .iter()
        .zip(live)
        .map(|(one, live)| {
            // An apply patches what is there, and what it makes it must be allowed to create too.
            let may_not = one.may(rights, "patch") == Answer::Told(false)
                || (*live == Answer::Told(None)
                    && one.may(rights, "create") == Answer::Told(false));
            let within = one.namespace.as_deref();
            if may_not {
                Some(Trial::NotAllowed)
            } else if within.is_some_and(|within| no_namespace.contains(within)) {
                Some(Trial::NotTried)
            } else {
                None
            }
        })
        .collect();
    let tried = |of: &[PartId]| -> Printed {
        let manifest: Vec<&str> = shipped
            .iter()
            .zip(&untried)
            .filter(|(one, untried)| untried.is_none() && of.contains(&one.part))
            .map(|(one, _)| one.manifest.as_str())
            .collect();
        if manifest.is_empty() {
            return Printed::default();
        }
        // `--force-conflicts`, so a field someone else holds is compared, not refused: a dry run
        // stores nothing, so nothing is taken from them.
        asking.json(
            &[
                "apply",
                "--server-side",
                "--dry-run=server",
                "--force-conflicts",
                "-f",
                "-",
                "--output",
                "json",
            ],
            Some(&manifest.join("\n---\n")),
        )
    };
    let mut answers = vec![(PARTS.to_vec(), tried(&PARTS))];
    if answers[0].1.failed.is_some() && !asking.on.ran_out() {
        answers = PARTS.map(|part| (vec![part], tried(&[part]))).to_vec();
    }
    // Whether the cluster still answers tells a refusal from a link that went away.
    let still_answers = answers.iter().any(|(_, printed)| printed.failed.is_some())
        && !asking.on.ran_out()
        && asking.on.whoami().is_ok();
    shipped
        .iter()
        .zip(live)
        .zip(untried)
        .map(|((one, live), untried)| {
            if let Some(untried) = untried {
                return untried;
            }
            let printed = answers
                .iter()
                .find(|(parts, _)| parts.contains(&one.part))
                .map(|(_, printed)| printed);
            let made =
                printed.and_then(|printed| printed.objects.iter().find(|object| one.is(object)));
            let failed = printed.and_then(|printed| printed.failed.clone());
            let no_dry_run = printed.is_some_and(|printed| printed.no_dry_run);
            match (made, failed, live) {
                (Some(made), _, Answer::Told(Some(live))) => {
                    let mut changes = compare::changes(live, made);
                    if !image && one.kind == "Deployment" && one.name == OPERATOR_DEPLOYMENT {
                        // This build's manifest names no image then, so there is none to compare.
                        changes.retain(|change| change.field != OPERATOR_IMAGE);
                    }
                    if changes.is_empty() {
                        Trial::Same
                    } else {
                        Trial::Changes(changes)
                    }
                }
                (Some(_), _, _) => Trial::Takes,
                (None, Some(why), _) if no_dry_run => Trial::CantBeTried(why),
                (None, Some(why), _) if still_answers => Trial::Refused(why),
                (None, Some(why), _) => Trial::NoAnswer(why),
                (None, None, _) => {
                    Trial::NoAnswer("kubectl didn't say what the cluster answered".to_owned())
                }
            }
        })
        .collect()
}

/// Whether the signing key's Secret is there, by its table row alone: the API server never puts
/// what a Secret holds in one.
fn signing_key(asking: &Asking<'_>, rights: &Rights) -> Answer<bool> {
    let may = rights.may(
        "get",
        "",
        "secrets",
        Some(SYSTEM_NAMESPACE),
        Some(SIGNING_KEY_SECRET),
    );
    if may == Answer::Told(false) {
        return Answer::NotAllowed;
    }
    asking
        .text(&[
            "get",
            "secrets",
            SIGNING_KEY_SECRET,
            "--namespace",
            SYSTEM_NAMESPACE,
            "--ignore-not-found",
            "--no-headers",
        ])
        .map_or_else(Answer::NoAnswer, |row| Answer::Told(!row.trim().is_empty()))
}

/// What kubectl prints of each node and storage class, a line each. Not the whole of a node,
/// which lists every image it holds.
const EACH: &str = "jsonpath={range .items[*]}{.kind}{\"\\t\"}{.metadata.name}{\"\\t\"}\
     {.status.nodeInfo.operatingSystem}{\"\\t\"}{.status.nodeInfo.architecture}{\"\\t\"}\
     {.status.nodeInfo.kernelVersion}{\"\\t\"}{.status.nodeInfo.containerRuntimeVersion}{\"\\t\"}\
     {.metadata.annotations.storageclass\\.kubernetes\\.io/is-default-class}{\"\\n\"}{end}";

fn nodes_and_storage(
    asking: &Asking<'_>,
    rights: &Rights,
) -> (Answer<Vec<Node>>, Answer<Vec<StorageClass>>) {
    let may = |group: &str, resource: &str| {
        rights.may("list", group, resource, None, None) != Answer::Told(false)
    };
    let (nodes, storage) = (may("", "nodes"), may("storage.k8s.io", "storageclasses"));
    let kinds: Vec<&str> = [
        nodes.then_some("nodes"),
        storage.then_some("storageclasses.storage.k8s.io"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if kinds.is_empty() {
        return (Answer::NotAllowed, Answer::NotAllowed);
    }
    let printed = asking.text(&["get", &kinds.join(","), "--output", EACH]);
    let shown = |said: &str| crate::shown::one_line(said, 100);
    let of = |kind: &str| -> Answer<Vec<Vec<String>>> {
        match &printed {
            Err(why) => Answer::NoAnswer(why.clone()),
            Ok(printed) => Answer::Told(
                printed
                    .lines()
                    .map(|line| line.split('\t').map(shown).collect::<Vec<_>>())
                    .filter(|fields| fields.len() == 7 && fields[0] == kind)
                    .collect(),
            ),
        }
    };
    let nodes = if nodes {
        of("Node").map(|nodes| nodes.into_iter().filter_map(node).collect())
    } else {
        Answer::NotAllowed
    };
    let storage = if storage {
        of("StorageClass").map(|classes| {
            classes
                .into_iter()
                .map(|fields| StorageClass {
                    default: fields[6] == "true",
                    name: fields[1].clone(),
                })
                .collect()
        })
    } else {
        Answer::NotAllowed
    };
    (nodes, storage)
}

fn node(fields: Vec<String>) -> Option<Node> {
    let [_, name, system, arch, kernel, runtime, _] = <[String; 7]>::try_from(fields).ok()?;
    let judged = doctor::Kernels::of(Ok(vec![doctor::Node {
        name: name.clone(),
        system: system.clone(),
        kernel: kernel.clone(),
    }]));
    let holds = match judged {
        _ if !system.is_empty() && system != "linux" => Holds::NotLinux,
        doctor::Kernels::AllOlder(_) | doctor::Kernels::SomeOlder(_) => Holds::TooOld,
        read => {
            let kernel = matches!(read, doctor::Kernels::NotChecked(_)).then_some(Untried::Kernel);
            let runtime = (!runtime.starts_with("containerd://")).then_some(Untried::Runtime);
            let untried = [kernel, Some(Untried::Landlock), runtime];
            Holds::NotKnownUntilTried(untried.into_iter().flatten().collect())
        }
    };
    Some(Node {
        name,
        system,
        arch,
        kernel,
        runtime,
        holds,
    })
}

/// How agent-sandbox's controller `there` names its image.
fn image_named(there: &Value) -> ImageNamed {
    let controller = there
        .pointer("/spec/template/spec/containers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|one| {
            one.get("name").and_then(Value::as_str) == Some(doctor::AGENT_SANDBOX_CONTROLLER.1)
        })
        .and_then(|one| one.get("image"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let by_tag = format!("{}:{}", install::SANDBOX_CONTROLLER, doctor::VERSION);
    match controller.split_once('@') {
        Some((_, digest)) if digest == doctor::CONTROLLER_DIGEST => ImageNamed::ByDigest,
        None if controller == by_tag => ImageNamed::ByTag,
        _ => ImageNamed::Another,
    }
}

fn operator(found: Found, there: &Value, image: Option<&str>) -> Operator {
    let digest = |image: &str| Some(image.split_once('@')?.1.to_owned());
    let this = image
        .and_then(digest)
        .is_some_and(|this| digest(&found.image) == Some(this));
    let ours = crate::adopt::release_version();
    // An image set by hand since isn't what the version beside it says.
    let version = found.version.as_deref().filter(|_| !found.set_by_hand);
    let age = match version {
        _ if this => Age::Same,
        Some(theirs) if crate::runnerimage::behind(theirs, ours) => Age::Older,
        Some(theirs) if crate::runnerimage::behind(ours, theirs) => Age::Newer,
        Some(theirs) if theirs == ours => Age::Same,
        _ => Age::Unknown,
    };
    let ready = there
        .pointer("/status/readyReplicas")
        .and_then(Value::as_i64)
        .is_some_and(|ready| ready > 0);
    Operator { found, ready, age }
}

impl Look {
    /// **What stands in the way of a set-up** on this cluster.
    #[must_use]
    pub fn in_the_way(&self) -> Vec<InTheWay> {
        if let Answer::NoAnswer(why) = &self.account {
            return vec![InTheWay::NoAnswer(why.clone())];
        }
        let mut found = Vec::new();
        if let Some(Kubernetes {
            version,
            supported: Some(false),
        }) = self.version.told()
        {
            found.push(InTheWay::OldKubernetes(version.clone()));
        }
        // A cluster with no node now may add one once it is asked for: only nodes that are there
        // and can't hold a runner stand in the way.
        let linux: Vec<&Node> = self
            .nodes
            .told()
            .into_iter()
            .flatten()
            .filter(|node| node.holds != Holds::NotLinux)
            .collect();
        if !linux.is_empty() && linux.iter().all(|node| node.holds == Holds::TooOld) {
            found.push(InTheWay::OldKernels);
        }
        if self.storage.told().is_some_and(Vec::is_empty) {
            found.push(InTheWay::NoStorage);
        }
        if self.another_upstream() {
            found.push(InTheWay::AnotherUpstream);
        }
        found.extend(
            self.namespaces
                .iter()
                .filter_map(|used| match used.whose.told() {
                    Some(Some(Whose::NotOurs { held_by })) => Some(InTheWay::NotOurs {
                        namespace: used.name.clone(),
                        held_by: held_by.clone(),
                    }),
                    _ => None,
                }),
        );
        let missing = self.rights_missing();
        if !missing.is_empty() {
            found.push(InTheWay::MissingRights(missing));
        }
        for part in &self.parts {
            let said = part.objects.iter().find_map(|object| match &object.trial {
                Trial::Refused(said) => Some(said.clone()),
                _ => None,
            });
            found.extend(said.map(|said| InTheWay::Refused {
                part: part.id,
                said,
            }));
        }
        found
    }

    /// Whether agent-sandbox is there as another release than purlis's, or changed. Its
    /// controller named by the release's tag alone is the same release.
    fn another_upstream(&self) -> bool {
        let Some(Some(named)) = self.upstream.told() else {
            return false;
        };
        let its_image = format!(
            "spec.template.spec.containers[{}].image",
            doctor::AGENT_SANDBOX_CONTROLLER.1
        );
        *named == ImageNamed::Another
            || self
                .parts
                .iter()
                .filter(|part| part.id == PartId::Upstream)
                .flat_map(|part| &part.objects)
                .any(|object| match &object.trial {
                    Trial::Changes(changes) => {
                        changes.iter().any(|change| change.field != its_image)
                    }
                    _ => false,
                })
    }

    /// The rights the person hasn't, of those it takes to make what is missing here, and a runner
    /// of their own.
    fn rights_missing(&self) -> Vec<Right> {
        let absent: Vec<&Object> = self
            .parts
            .iter()
            .flat_map(|part| &part.objects)
            .filter(|object| object.there == Answer::Told(None))
            .collect();
        let needed = |right: &Right| {
            let verb = right.verb.as_str();
            let within = right.namespace.as_deref();
            match (right.group.as_str(), right.resource.as_str()) {
                (leftovers::GROUP, "claims") => {
                    ["create", "get"].contains(&verb) && within == Some(self.namespace.as_str())
                }
                ("", "secrets") => verb == "create" && self.signing_key == Answer::Told(false),
                (_, resource) => {
                    ["create", "patch"].contains(&verb)
                        && absent.iter().any(|object| {
                            resource_of(&object.kind) == resource
                                && object.namespace == right.namespace
                        })
                }
            }
        };
        self.rights
            .0
            .iter()
            .filter(|right| {
                right.name.is_none() && right.answer == Answer::Told(false) && needed(right)
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests;
