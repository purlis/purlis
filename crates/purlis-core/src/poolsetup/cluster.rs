// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Pool setup on a cluster** (#4492, #4493): what Where, Check the cluster and Install find, read
//! through the person's own `kubectl`, on the context they chose, with their own credentials.
//!
//! - **Nothing of a credential is kept**: the choices hold a context's name, and every read asks
//!   kubectl, which reads the person's kubeconfig as it is now ([`Kubectl::contexts`] reads
//!   `kubectl config view`, which leaves every credential out).
//! - **Doctor's checks are the operator's own** ([`purlis_cluster_doctor`]), asked here through
//!   kubectl ([`Asked`]), so Check the cluster and `purlis-cluster-operator doctor` say the same
//!   of the same cluster. A cluster that lacks something the install doesn't apply stops there.
//! - **An operator already installed is passed through**: Check the cluster and Install read
//!   done, with what was found, and doctor isn't asked (a teammate may not hold its rights).
//! - **The signing key is only looked for**, never read: its Secret is asked after through
//!   kubectl's table, which the API server fills with its name and how many keys it holds, and
//!   never with what they are.

use purlis_cluster_doctor::{self as doctor, Cluster, Controller, Unanswered, Version};

use crate::clusterpool::Kubectl;

pub mod nodes;

/// The namespace the operator is installed in, as the install makes it.
pub const SYSTEM_NAMESPACE: &str = "purlis-system";

/// The operator's deployment there.
pub const OPERATOR_DEPLOYMENT: &str = "purlis-cluster-operator";

/// The Secret holding the key the operator signs runners' link keys with (#2239).
pub const SIGNING_KEY_SECRET: &str = "purlis-cluster-operator-signing-key";

/// purlis's own definitions, which the install's definitions step applies.
pub const DEFINITIONS: [&str; 2] = ["pools.runners.purlis.dev", "claims.runners.purlis.dev"];

/// How long one kubectl run of a cluster's setup may take (#11087): a call to a cluster far away
/// takes a second or more.
pub const RUN_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

/// How long one may take where the context signs in with a program: each run starts it, and it may
/// send the person to a browser.
pub const SIGNING_IN_WITHIN: std::time::Duration = std::time::Duration::from_secs(30);

/// How long one read of a cluster's setup may take, all its kubectl runs together: doctor alone
/// asks about 26 questions, one after another, each with its own sign-in, so a cluster that takes
/// nine seconds to answer each is still read whole. One that is gone ends at its first run.
pub const READ_WITHIN: std::time::Duration = std::time::Duration::from_secs(240);

/// How the operator's deployment stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operator {
    Absent,
    /// It is there, and no replica is ready yet.
    Starting,
    /// A replica is ready, running `image`.
    Running {
        image: String,
    },
}

/// **What the cluster holds of the install**, part by part (#4493).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub definitions: bool,
    pub key: bool,
    pub operator: Operator,
    /// The operator that is there, running or not: its image, and what installed it.
    pub found: Option<super::install::operator::Found>,
    /// How many Claims there are, and how many people made them, where they could be counted:
    /// what an uninstall would end.
    pub claims: Option<(usize, usize)>,
    /// How many seconds from the read until purlis's policy on Claims is in force
    /// ([`in_force_in`]), where it and its binding are there; `Some(0)` once it is.
    pub claims_in_force_in: Option<u64>,
}

/// purlis's policy on Claims, and its binding, as `operator/deploy/policy.yaml` names them.
pub const CLAIMS_POLICY: &str = "purlis-claims-use-their-pool";

/// **How long after the later of the policy on Claims and its binding a Claim may be made**: the
/// operator refuses for good a Claim made within its settle time of them, 30 seconds
/// (`operator/src/admission.rs`, #3854), by the cluster's clock. Five more, for this machine's
/// clock running behind it.
pub const CLAIMS_SETTLE: u64 = 35;

/// **How many seconds from `now` until a Claim may be made** under the policy on Claims made at
/// `policy` and bound at `binding` (each RFC 3339, as the cluster stamps them): [`CLAIMS_SETTLE`]
/// after the later of the two. `None` where either can't be read as a time.
#[must_use]
pub fn in_force_in(policy: &str, binding: &str, now: jiff::Timestamp) -> Option<u64> {
    let at = |text: &str| str::parse::<jiff::Timestamp>(text.trim()).ok();
    let later = at(policy)?.max(at(binding)?);
    let from = later + jiff::SignedDuration::from_secs(i64::try_from(CLAIMS_SETTLE).ok()?);
    Some(u64::try_from(from.duration_since(now).as_secs()).unwrap_or(0))
}

/// A cluster as Pool setup reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClusterFacts {
    /// Why there is no kubectl to ask, where there is none.
    pub no_kubectl: Option<String>,
    /// The kubeconfig's contexts, and the one it is on.
    pub contexts: Vec<String>,
    pub current: Option<String>,
    /// Why the contexts couldn't be read, where they couldn't.
    pub unread: Option<String>,
    /// The context chosen on Where, while the kubeconfig still has it.
    pub chosen: Option<String>,
    /// What doctor found on the chosen context, where it was asked.
    pub doctor: Option<doctor::Report>,
    /// **How long doctor's reads took together** (#7191): the cluster's doctor answers as one
    /// report, so its first line, the cluster it asked, carries this.
    pub doctor_took: Option<std::time::Duration>,
    /// What the chosen context's cluster holds of the install, where it was read.
    pub installed: Option<Result<Installed, String>>,
    /// Whether the cluster's nodes run a kernel a runner's chats start on, where a pool can be
    /// added now: until then doctor says it.
    pub kernels: Option<doctor::Kernels>,
    /// The cluster's Pools, by name, where its operator runs and they could be listed (#4494).
    pub pools: Option<Vec<String>>,
    /// **Whether the person joins their team's install** (#4495): purlis's definitions are served
    /// on the chosen context's cluster, and their sign-in may not read the install itself. Then
    /// nothing of the install is read or offered, and doctor isn't asked: those are an admin's.
    pub joining: bool,
    /// The kubeconfig file the contexts were read from, as a path ([`kubeconfig_shown`]).
    pub kubeconfig: Option<String>,
    /// The credential plugin the chosen context signs in with, and where it is (#7192).
    pub plugin: Option<PluginFacts>,
    /// Why nothing was asked of the chosen context's cluster ([`Reaching::on`]), where it wasn't.
    pub held_back: Option<String>,
    /// The program the chosen context signs in with, where nothing was asked of its cluster
    /// because the person hasn't said yes to it ([`super::signin`]).
    pub asks: Option<super::signin::Question>,
    /// Why the chosen context's sign-in is never run, whatever the person says.
    pub never: Option<super::plugin::Unusable>,
    /// Whether the chosen context's cluster didn't answer in time (#11087), so what it holds and
    /// lacks isn't known.
    pub no_answer: bool,
    /// The kubectl used, where one found before it isn't, and why for each (#11088).
    pub kubectl_used: Option<(String, Vec<String>)>,
}

/// **A chosen context's credential plugin** (#7192): its command, the names of the variables its
/// `exec` hands it, and the folder it was found in, where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFacts {
    pub command: String,
    pub env: Vec<String>,
    pub found: Option<std::path::PathBuf>,
}

/// **What this machine keeps of a cluster pool** (#4494): where it reaches its cluster, and the
/// person's own mark. Nothing of a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptHere {
    pub context: String,
    /// The cluster's Pool it claims its runner of.
    pub pool: String,
    /// The person's mark that it is their own (#4071).
    pub owned: bool,
    /// Whether the cluster's Pool mints the agent's GitHub App tokens there (#4204).
    pub mints: bool,
    /// The cluster operator key pinned here, spelled `ed25519:<64 hex>`: no secret, and what a
    /// teammate checks theirs against as they join (#4495).
    pub pinned: String,
    /// How that pin stands against what the Pool names now (#4495).
    pub now: crate::pools::PinNow,
}

impl ClusterFacts {
    /// The context purlis recommends: the kubeconfig's current one, else its only one.
    #[must_use]
    pub fn recommended(&self) -> Option<&str> {
        self.current
            .as_deref()
            .filter(|current| self.contexts.iter().any(|one| one == current))
            .or(match self.contexts.as_slice() {
                [only] => Some(only.as_str()),
                _ => None,
            })
    }

    /// Whether the operator is installed and running on the chosen context's cluster.
    #[must_use]
    pub fn operator_runs(&self) -> bool {
        matches!(
            &self.installed,
            Some(Ok(Installed {
                operator: Operator::Running { .. },
                ..
            }))
        )
    }

    /// Whether the pinned upstream release is installed, as doctor found it.
    #[must_use]
    pub fn upstream_installed(&self) -> bool {
        self.operator_runs()
            || self
                .doctor
                .as_ref()
                .is_some_and(|report| report.findings.iter().all(|finding| !finding.install))
    }
}

/// **Doctor's questions, asked through kubectl** with the person's own credentials. Every one
/// only reads; `auth can-i` is the question the operator's own doctor asks
/// (`SelfSubjectAccessReview`), which the API server keeps nothing of. A read that fails is
/// asked about again with `auth can-i`, so a refusal is told from a failure by the cluster's
/// answer and not by kubectl's words.
pub struct Asked<'a> {
    pub kubectl: &'a Kubectl,
    pub context: &'a str,
    /// The API server the context names, where kubectl said, as doctor names the cluster it asked.
    pub server: Option<String>,
}

impl Asked<'_> {
    fn failed(
        &self,
        verb: &str,
        resource: &str,
        namespace: Option<&str>,
        said: String,
    ) -> Unanswered {
        let mut args = vec!["auth", "can-i", verb, resource];
        if let Some(namespace) = namespace {
            args.extend(["--namespace", namespace]);
        }
        match self.kubectl.asked(&args, None) {
            Ok(answer) if !answer.ok && answer.printed.trim() == "no" => Unanswered::Forbidden,
            _ => Unanswered::Failed(crate::shown::short(&said)),
        }
    }

    /// One object, or `None` where there is none (`--ignore-not-found` prints nothing).
    fn object(
        &self,
        resource: &str,
        name: &str,
        namespace: Option<&str>,
    ) -> Result<Option<serde_json::Value>, Unanswered> {
        let mut args = vec![
            "get",
            resource,
            name,
            "--ignore-not-found",
            "--output",
            "json",
        ];
        if let Some(namespace) = namespace {
            args.extend(["--namespace", namespace]);
        }
        let answer = self
            .kubectl
            .asked(&args, None)
            .map_err(|why| Unanswered::Failed(crate::shown::short(&why.to_string())))?;
        if !answer.ok {
            return Err(self.failed("get", resource, namespace, answer.said));
        }
        if answer.printed.trim().is_empty() {
            return Ok(None);
        }
        serde_json::from_str(&answer.printed)
            .map(Some)
            .map_err(|_| Unanswered::Failed(format!("kubectl get {resource} did not answer JSON")))
    }
}

impl Cluster for Asked<'_> {
    fn asked(&self) -> String {
        match &self.server {
            Some(server) => format!("context {}, API server {server}", self.context),
            None => format!("context {}", self.context),
        }
    }

    async fn version(&self) -> Result<Version, Unanswered> {
        let answer = self
            .kubectl
            .asked(&["version", "--output", "json"], None)
            .map_err(|why| Unanswered::Failed(crate::shown::short(&why.to_string())))?;
        let json: Option<serde_json::Value> = serde_json::from_str(&answer.printed).ok();
        let server = json.as_ref().and_then(|json| json.get("serverVersion"));
        let Some(server) = server else {
            return Err(Unanswered::Failed(crate::shown::short(
                if answer.said.is_empty() {
                    "kubectl version named no server version"
                } else {
                    &answer.said
                },
            )));
        };
        let field = |name: &str| {
            server
                .get(name)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(Version {
            major: field("major"),
            minor: field("minor"),
            git_version: field("gitVersion"),
        })
    }

    async fn definition(&self, name: &str) -> Result<Option<Vec<String>>, Unanswered> {
        let found = self.object("customresourcedefinitions.apiextensions.k8s.io", name, None)?;
        Ok(found.map(|definition| {
            definition
                .pointer("/spec/versions")
                .and_then(serde_json::Value::as_array)
                .map(|versions| {
                    versions
                        .iter()
                        .filter(|version| {
                            version.get("served") == Some(&serde_json::Value::Bool(true))
                        })
                        .filter_map(|version| {
                            version.get("name").and_then(serde_json::Value::as_str)
                        })
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        }))
    }

    async fn controller(&self) -> Result<Option<Controller>, Unanswered> {
        let (namespace, name) = doctor::AGENT_SANDBOX_CONTROLLER;
        let found = self.object("deployments.apps", name, Some(namespace))?;
        Ok(found.map(|deployment| Controller {
            ready: ready_of(&deployment),
            images: images_of(&deployment),
        }))
    }

    async fn may(&self, verb: &str, group: &str, resource: &str) -> Result<bool, Unanswered> {
        let what = if group.is_empty() {
            resource.to_owned()
        } else {
            format!("{resource}.{group}")
        };
        let answer = self
            .kubectl
            .asked(&["auth", "can-i", verb, &what], None)
            .map_err(|why| Unanswered::Failed(crate::shown::short(&why.to_string())))?;
        match (answer.ok, answer.printed.trim()) {
            (true, "yes") => Ok(true),
            (false, "no") => Ok(false),
            _ => Err(Unanswered::Failed(crate::shown::short(&answer.said))),
        }
    }

    async fn nodes(&self) -> Result<Vec<doctor::Node>, Unanswered> {
        nodes::listed(self)
    }

    async fn marked_namespaces(&self) -> Result<Vec<String>, Unanswered> {
        let (key, value) = doctor::MANAGED_BY;
        let label = format!("{key}={value}");
        let answer = self
            .kubectl
            .asked(
                &[
                    "get",
                    "namespaces",
                    "--selector",
                    &label,
                    "--output",
                    "json",
                ],
                None,
            )
            .map_err(|why| Unanswered::Failed(crate::shown::short(&why.to_string())))?;
        if !answer.ok {
            return Err(self.failed("list", "namespaces", None, answer.said));
        }
        let listed: serde_json::Value = serde_json::from_str(&answer.printed)
            .map_err(|_| Unanswered::Failed("kubectl get namespaces did not answer JSON".into()))?;
        Ok(listed
            .get("items")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        item.pointer("/metadata/name")
                            .and_then(serde_json::Value::as_str)
                    })
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }
}

fn ready_of(deployment: &serde_json::Value) -> i32 {
    deployment
        .pointer("/status/readyReplicas")
        .and_then(serde_json::Value::as_i64)
        .and_then(|ready| i32::try_from(ready).ok())
        .unwrap_or(0)
}

fn images_of(deployment: &serde_json::Value) -> Vec<String> {
    deployment
        .pointer("/spec/template/spec/containers")
        .and_then(serde_json::Value::as_array)
        .map(|containers| {
            containers
                .iter()
                .filter_map(|container| container.get("image").and_then(serde_json::Value::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// **Doctor, on the context `asked` names.** It only reads.
#[must_use]
pub fn doctor(asked: &Asked<'_>) -> doctor::Report {
    futures::executor::block_on(doctor::check(asked))
}

/// **What the cluster holds of the install**, read through `kubectl`. Only reads, and the
/// signing key's Secret is only looked for: kubectl's table names it, and never what it holds.
pub fn installed(kubectl: &Kubectl) -> Result<Installed, String> {
    let asked = |args: &[&str]| {
        kubectl
            .asked(args, None)
            .map_err(|why| why.to_string())
            .and_then(|answer| {
                if answer.ok {
                    Ok(answer.printed)
                } else {
                    Err(crate::shown::short(&answer.said))
                }
            })
    };
    let mut definitions = true;
    for name in DEFINITIONS {
        let found = asked(&[
            "get",
            "customresourcedefinitions.apiextensions.k8s.io",
            name,
            "--ignore-not-found",
            "--output",
            "name",
        ])?;
        definitions &= !found.trim().is_empty();
    }
    // The table of the Secret, never the Secret: the API server fills its columns (its name, type
    // and how many keys it holds), so what it holds never leaves the cluster.
    let key = !asked(&[
        "get",
        "secrets",
        SIGNING_KEY_SECRET,
        "--namespace",
        SYSTEM_NAMESPACE,
        "--ignore-not-found",
        "--no-headers",
    ])?
    .trim()
    .is_empty();
    let deployment = asked(&[
        "get",
        "deployments.apps",
        OPERATOR_DEPLOYMENT,
        "--namespace",
        SYSTEM_NAMESPACE,
        "--ignore-not-found",
        "--show-managed-fields",
        "--output",
        "json",
    ])?;
    let mut found = None;
    let operator = if deployment.trim().is_empty() {
        Operator::Absent
    } else {
        let deployment: serde_json::Value = serde_json::from_str(&deployment)
            .map_err(|_| "kubectl get deployments did not answer JSON".to_owned())?;
        found = super::install::operator::Found::of(&deployment);
        match (
            ready_of(&deployment),
            images_of(&deployment).into_iter().next(),
        ) {
            (ready, Some(image)) if ready > 0 => Operator::Running { image },
            _ => Operator::Starting,
        }
    };
    let claims = if definitions {
        asked(&[
            "get",
            "claims.runners.purlis.dev",
            "--all-namespaces",
            "--output",
            "json",
        ])
        .ok()
        .and_then(|listed| serde_json::from_str::<serde_json::Value>(&listed).ok())
        .and_then(|listed| {
            listed
                .get("items")
                .and_then(serde_json::Value::as_array)
                .cloned()
        })
        .map(|items| {
            let people: std::collections::BTreeSet<&str> = items
                .iter()
                .filter_map(|item| {
                    item.pointer("/spec/requester")
                        .and_then(serde_json::Value::as_str)
                })
                .collect();
            (items.len(), people.len())
        })
    } else {
        Some((0, 0))
    };
    // When purlis's policy on Claims and its binding were made, as the cluster stamped them.
    let made = |kind: &str| {
        asked(&[
            "get",
            kind,
            CLAIMS_POLICY,
            "--ignore-not-found",
            "--output",
            "jsonpath={.metadata.creationTimestamp}",
        ])
        .ok()
    };
    let claims_in_force_in = if definitions {
        made("validatingadmissionpolicies.admissionregistration.k8s.io")
            .zip(made(
                "validatingadmissionpolicybindings.admissionregistration.k8s.io",
            ))
            .and_then(|(policy, binding)| in_force_in(&policy, &binding, jiff::Timestamp::now()))
    } else {
        None
    };
    Ok(Installed {
        definitions,
        key,
        operator,
        found,
        claims,
        claims_in_force_in,
    })
}

/// The cluster's Pools, by name; `None` where they couldn't be listed.
fn pools_of(kubectl: &Kubectl) -> Option<Vec<String>> {
    let answer = kubectl
        .asked(
            &["get", "pools.runners.purlis.dev", "--output", "json"],
            None,
        )
        .ok()
        .filter(|answer| answer.ok)?;
    let listed: serde_json::Value = serde_json::from_str(&answer.printed).ok()?;
    Some(
        listed
            .get("items")?
            .as_array()?
            .iter()
            .filter_map(|item| {
                item.pointer("/metadata/name")
                    .and_then(serde_json::Value::as_str)
            })
            .filter(|name| crate::clusterpool::is_subdomain(name))
            .map(str::to_owned)
            .collect(),
    )
}

/// **How a setup reaches its cluster** (#11086): the kubeconfig file, the context in it, and the
/// folder the person named for that context's credential plugin. A setup under way takes them from
/// Where ([`Choices::way`]), and a pool already made from its own record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way<'a> {
    /// `None` is the file kubectl reads when none is named.
    pub kubeconfig: Option<&'a std::path::Path>,
    pub context: Option<&'a str>,
    pub plugin_dir: Option<&'a std::path::Path>,
}

/// **How a cluster pool already made reaches its cluster**: by the copy of its kubeconfig's context
/// that it keeps, as its runner does, whatever a draft says. That copy names each credential plugin
/// by its whole path, so no folder is named for one.
pub(super) fn way_of(pool: &crate::runners::ClusterPool) -> Way<'_> {
    Way {
        kubeconfig: Some(pool.kubeconfig()),
        context: Some(pool.context()),
        plugin_dir: None,
    }
}

/// This machine's kubectl, as a [`Way`] reaches a cluster ([`reaching`]).
#[derive(Debug, Clone)]
pub struct Reaching {
    /// Reads the way's kubeconfig alone, on no context yet, with its plugin's folder on `PATH`.
    pub kubectl: Kubectl,
    /// The credential plugin the way's context signs in with, where it signs in with one, or why
    /// that couldn't be read.
    pub plugin: Result<Option<PluginFacts>, String>,
    /// Why that sign-in is never run, where it isn't.
    pub never: Option<super::plugin::Unusable>,
    /// All the kubeconfig says of that sign-in, for the question about it.
    wanted: Option<super::plugin::Wanted>,
    /// The kubeconfig file its runs read, where there is one.
    kubeconfig: Option<std::path::PathBuf>,
    /// The config home the person's yeses are kept in.
    config: std::path::PathBuf,
}

/// Why nothing runs on a context.
enum Held {
    /// Something has to be put right first, in a sentence.
    Refused(Refused),
    /// The person hasn't said yes to the program it signs in with.
    Unasked(Box<super::signin::SignsIn>),
}

impl Reaching {
    /// How long each run on the cluster may take: longer where it signs in with a program.
    #[must_use]
    pub fn within(&self) -> std::time::Duration {
        match &self.plugin {
            Ok(None) => RUN_WITHIN,
            Ok(Some(_)) | Err(_) => SIGNING_IN_WITHIN,
        }
    }

    /// **The same kubectl, on `context`, once it may reach the cluster** (#11088): how the context
    /// signs in was read, the program it signs in with was found, and only the person and the
    /// system can change that program, kubectl and the kubeconfig ([`crate::programtrust`]), and
    /// the person said yes to the program ([`super::signin`]). Else a sentence that says what to
    /// do, and nothing ran on the cluster.
    pub fn on(&self, context: &str) -> Result<Kubectl, Refused> {
        self.checked(context).map_err(|held| match held {
            Held::Refused(why) => why,
            Held::Unasked(signs_in) => Refused::Other(ask_first(&signs_in)),
        })
    }

    /// **The question about the program `context` signs in with**, where the person's yes to it is
    /// all that is missing.
    #[must_use]
    pub fn asks(&self, context: &str) -> Option<super::signin::Question> {
        let signs_in = self.unasked(context)?;
        match super::signin::asked(&self.config, &signs_in) {
            Ok(question) => question,
            Err(why) => {
                tracing::warn!("purlis: a sign-in program can't be asked about: {why:?}");
                None
            }
        }
    }

    /// What `context` signs in with, where the person's yes to it is all that is missing.
    #[must_use]
    pub fn unasked(&self, context: &str) -> Option<super::signin::SignsIn> {
        match self.checked(context) {
            Err(Held::Unasked(signs_in)) => Some(*signs_in),
            Ok(_) | Err(Held::Refused(_)) => None,
        }
    }

    fn checked(&self, context: &str) -> Result<Kubectl, Held> {
        let refused = |why: String| Held::Refused(Refused::Other(why));
        let on = self.kubectl.clone().with_context(context);
        let mut signs_in = None;
        let on = match self.plugin.as_ref().map_err(|why| refused(why.clone()))? {
            None => on,
            Some(plugin) => {
                // By the path a run of this kubectl finds it at, which is the one it starts.
                let program = plugin
                    .found
                    .as_ref()
                    .and_then(|_| on.plugin_at(&plugin.command))
                    .ok_or_else(|| refused(super::plugin::needs(&plugin.command)))?;
                signs_in = Some(super::signin::SignsIn {
                    kubeconfig: self.kubeconfig.clone().unwrap_or_default(),
                    context: context.to_owned(),
                    program: program.clone(),
                    wanted: self.wanted.clone().unwrap_or_default(),
                });
                on.holding([program])
            }
        };
        on.trusted().map_err(|why| refused(why.to_string()))?;
        if let Some(file) = &self.kubeconfig {
            on.trusted_to_read(file)
                .map_err(|why| refused(why.to_string()))?;
        }
        match signs_in {
            Some(signs_in) if !super::signin::confirmed(&self.config, &signs_in) => {
                Err(Held::Unasked(Box::new(signs_in)))
            }
            _ => Ok(on),
        }
    }
}

/// What a run on a context whose program the person hasn't said yes to is refused with.
fn ask_first(signs_in: &super::signin::SignsIn) -> String {
    format!(
        "context {} signs in with a program, {}, that you haven't said purlis may run. Look at what \
         it is, say yes to it if you expected it, then try again.",
        crate::shown::short(&signs_in.context),
        crate::shown::readable(&signs_in.program.to_string_lossy(), MOST_OF_A_REFUSAL),
    )
}

/// **This machine's kubectl, by `way`** (#11086): every read and every write of a cluster's setup
/// goes through here. Only the way's kubeconfig is read, `KUBECONFIG` is never inherited (#3292),
/// and the folder its context's credential plugin was found in joins the runs' `PATH` (#7192).
#[must_use]
pub fn reaching(
    config: &std::path::Path,
    kubectl: &Kubectl,
    way: Way<'_>,
    home: Option<&std::path::Path>,
) -> Reaching {
    let kubeconfig = way
        .kubeconfig
        .map(std::path::Path::to_path_buf)
        .or_else(|| Some(home?.join(".kube").join("config")));
    let pointed = pointed(kubectl, way.kubeconfig);
    let wanted = match way.context {
        Some(context) => wanted_from(&pointed, context, kubeconfig.as_deref()),
        None => Ok(None),
    };
    let plugin = wanted.as_ref().map_err(Unread::said).map(|wanted| {
        wanted
            .as_ref()
            .map(|wanted| plugin_facts(wanted, way.plugin_dir, home))
    });
    let found = plugin.as_ref().ok().and_then(Option::as_ref);
    let kubectl = match found.and_then(|plugin| plugin.found.as_deref()) {
        Some(folder) => pointed.with_plugin_folder(folder),
        None => pointed,
    };
    Reaching {
        kubectl,
        plugin,
        never: match &wanted {
            Err(Unread::Never(why)) => Some(*why),
            _ => None,
        },
        wanted: wanted.ok().flatten(),
        kubeconfig,
        config: config.to_path_buf(),
    }
}

/// `kubectl`, reading `kubeconfig` alone, where one is named.
pub(super) fn pointed(kubectl: &Kubectl, kubeconfig: Option<&std::path::Path>) -> Kubectl {
    match kubeconfig {
        Some(file) => kubectl.clone().with_kubeconfig(file),
        None => kubectl.clone(),
    }
}

/// **The kubeconfig file Where shows** (#7192): the one chosen, else `.kube/config` in the home
/// where it exists, which is the file kubectl reads when none is named.
#[must_use]
pub fn kubeconfig_shown(
    choices: &Choices,
    home: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    choices.kubeconfig.clone().or_else(|| {
        let default = home?.join(".kube").join("config");
        default.is_file().then_some(default)
    })
}

/// **Where the credential plugin a context signs in with is** (#7192), with the names of its
/// variables alone.
fn plugin_facts(
    wanted: &super::plugin::Wanted,
    named: Option<&std::path::Path>,
    home: Option<&std::path::Path>,
) -> PluginFacts {
    PluginFacts {
        command: wanted.command.clone(),
        env: wanted.names().into_iter().map(str::to_owned).collect(),
        found: match super::plugin::find(&wanted.command, named, home) {
            super::plugin::Where::In(folder) => Some(folder),
            super::plugin::Where::Missing => None,
        },
    }
}

/// Why what a context signs in with can't be said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    /// It couldn't be read, in a sentence.
    Why(String),
    Never(super::plugin::Unusable),
}

impl Unread {
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Unread::Why(why) => why.clone(),
            Unread::Never(why) => never_run(*why).to_owned(),
        }
    }
}

/// **What `context` signs in with**, read through `kubectl config view`, which starts nothing, for
/// [`RUN_WITHIN`] at most. It is read raw, since the certificate is one of its parts, and only
/// [`super::plugin::Wanted`] is kept of it:
/// none where the context signs in without a program, and why, where how it signs in couldn't be
/// read or is never run.
pub fn wanted_by(
    kubectl: &Kubectl,
    context: &str,
) -> Result<Option<super::plugin::Wanted>, Unread> {
    wanted_from(kubectl, context, None)
}

/// [`wanted_by`], where `default` is the file `kubectl` reads if it is pointed at none: only what
/// that file names from its own folder is found by it, and `kubectl` is pointed nowhere else.
fn wanted_from(
    kubectl: &Kubectl,
    context: &str,
    default: Option<&std::path::Path>,
) -> Result<Option<super::plugin::Wanted>, Unread> {
    let unread = |why: &str| {
        Unread::Why(format!(
            "purlis couldn't read how context {} signs in, so it asked nothing of the cluster: {}",
            crate::shown::short(context),
            crate::shown::readable(why, MOST_OF_A_REFUSAL)
        ))
    };
    let view = kubectl
        .clone()
        .with_context(context)
        .within(RUN_WITHIN)
        .asked(
            &["config", "view", "--minify", "--raw", "--output", "json"],
            None,
        )
        .map_err(|why| unread(&why.to_string()))?;
    if !view.ok {
        return Err(unread(&view.said));
    }
    // Nothing printed names nothing to sign in with.
    if view.printed.trim().is_empty() {
        return Ok(None);
    }
    let view: serde_json::Value = serde_json::from_str(&view.printed)
        .map_err(|_| unread("kubectl config view did not answer JSON"))?;
    let Some(mut wanted) = super::plugin::wanted(&view).map_err(Unread::Never)? else {
        return Ok(None);
    };
    if wanted.certificate.is_none()
        && let Some(file) = &wanted.certificate_file
    {
        let not_read = |why: &str| {
            unread(&format!(
                "its certificate file {file} can't be read ({why})"
            ))
        };
        let at = kubectl
            .beside_the_kubeconfig(std::path::Path::new(file), default)
            .ok_or_else(|| not_read("it isn't named by its whole path"))?;
        let held = certificate_in(&at, RUN_WITHIN).map_err(|why| not_read(&why.to_string()))?;
        wanted.certificate = Some(super::plugin::sha256(&held));
        wanted.certificate_file = Some(at.display().to_string());
    }
    Ok(Some(wanted))
}

/// The most of a certificate file that is read.
const MOST_OF_A_CERTIFICATE: u64 = 1_000_000;

/// What the certificate file `file` holds, waited for as long as `within`: a folder on a network may
/// never answer. Only a plain file is read, since a pipe would never end.
fn certificate_in(file: &std::path::Path, within: std::time::Duration) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    let file = file.to_path_buf();
    let read = move || {
        let not = |why: &str| Err(std::io::Error::other(why.to_owned()));
        if !std::fs::metadata(&file)?.is_file() {
            return not("it isn't a file");
        }
        let mut held = Vec::new();
        std::fs::File::open(&file)?
            .take(MOST_OF_A_CERTIFICATE + 1)
            .read_to_end(&mut held)?;
        if held.len() as u64 > MOST_OF_A_CERTIFICATE {
            return not("it is too large for a certificate");
        }
        Ok(held)
    };
    let (done, answer) = std::sync::mpsc::channel();
    // One that never answers is left behind, with nothing waiting on it.
    std::thread::Builder::new()
        .name("certificate".to_owned())
        .spawn(move || done.send(read()))?;
    answer
        .recv_timeout(within)
        .unwrap_or_else(|_| Err(std::io::Error::other("reading it took too long")))
}

/// What a sign-in that is never run is refused with.
fn never_run(why: super::plugin::Unusable) -> &'static str {
    match why {
        super::plugin::Unusable::LineBreak => {
            "purlis doesn't run the sign-in program in this kubeconfig: its name has a line break \
             in it. Ask whoever gave you the file for a correct one, or choose another context."
        }
        super::plugin::Unusable::OldWay => {
            "purlis doesn't use this kubeconfig's old way to sign in. Ask whoever gave you the file \
             for a current one, or choose another context."
        }
        super::plugin::Unusable::Address => {
            "purlis can't read the server's or the proxy's address in this kubeconfig, so it doesn't \
             sign in there. Ask whoever gave you the file for a correct one, or choose another \
             context."
        }
    }
}

/// The most of a refusal that is shown: the command that puts it right is its end.
const MOST_OF_A_REFUSAL: usize = 1000;

/// **Reads a cluster for Pool setup**: the kubeconfig's contexts, and on the chosen one, what the
/// cluster holds of the install and, before an operator runs there, doctor. `deep` is whether the
/// cluster itself is asked: only where the setup is on a cluster, each run held to `run`
/// ([`Reaching::within`]).
#[must_use]
pub fn read(
    kubectl: Result<&Kubectl, String>,
    chosen: Option<&str>,
    deep: bool,
    run: std::time::Duration,
) -> ClusterFacts {
    read_within(kubectl, chosen, deep, run, READ_WITHIN)
}

/// [`read`], each run on the cluster held to `run` and all of them to `all`.
fn read_within(
    kubectl: Result<&Kubectl, String>,
    chosen: Option<&str>,
    deep: bool,
    run: std::time::Duration,
    all: std::time::Duration,
) -> ClusterFacts {
    let kubectl = match kubectl {
        Ok(kubectl) => kubectl,
        Err(why) => {
            return ClusterFacts {
                no_kubectl: Some(why),
                ..ClusterFacts::default()
            };
        }
    };
    let mut facts = match kubectl.contexts() {
        Ok((contexts, current)) => ClusterFacts {
            contexts,
            current,
            ..ClusterFacts::default()
        },
        Err(why) => ClusterFacts {
            unread: Some(crate::shown::readable(&why.to_string(), MOST_OF_A_REFUSAL)),
            ..ClusterFacts::default()
        },
    };
    if !kubectl.passed_over().is_empty() {
        facts.kubectl_used = Some((
            kubectl.program().display().to_string(),
            kubectl.passed_over().to_vec(),
        ));
    }
    facts.chosen = chosen
        .filter(|chosen| facts.contexts.iter().any(|one| one == chosen))
        .map(str::to_owned);
    let Some(context) = facts.chosen.clone().filter(|_| deep) else {
        return facts;
    };
    let on = kubectl
        .clone()
        .with_context(&context)
        .within(run)
        .all_within(all);
    let read = installed(&on);
    let joins = read.is_err() && !on.ran_out() && joins(&on);
    if !joins && read.is_err() && on.ran_out() {
        facts.no_answer = true;
        return facts;
    }
    if joins {
        facts.joining = true;
        // Before the nodes: both share one time, and a slow list of nodes costs only its note.
        facts.pools = pools_of(&on);
        facts.no_answer = facts.pools.is_none() && on.ran_out();
        facts.kernels = Some(nodes::kernels(&on, &context));
        return facts;
    }
    facts.installed = Some(read);
    if facts.operator_runs() {
        facts.pools = pools_of(&on);
        facts.no_answer = facts.pools.is_none() && on.ran_out();
        facts.kernels = Some(nodes::kernels(&on, &context));
    }
    if !facts.operator_runs() {
        let watch = super::timing::Stopwatch::start("cluster", &context);
        facts.doctor = Some(doctor(&Asked {
            kubectl: &on,
            context: &context,
            server: server_of(&on),
        }));
        facts.doctor_took = Some(watch.done().took);
        // A question without an answer is no lack: none of its lines is shown.
        if on.ran_out() {
            facts.no_answer = true;
            facts.doctor = None;
            facts.doctor_took = None;
        }
    }
    facts
}

/// **Whether the person behind `kubectl` joins their team's install** (#4495), asked only once the
/// install couldn't be read: purlis's definitions are served there, as discovery (which every
/// signed-in person may ask) says, and the cluster answers no to whether they may read the
/// operator's deployment. A read that failed for any other reason is no join: it stays a failure
/// to read, with its own words.
fn joins(kubectl: &Kubectl) -> bool {
    let served = kubectl
        .asked(
            &[
                "api-resources",
                "--api-group",
                "runners.purlis.dev",
                "--output",
                "name",
            ],
            None,
        )
        .ok()
        .filter(|answer| answer.ok)
        .is_some_and(|answer| {
            answer
                .printed
                .lines()
                .any(|line| line.trim() == DEFINITIONS[0])
        });
    if !served {
        return false;
    }
    matches!(
        kubectl.asked(
            &[
                "auth",
                "can-i",
                "get",
                "deployments.apps",
                "--namespace",
                SYSTEM_NAMESPACE,
            ],
            None,
        ),
        Ok(answer) if !answer.ok && answer.printed.trim() == "no"
    )
}

/// The API server the context of `kubectl` names, as kubectl's own view of it says.
fn server_of(kubectl: &Kubectl) -> Option<String> {
    let answer = kubectl
        .asked(&["config", "view", "--minify", "--output", "json"], None)
        .ok()
        .filter(|answer| answer.ok)?;
    let view: serde_json::Value = serde_json::from_str(&answer.printed).ok()?;
    view.pointer("/clusters/0/cluster/server")
        .and_then(serde_json::Value::as_str)
        .map(crate::shown::short)
}

/// **This machine's kubectl**, found as a cluster pool's is, or why there is none.
pub fn kubectl_here() -> Result<Kubectl, String> {
    let path = crate::envvar::var("PATH");
    let home = crate::envvar::var_os("HOME").map(std::path::PathBuf::from);
    Kubectl::on_this_machine(path.as_deref(), home.as_deref()).map_err(|why| why.to_string())
}

use super::{Action, ActionId, Choices, Facts, Kind, Reading, Refused, action};

/// kubectl's own install page.
pub const KUBECTL_INSTALL_PAGE: &str = "https://kubernetes.io/docs/tasks/tools/";

/// **Where, for a cluster** (#4492): a context to reach it by, recommended from the kubeconfig,
/// and kept only once the person chooses it. Docker is the other choice ([`also_docker`]).
pub(super) fn where_reading(facts: &Facts, choices: &Choices) -> Reading {
    let cluster = &facts.cluster;
    if let Some(why) = &cluster.no_kubectl {
        return Reading::attention(
            format!(
                "A cluster is reached through kubectl, with your own sign-in, and {why}. You can \
                 use Docker on this machine instead."
            ),
            Some(Action {
                id: ActionId::GetKubectl,
                label: "Open kubectl's install page".to_owned(),
                does: "Opens Kubernetes' own page in your browser. purlis doesn't install \
                       anything, and checks again by itself."
                    .to_owned(),
                command: None,
                url: Some(KUBECTL_INSTALL_PAGE.to_owned()),
            }),
        );
    }
    if let Some(why) = &cluster.unread {
        return Reading::attention(
            format!("purlis couldn't read your kubeconfig's contexts: {why}"),
            action(
                ActionId::CheckAgain,
                "Check again",
                "Reads your kubeconfig again. It changes nothing.",
            ),
        );
    }
    if cluster.contexts.is_empty() {
        return Reading::attention(
            "Your kubeconfig names no cluster, so there is none to set up here. Ask your team for \
             access to its cluster, or use Docker on this machine.",
            action(
                ActionId::UseDocker,
                "Use Docker instead",
                "Saves your choice. Nothing on this machine changes yet.",
            ),
        );
    }
    if let Some(why) = cluster.never {
        return Reading::attention(never_run(why), None);
    }
    // Before the pool this machine keeps, too: a pool made before the person was asked is asked
    // about where it is set up.
    if let Some(asks) = &cluster.asks {
        return Reading::attention(
            if asks.changed.is_empty() {
                format!("Context {} signs in with a program.", asks.context)
            } else {
                format!("How context {} signs in changed.", asks.context)
            } + " Setup asks nothing of the cluster until you say purlis may run it.",
            None,
        );
    }
    if let Some(kept) = facts.pool.as_ref().and_then(|pool| pool.cluster.as_ref()) {
        return Reading::done(format!(
            "Your team's cluster, through context {}",
            kept.context
        ));
    }
    if choices.kind == Some(Kind::Cluster)
        && let Some(context) = &cluster.chosen
    {
        return Reading::done(format!("Your team's cluster, through context {context}"));
    }
    let recommended = cluster.recommended();
    let found = match recommended {
        Some(context) => format!(
            "Your kubeconfig reaches a cluster through context {context}, so purlis recommends \
             running chats there. purlis uses your own sign-in and keeps none of it."
        ),
        None => {
            "Your kubeconfig names more than one cluster. Choose the one to use under Options. \
                 purlis uses your own sign-in and keeps none of it."
                .to_owned()
        }
    };
    Reading::to_do(
        found,
        action(
            ActionId::UseCluster,
            "Continue with this cluster",
            "Saves your choice of context. Nothing on the cluster changes yet.",
        ),
    )
}

/// The other choice on Where, where there is one: Docker for a setup on a cluster, a cluster for
/// a setup on Docker where the kubeconfig names one.
pub(super) fn also(kind: Kind, facts: &Facts) -> Option<Action> {
    match kind {
        Kind::Cluster => action(
            ActionId::UseDocker,
            "Use Docker on this machine instead",
            "Saves your choice. Nothing on this machine changes yet.",
        ),
        Kind::Docker if !facts.cluster.contexts.is_empty() => action(
            ActionId::UseCluster,
            "Use your team's cluster instead",
            "Saves your choice of context. Nothing on the cluster changes yet.",
        ),
        Kind::Docker => None,
        // Docker on another machine goes back to this machine's by its own way (`other`).
        Kind::RemoteDocker => None,
    }
}

fn check_again(does: &str) -> Option<Action> {
    action(ActionId::CheckAgain, "Check again", does)
}

/// A cluster that didn't answer in time (#11087), so `what` isn't known, and nothing is said of it.
fn no_answer(cluster: &ClusterFacts, what: &str) -> Reading {
    let sign_in = cluster.plugin.as_ref().map_or_else(String::new, |plugin| {
        format!(
            " Your kubeconfig signs in with {}: finish its sign-in, if it asks for one.",
            crate::shown::short(&plugin.command)
        )
    });
    Reading::attention(
        format!(
            "The cluster didn't answer in time, so purlis doesn't know yet {what}. Make sure this \
             machine can reach it, over your VPN if it needs one, then check again.{sign_in}"
        ),
        check_again("Asks the cluster again. It changes nothing."),
    )
}

/// **Check the cluster**: doctor's findings, first (#4492, #2239). What the install's own steps
/// apply is left to Install; anything else stops the set-up here, with what it lacks.
pub(super) fn check_reading(facts: &Facts) -> Reading {
    let cluster = &facts.cluster;
    if let Some(PluginFacts {
        command,
        found: None,
        ..
    }) = &cluster.plugin
    {
        return Reading::attention(
            super::plugin::needs(command),
            action(
                ActionId::UsePluginFolder,
                "Use this folder",
                "Adds only that folder to the commands purlis runs for this cluster, and checks \
                 again. Nothing else on this machine changes.",
            ),
        );
    }
    if let Some(why) = &cluster.held_back {
        return Reading::attention(
            why.clone(),
            check_again("Looks at kubectl and what signs you in again. It changes nothing."),
        );
    }
    // Once the operator runs or the team's install is joined, only the pools weren't read, which
    // the Pool step says.
    if cluster.no_answer && !cluster.operator_runs() && !cluster.joining {
        return no_answer(cluster, "what it has");
    }
    if let Some(Ok(Installed {
        operator: Operator::Running { image },
        ..
    })) = &cluster.installed
    {
        let mut reading = Reading::done("purlis's cluster operator runs here");
        reading.findings = vec![format!(
            "purlis's cluster operator is installed and running here, from {}, so doctor, which \
             checks a cluster before the install, isn't asked.",
            crate::shown::short(image)
        )];
        return reading;
    }
    if cluster.joining {
        let mut reading = Reading::done("Installed by your team");
        reading.findings = vec![
            "purlis is on this cluster already, installed by your team, so there's nothing to \
             check or install. Your sign-in doesn't need to read the install itself."
                .to_owned(),
        ];
        return reading;
    }
    let Some(report) = &cluster.doctor else {
        return Reading::to_do(
            "Doctor checks what the cluster lacks for purlis, before anything changes.",
            check_again("Asks the cluster again. It changes nothing."),
        );
    };
    if report.lacks_more_than_the_install() {
        return Reading::attention(
            "The cluster lacks something the install doesn't add, so nothing changes until it \
             has it. Each line says what to do, and this step checks again.",
            check_again("Asks the cluster again. It changes nothing."),
        );
    }
    let mut reading = Reading::done(if report.lacks_anything() {
        "Ready for the install"
    } else {
        "Nothing missing"
    });
    reading.findings = vec![if report.lacks_anything() {
        "The cluster has what purlis needs. What it lacks, the Install step adds.".to_owned()
    } else {
        "The cluster has what purlis needs.".to_owned()
    }];
    reading
}

/// **Doctor's lines, as Check the cluster shows them** (#4492): what holds, and what the cluster
/// lacks with its next step, in doctor's own words. What the install adds says so instead of
/// naming a checkout's folder.
#[must_use]
pub fn checks_of(facts: &Facts) -> Vec<super::Check> {
    use super::{Check, CheckOf, Verdict};
    let mut checks = clusters_checks(facts);
    if let Some((used, passed_over)) = &facts.cluster.kubectl_used {
        checks.push(Check {
            about: CheckOf::Cluster,
            verdict: Verdict::Skip,
            title: format!("purlis uses the kubectl at {used}"),
            more: Some(crate::clusterpool::each_of(passed_over)),
            took_ms: None,
            waiting_on: None,
        });
    }
    checks
}

/// [`checks_of`] the cluster itself.
fn clusters_checks(facts: &Facts) -> Vec<super::Check> {
    use super::{Check, CheckOf, Verdict};
    let cluster = &facts.cluster;
    if let Some(Ok(Installed {
        operator: Operator::Running { image },
        ..
    })) = &cluster.installed
    {
        return vec![Check {
            about: CheckOf::Cluster,
            verdict: Verdict::Ok,
            title: "purlis's cluster operator runs".to_owned(),
            more: Some(crate::shown::short(image)),
            took_ms: None,
            waiting_on: None,
        }];
    }
    let Some(report) = &cluster.doctor else {
        return Vec::new();
    };
    let context = cluster.chosen.as_deref().unwrap_or("the cluster");
    let took = cluster.doctor_took.map(super::timing::ms);
    let waited = cluster
        .doctor_took
        .filter(|took| *took > super::timing::SLOW)
        .map(|_| super::timing::waiting_on("cluster", context));
    report
        .holds
        .iter()
        .enumerate()
        .map(|(at, line)| Check {
            about: CheckOf::Cluster,
            verdict: Verdict::Ok,
            title: line.clone(),
            more: None,
            // The first line is what asked the cluster: it carries what all of doctor's reads took.
            took_ms: if at == 0 { took } else { None },
            waiting_on: if at == 0 { waited.clone() } else { None },
        })
        .chain(report.notes.iter().map(|note| Check {
            about: CheckOf::Cluster,
            verdict: Verdict::Skip,
            title: note.clone(),
            more: None,
            took_ms: None,
            waiting_on: None,
        }))
        .chain(report.findings.iter().map(|finding| Check {
            about: CheckOf::Cluster,
            verdict: if finding.install {
                Verdict::Todo
            } else {
                Verdict::Missing
            },
            title: finding.lacks.clone(),
            more: Some(if finding.install {
                "The Install step adds it.".to_owned()
            } else {
                format!("Next: {}.", finding.next)
            }),
            took_ms: None,
            waiting_on: None,
        }))
        .collect()
}

/// **Install** (#4493): done once the cluster holds every part of it and the operator runs; else
/// the next part's own button.
pub(super) fn install_reading(facts: &Facts, choices: &Choices) -> Reading {
    let cluster = &facts.cluster;
    if cluster.joining {
        let mut reading = Reading::done("Installed by your team");
        reading.findings = vec![
            "purlis's cluster operator is on this cluster, installed by your team. Installing, \
             changing and uninstalling it are your cluster admin's, so there's nothing to do here."
                .to_owned(),
        ];
        return reading;
    }
    match &cluster.installed {
        Some(Ok(_)) => {
            let parts = parts_of(facts, choices);
            if parts.iter().all(|part| part.done) {
                return if an_update(&parts) {
                    Reading {
                        findings: vec![format!(
                            "{ANOTHER_RUNS} Update the operator, below, puts this one in its place."
                        )],
                        ..Reading::done("Installed. The operator can be updated")
                    }
                } else {
                    Reading::done("Installed")
                };
            }
            Reading::to_do(
                "Install puts purlis's cluster operator on the cluster with your own sign-in, a \
                 part at a time. Each button says what it applies, and nothing changes until you \
                 press it.",
                parts.iter().find_map(|part| part.next.clone()),
            )
        }
        Some(Err(why)) => Reading::attention(
            format!("purlis couldn't read what the cluster holds of the install: {why}"),
            check_again("Asks the cluster again. It changes nothing."),
        ),
        None => Reading::to_do("", None),
    }
}

const ANOTHER_RUNS: &str = "The operator that runs on this cluster isn't the one this purlis \
                            installs. An older one can refuse a new runner's pod.";

/// Whether another operator runs than the one this purlis installs, and may be updated: never by
/// itself, and nothing waits for it.
fn an_update(parts: &[super::install::Part]) -> bool {
    parts.iter().any(|part| {
        part.done
            && part
                .next
                .as_ref()
                .is_some_and(|next| next.id == ActionId::InstallOperator)
    })
}

/// **The way from the Pool step to the operator's update**, where there is one: a setup whose
/// install is done opens past Install.
pub(super) fn to_the_update(facts: &Facts, choices: &Choices) -> Option<super::Action> {
    an_update(&parts_of(facts, choices))
        .then(|| {
            action(
                ActionId::OpenInstall,
                "See the update",
                format!("{ANOTHER_RUNS} Install can update it."),
            )
        })
        .flatten()
}

/// The words that point a command by hand at the kubeconfig file the setup reads
/// (` --kubeconfig <file>`), so it reads the same file whatever the person's shell sets.
fn file_of(facts: &Facts) -> String {
    facts
        .cluster
        .kubeconfig
        .as_deref()
        .map(crate::shellseg::shell_quote)
        .map_or_else(String::new, |file| format!(" --kubeconfig {file}"))
}

/// The words that point a command by hand at the file and the context chosen
/// (` --kubeconfig <file> --context <name>`).
fn on_of(facts: &Facts) -> String {
    let context = facts
        .cluster
        .chosen
        .as_deref()
        .or(facts.cluster.recommended())
        .map(crate::shellseg::shell_quote)
        .map_or_else(String::new, |context| format!(" --context {context}"));
    format!("{}{context}", file_of(facts))
}

/// **Install's parts as the cluster holds them** (#4493).
pub(super) fn parts_of(facts: &Facts, choices: &Choices) -> Vec<super::install::Part> {
    match &facts.cluster.installed {
        Some(Ok(installed)) => super::install::parts(
            facts.cluster.upstream_installed(),
            installed,
            super::install::image_for(choices.operator_image.as_deref()),
            &on_of(facts),
        ),
        _ => Vec::new(),
    }
}

/// **How the install is undone, never by a button** (story 56): where something of it is there.
pub(super) fn undo_of(facts: &Facts) -> Option<super::See> {
    match &facts.cluster.installed {
        Some(Ok(installed))
            if installed.definitions
                || installed.key
                || !matches!(installed.operator, Operator::Absent) =>
        {
            Some(super::install::uninstall(installed, &on_of(facts)))
        }
        _ => None,
    }
}

/// **What a cluster's step does by hand** (Q30): the commands behind its See what this does.
pub(super) fn see_of(id: super::StepId, facts: &Facts, choices: &Choices) -> Option<super::See> {
    use super::{See, StepId};
    let on = on_of(facts);
    // A teammate is shown no admin's commands: doctor's, the install's, making a Pool or the
    // minting opt-in (#4495).
    if facts.cluster.joining && id != StepId::Where {
        return None;
    }
    match id {
        StepId::Where => Some(See {
            note: "This is how purlis lists your kubeconfig's contexts. It only reads, and \
                   leaves out what each signs in with."
                .to_owned(),
            text: format!("kubectl{} config get-contexts", file_of(facts)),
        }),
        StepId::Check => Some(See {
            note: "Doctor asks these, with your own sign-in. Each only reads; auth can-i asks the \
                   cluster what you may do, and it keeps nothing of the question. \
                   purlis-cluster-operator doctor asks the same, from a checkout of purlis."
                .to_owned(),
            text: doctor_by_hand(&on),
        }),
        StepId::Pool if facts.pool.is_none() => Some(See {
            note:
                "Creating the pool runs this, with your own sign-in. It never changes a pool that \
                   is there. Adding it here then pins the operator's key and claims your runner, which only the window does: \
                   there's no command for it."
                    .to_owned(),
            text: format!(
                "kubectl{on} create -f - <<'POOL'\n{}POOL",
                pool_definition("<name>", "ghcr.io/purlis/purlis-runner@sha256:<digest>")
            ),
        }),
        StepId::Identity => facts
            .pool
            .as_ref()
            .and_then(|pool| pool.cluster.as_ref())
            .filter(|kept| !kept.mints)
            .map(|kept| See {
                note: "Your cluster can mint the agent's tokens itself, so its chats go on while \
                       this machine is away. Recommended once Try it has proved the identity. \
                       Your cluster's admin runs these."
                    .to_owned(),
                text: minting_by_hand(&on, &kept.pool),
            }),
        StepId::Install => Some(See {
            note: "These are the install's commands, a part after another, as each button runs \
                   them, from a checkout of purlis at this version. Run them yourself if you \
                   prefer, and purlis marks each part done."
                .to_owned(),
            text: super::install::all_by_hand(
                super::install::image_for(choices.operator_image.as_deref()),
                &on,
            ),
        }),
        _ => None,
    }
}

/// The questions doctor asks, as kubectl commands.
pub(super) fn doctor_by_hand(on: &str) -> String {
    let (namespace, controller) = doctor::AGENT_SANDBOX_CONTROLLER;
    let mut lines = vec![
        format!("kubectl{on} version"),
        format!("kubectl{on} get nodes --output wide"),
    ];
    for (name, _) in doctor::AGENT_SANDBOX_DEFINITIONS {
        lines.push(format!("kubectl{on} get customresourcedefinitions {name}"));
    }
    lines.push(format!(
        "kubectl{on} --namespace {namespace} get deployment {controller}"
    ));
    for (group, resource) in doctor::CLUSTER_SCOPED {
        let what = if group.is_empty() {
            (*resource).to_owned()
        } else {
            format!("{resource}.{group}")
        };
        lines.push(format!("kubectl{on} auth can-i create {what}"));
        lines.push(format!("kubectl{on} auth can-i patch {what}"));
    }
    for (verb, group, resource) in doctor::ROLE_RIGHTS {
        lines.push(format!("kubectl{on} auth can-i {verb} {resource}.{group}"));
    }
    let (key, value) = doctor::MANAGED_BY;
    lines.push(format!(
        "kubectl{on} get namespaces --selector {key}={value}"
    ));
    lines.join("\n")
}

/// **The cluster pool `name` this machine keeps, read as Pool setup reads a pool** (#4494):
/// `None` where there is no cluster pool of that name. Its runner is what this machine keeps of
/// its claim, and nothing is asked of the cluster for it; its sign-ins are asked of the runner
/// only where the person marked the pool as their own, through the gate a profile passes there.
pub(crate) fn pool_kept(
    here: &super::Here<'_>,
    name: &str,
) -> Result<Option<super::PoolFacts>, crate::runners::Refused> {
    use super::{PoolFacts, Profile, Runner, SignIns};
    use crate::runners;
    let Some(pool) = runners::cluster_pools(here.config)?
        .into_iter()
        .find(|pool| pool.name() == name)
    else {
        return Ok(None);
    };
    let kept = runners::cluster_runner_for(here.config, name)?;
    let mut runner = if kept.is_some() {
        Runner::Running
    } else {
        Runner::None
    };
    let untrusted = super::untrusted(here.config, name);
    let sign_ins = match (untrusted, &kept, here.kubectl) {
        _ if !pool.owned() => SignIns::NotYours,
        (Some(untrusted), _, _) => untrusted,
        (None, None, _) | (None, _, Err(_)) => SignIns::NotAsked,
        (None, Some((cluster, kept)), Ok(kubectl)) => {
            let default = here
                .plane
                .and_then(|root| crate::profiles::current(root).default);
            match crate::pools::cluster_runner_yours(
                here.config,
                name,
                cluster,
                kept,
                &crate::pools::vouched_now,
            ) {
                // One asleep is vouched for by no one, which is no reason to doubt whose it is.
                Err(why) => match cluster
                    .kubectl(kubectl)
                    .within(SIGNING_IN_WITHIN)
                    .all_within(READ_WITHIN)
                    .resting(&kept.claimed.namespace, &kept.claimed.name)
                {
                    Some(crate::clusterpool::Resting::Asleep) => {
                        runner = Runner::Asleep;
                        SignIns::NotAsked
                    }
                    Some(crate::clusterpool::Resting::ComingBack) => SignIns::ComingBack,
                    None => SignIns::CannotTell(crate::shown::short(&why)),
                },
                Ok(judged) => {
                    let mut read = Vec::new();
                    let mut unread = None;
                    for profile in pool.profiles_kept(default.as_deref()) {
                        match crate::pools::cluster_standing(
                            here.config,
                            kubectl,
                            name,
                            &judged,
                            &profile,
                        ) {
                            Ok(standing) => read.push((
                                profile,
                                standing.map_or(Profile::NotKept, Profile::Standing),
                            )),
                            Err(why) => {
                                unread = Some(crate::shown::short(&why));
                                break;
                            }
                        }
                    }
                    unread.map_or(SignIns::Read(read), SignIns::CannotTell)
                }
            }
        }
    };
    Ok(Some(PoolFacts {
        name: name.to_owned(),
        runner,
        sign_ins,
        others: None,
        paired: runners::pool_runner_paired(here.config, name),
        cluster: Some(KeptHere {
            context: pool.context().to_owned(),
            pool: pool.pool().to_owned(),
            owned: pool.owned(),
            mints: pool.mints_in_cluster(),
            pinned: pool.operator().spelled(),
            now: match here.kubectl {
                Ok(kubectl) => crate::pools::pin_now(
                    here.config,
                    &kubectl.clone().within(SIGNING_IN_WITHIN),
                    name,
                    runners::now(),
                ),
                Err(why) => crate::pools::PinNow::Unread(why.to_owned()),
            },
        }),
    }))
}

/// **The Pool step on a cluster** (#4494): with no pool here yet, a Pool of the cluster's to
/// claim a runner of, or one to make there first, and whether its nodes can run one; with one,
/// what it is.
pub(super) fn pool_reading(facts: &Facts) -> Reading {
    let mut reading = pool_itself(facts);
    if facts.pool.is_none() {
        nodes::say(&mut reading, facts.cluster.kernels.as_ref());
    }
    reading
}

fn pool_itself(facts: &Facts) -> Reading {
    if let Some(pool) = &facts.pool {
        if let Some(kept) = &pool.cluster {
            match &kept.now {
                crate::pools::PinNow::Changed { .. } => {
                    return Reading::attention(
                        format!(
                            "Your cluster's pool {} now names another cluster operator key than \
                             the one pinned on this machine, and the pinned key didn't vouch for \
                             it. purlis refuses every link to your runner until you check the \
                             new key with your cluster's admin and pin it.",
                            kept.pool
                        ),
                        action(
                            ActionId::CheckKeyAgain,
                            "Check the new key",
                            "Asks for the key your admin gives you, and pins the pool's new key \
                             only if it is the same.",
                        ),
                    );
                }
                crate::pools::PinNow::OtherCluster => {
                    return Reading::attention(
                        format!(
                            "Your cluster's pool {} now says it is in another cluster than the one \
                             pinned on this machine, so purlis refuses every link to your runner \
                             and pins nothing of it. If your team moved it, remove the pool here \
                             and add it again.",
                            kept.pool
                        ),
                        action(
                            ActionId::RemovePool,
                            "Open Pools",
                            "Opens Settings › Pools, where the pool is removed. Nothing changes \
                             until you press Remove there.",
                        ),
                    );
                }
                crate::pools::PinNow::Holds | crate::pools::PinNow::Unread(_) => {}
            }
        }
        return super::pool_reading(facts);
    }
    if facts.cluster.no_answer {
        return no_answer(&facts.cluster, "which pools it has");
    }
    if facts.cluster.joining
        && facts
            .cluster
            .pools
            .as_ref()
            .is_none_or(|pools| pools.is_empty())
    {
        return Reading::to_do(
            "A pool is a named place your chats run. Your sign-in can't list your team's pools, \
             so type the pool's name your cluster's admin gave you. purlis reads the key it \
             names, for you to check against the one your admin gave you too.",
            action(
                ActionId::AddClusterPool,
                "Read the pool's key",
                "Asks for the key your admin gave you, to check the pool's against. Nothing is \
                 pinned or claimed yet.",
            ),
        );
    }
    match &facts.cluster.pools {
        None => Reading::to_do(
            "A pool is a named place your chats run. On a cluster, each chat's runner is a pod the \
             cluster operator makes from it.",
            None,
        ),
        Some(pools) if pools.is_empty() => Reading::to_do(
            "A pool is a named place your chats run. Your cluster has none yet, so this makes \
             one, from purlis's runner image, and then claims your runner of it.",
            action(
                ActionId::CreateClusterPool,
                "Create the pool",
                "Applies a Pool to the cluster with your own sign-in. Anyone your cluster lets \
                 use it can claim a runner of it.",
            ),
        ),
        Some(_) if settling(facts) > 0 => Reading::attention(
            format!(
                "purlis's policy on claims, which the install just applied, comes into force in \
                 about {} seconds, and a runner claimed before then is refused for good. Add the \
                 pool here is offered then. This checks again by itself.",
                settling(facts)
            ),
            None,
        ),
        Some(pools) => Reading::to_do(
            format!(
                "Your team has {} on this cluster. Adding one here claims a runner of it for you \
                 and pairs it with this machine.",
                match pools.as_slice() {
                    [one] => format!("the pool {one}"),
                    more => format!("these pools: {}", more.join(", ")),
                }
            ),
            action(
                ActionId::AddClusterPool,
                "Add the pool here",
                "Checks the cluster operator key the pool names against the one your admin gave \
                 you, pins it, then claims your runner of it and pairs it with this machine. \
                 Nothing else on the cluster changes.",
            ),
        ),
    }
}

/// How many seconds until a Claim may be made on the chosen cluster: none where it can't be told.
fn settling(facts: &Facts) -> u64 {
    match &facts.cluster.installed {
        Some(Ok(installed)) => installed.claims_in_force_in.unwrap_or(0),
        _ => 0,
    }
}

/// **The Pool a set-up makes in a cluster** (#4494): named `name`, its runners of `image`, by
/// digest. Every other field is the operator's default.
#[must_use]
pub fn pool_definition(name: &str, image: &str) -> String {
    format!(
        "apiVersion: runners.purlis.dev/v1alpha1\n\
         kind: Pool\n\
         metadata:\n  name: {name}\n\
         spec:\n  image: {image}\n"
    )
}

/// **Makes the Pool `name` in the cluster `kubectl` is pointed at**, of runner image `image` by
/// digest, with the person's own sign-in. Refused for a name or an image the cluster would refuse,
/// and for a name that is taken: a pool that is there is never changed, and is said with the one
/// of `kept`, this machine's pools, that uses it.
pub fn create_pool(
    kubectl: &Kubectl,
    name: &str,
    image: &str,
    kept: &[crate::runners::ClusterPool],
) -> Result<(), crate::runners::Refused> {
    use crate::runners::Refused;
    if !crate::clusterpool::is_subdomain(name) {
        return Err(Refused::Other(format!(
            "nothing was made: \"{}\" isn't a pool's name; use lower-case letters, digits, \
             dashes and dots",
            crate::shown::short(name)
        )));
    }
    if !super::install::is_by_digest(image) {
        return Err(Refused::Other(
            "nothing was made: name the runner image by its digest, <repository>@sha256:…".into(),
        ));
    }
    // Looked for first, so "nothing was made" is said only where nothing was asked to be.
    if let Some(there) = pool_there(kubectl, name) {
        return Err(Refused::Other(taken(name, &there, kept)));
    }
    let why = match kubectl.asked(&["create", "-f", "-"], Some(&pool_definition(name, image))) {
        Ok(answer) if answer.ok => return Ok(()),
        // Somebody else made it since the look: this create made nothing.
        Ok(answer)
            if answer.said.contains("(AlreadyExists)")
                && let Some(there) = pool_there(kubectl, name) =>
        {
            return Err(Refused::Other(taken(name, &there, kept)));
        }
        Ok(answer) if answer.said.contains("(AlreadyExists)") => {
            return Err(Refused::Other(format!(
                "nothing was made: {}",
                crate::shown::short(&answer.said)
            )));
        }
        Ok(answer) => format!(
            "the cluster didn't take the pool: {}",
            crate::shown::short(&answer.said)
        ),
        Err(why) => why.to_string(),
    };
    // A create whose answer was lost, or that was ended, may have been taken all the same.
    let kubectl = kubectl.clone().finishing();
    Err(Refused::Other(if pool_there(&kubectl, name).is_some() {
        format!(
            "{}. The cluster has a pool named {name} now, which this may have made. Look at it \
             before you use it or choose another name.",
            why.trim_end_matches('.')
        )
    } else {
        why
    }))
}

/// The cluster's Pool `name`, where there is one and it may be read.
fn pool_there(kubectl: &Kubectl, name: &str) -> Option<serde_json::Value> {
    let answer = kubectl
        .asked(
            &[
                "get",
                DEFINITIONS[0],
                name,
                "--ignore-not-found",
                "--output",
                "json",
            ],
            None,
        )
        .ok()
        .filter(|answer| answer.ok)?;
    serde_json::from_str(&answer.printed).ok()
}

/// That the pool `there` has the name already, and whose it is as far as that can be read: a Pool
/// says its image and its cluster, and not who made it.
fn taken(name: &str, there: &serde_json::Value, kept: &[crate::runners::ClusterPool]) -> String {
    let said = |at: &str| there.pointer(at).and_then(serde_json::Value::as_str);
    let ours = said("/status/cluster").and_then(|cluster| {
        kept.iter()
            .find(|pool| pool.pool() == name && pool.pin().is_ok_and(|pin| pin.cluster == cluster))
    });
    let whose = if let Some(ours) = ours {
        format!("Your pool {} on this machine uses it", ours.name())
    } else {
        // Its cluster is what tells it from a pool of the same name elsewhere.
        let none = if said("/status/cluster").is_some() {
            "No pool on this machine uses it"
        } else {
            "It doesn't say its cluster yet, so purlis can't tell whether a pool on this machine \
             uses it"
        };
        said("/spec/image").map_or_else(
            || none.to_owned(),
            |image| format!("{none}. Its runners are of {}", crate::shown::short(image)),
        )
    };
    format!(
        "nothing was made: the cluster has a pool named {name} already, and it was left as it \
         is. {whose}. Choose another name, or use that pool."
    )
}

/// **What making the agent's tokens in the cluster takes, by hand** (#4494, B on #4469): the
/// App's own key, made on GitHub by the admin for this cluster, never a vault's.
fn minting_by_hand(on: &str, pool: &str) -> String {
    format!(
        "# Opt-in: the cluster mints the agent's GitHub App tokens, so chats go on while this\n\
         # machine is away. Make a key for the App on GitHub for this cluster alone; no vault's\n\
         # key ever moves here. docs/cluster-operator.md, \"Minting GitHub App tokens in the\n\
         # cluster\", has the Role a plain install adds for it.\n\
         kubectl{on} --namespace {SYSTEM_NAMESPACE} create secret generic agent-app \\\n  \
         --from-literal=app=<the App's client id> --from-file=key=<the key GitHub gave you>.pem\n\
         kubectl{on} annotate pools.runners.purlis.dev {pool} --overwrite \\\n  \
         runners.purlis.dev/forge-writer=\"$(kubectl{on} auth whoami -o jsonpath='{{.status.userInfo.username}}')\"\n\
         kubectl{on} patch pools.runners.purlis.dev {pool} --type merge \\\n  \
         -p '{{\"spec\":{{\"forge\":{{\"appKeySecretRef\":{{\"name\":\"agent-app\"}},\"repos\":[\"<owner>/*\"],\"mintInCluster\":true}}}}}}'"
    )
}

#[cfg(test)]
mod tests;
