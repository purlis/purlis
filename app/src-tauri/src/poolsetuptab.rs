// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The commands of a new pool's setup**, in Settings › Pools (spec #4469, #4480): what
//! `purlis_core::poolsetup` answers, as the window reads it, and the choices the person makes
//! there. Reading changes nothing here; each change happens on its own button.

use crate::dockerpools::PoolAdding;
use crate::planes::{PlaneId, Planes};

/// One step's next action.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupAction {
    pub id: String,
    pub label: String,
    pub does: String,
    pub command: Option<String>,
    pub url: Option<String>,
}

/// A step by hand: the exact commands, and what running them means (#4481).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupSee {
    pub note: String,
    pub text: String,
}

/// One line of what a step checks (#4483): `ok`, `missing`, `todo`, `skip` or `warn`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupCheck {
    /// What it checks: `cluster`, `chat`, `signins`, `identity`, `link` or `network`.
    pub about: String,
    pub verdict: String,
    pub title: String,
    pub more: Option<String>,
    /// How long the check took, in milliseconds, once it was done (#7191). None where it wasn't
    /// timed.
    pub took_ms: Option<u32>,
    /// Where it has taken over thirty seconds: what it is waiting on and why (#7191).
    pub waiting_on: Option<String>,
}

#[cfg(unix)]
impl PoolSetupCheck {
    pub fn of(check: &purlis_core::poolsetup::Check) -> PoolSetupCheck {
        PoolSetupCheck {
            about: word(&check.about),
            verdict: word(&check.verdict),
            title: check.title.clone(),
            more: check.more.clone(),
            took_ms: check.took_ms,
            waiting_on: check.waiting_on.clone(),
        }
    }
}

/// One step as it stands.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupStep {
    pub id: String,
    pub name: String,
    pub state: String,
    pub line: Option<String>,
    pub findings: Vec<String>,
    pub next: Option<PoolSetupAction>,
    pub skippable: bool,
    pub see: Option<PoolSetupSee>,
    pub checks: Vec<PoolSetupCheck>,
    /// How long the step took, in milliseconds, where it was timed (#7191): the rail shows it.
    pub took_ms: Option<u32>,
    /// A second way on, beside `next`: on Where, the other kind (ADR 0123 §6).
    pub other: Option<PoolSetupAction>,
    /// The machine, on Connect (#6266).
    pub machine: Option<PoolSetupMachine>,
    /// What a finding is, by its key (`pool-pin-changed`, `plain-tcp`, …).
    pub cause: Option<String>,
    /// The choice purlis didn't recommend, where there is one (Where's other place, #4492).
    pub also: Option<PoolSetupAction>,
    /// Install's parts, each with its own button (#4493).
    pub parts: Vec<PoolSetupPart>,
    /// The words for the person's cluster's admin (#4496), where doctor shows they can't
    /// install. Held free of secrets by the core.
    pub admin: Option<String>,
    /// How the step is undone by hand, never by a button: uninstalling from a cluster.
    pub undo: Option<PoolSetupSee>,
    /// What Set up Docker on another machine, or Connect again, opens Connect with (#6268).
    pub prefill: Option<PoolSetupPrefill>,
    /// The forge host Forge sign-in signs in to (#8244), where the person is signed out there.
    pub forge: Option<PoolSetupForge>,
}

/// **A forge host to sign in to** (#8244): its kind (`github`, `gitlab`), its host, and whether it
/// has a browser sign-in; where it has none, the window signs in with a token.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupForge {
    pub kind: String,
    pub host: String,
    pub browser: bool,
}

/// **A machine to open Connect with** (#6268): its route, and the Docker context it was read
/// from, where it was read from one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PoolSetupPrefill {
    pub route: String,
    pub context: Option<String>,
}

/// A host key, as Connect shows it (#6266).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupKey {
    pub algorithm: String,
    pub fingerprint: String,
}

/// The machine of a pool on another machine, as Connect shows it (#6266).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupMachine {
    pub route: Option<String>,
    /// The key file the route signs in with, where a Podman connection names one (#6269).
    pub identity: Option<String>,
    pub host: Option<String>,
    /// The key it showed at Connect to, to confirm.
    pub key: Option<PoolSetupKey>,
    /// Whether the person's own ssh knows that key for it; null where it knows none.
    pub known: Option<bool>,
    /// The key trusted for it.
    pub trusted: Option<PoolSetupKey>,
    /// The key it shows now, where that isn't the one trusted.
    pub now: Option<PoolSetupKey>,
    /// The engine's id trusted for it.
    pub engine: Option<String>,
    /// **Over Docker's TLS API** (#6267): `tls` for a `tcp://` machine, `ssh` otherwise.
    pub over: String,
    /// The TLS files named under Options.
    pub tls: Option<PoolSetupTlsFiles>,
    /// The CA read at Connect to, to confirm.
    pub ca: Option<PoolSetupCa>,
    /// The CA's fingerprint trusted for it.
    pub trusted_ca: Option<String>,
    /// The fingerprint the CA file holds now, where that isn't the one trusted.
    pub ca_now: Option<String>,
    /// The Docker context the route was read from (#6268).
    pub context: Option<String>,
    /// **Who can sign in to it, as the person answered** (#6271, ADR 0123 §5): only they, and
    /// people they trust with their logins (`true`), or others might, or they're not sure.
    #[specta(optional)]
    pub owned: Option<bool>,
    /// **The pin trusted, as purlis keeps it** (#6271): handed back with an answer of who can
    /// sign in, which is refused where the machine was trusted again since.
    #[specta(optional)]
    pub pin: Option<String>,
    /// **Which of doctor's checks of the engine passed, last it ran there** (#6272): by the cause
    /// each would fail with (`unconfined`, `unsupported-architecture`, `image-unreachable`,
    /// `disk-full`). No other line of them reads as passed.
    #[specta(optional)]
    pub checked: Option<Vec<String>>,
    /// That doctor couldn't measure Docker's disk there, which holds nothing up (#6272).
    #[specta(optional)]
    pub disk_unmeasured: Option<bool>,
    /// **How long each of those checks took**, by cause, and what a slow one waits on (#7191).
    #[specta(optional)]
    pub took: Option<Vec<PoolSetupCheckTook>>,
}

/// One check of the machine's engine, timed (#7191): by its cause, in milliseconds where it is
/// done, with what it waits on and why where it has taken past thirty seconds.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupCheckTook {
    pub cause: String,
    pub took_ms: Option<u32>,
    pub waiting_on: Option<String>,
}

/// The TLS files named for a `tcp://` machine, as Connect's Options show them (#6267).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupTlsFiles {
    pub ca: String,
    pub cert: String,
    pub key: Option<String>,
    pub key_vault: Option<String>,
    pub key_name: Option<String>,
}

/// A CA, as Connect shows it to confirm (#6267).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupCa {
    pub fingerprint: String,
    pub subject: Option<String>,
    pub file: String,
}

/// One part of a cluster's install (#4493): `upstream`, `definitions`, `signing-key` or
/// `operator`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupPart {
    pub id: String,
    pub name: String,
    pub done: bool,
    pub line: String,
    pub next: Option<PoolSetupAction>,
}

/// The kubeconfig's contexts, by name alone, for Where's Options on a cluster (#4492).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupContexts {
    pub names: Vec<String>,
    pub recommended: Option<String>,
    pub chosen: Option<String>,
    /// The chosen cluster's Pools, by name, where its operator runs (#4494).
    pub pools: Vec<String>,
    /// The one kubeconfig file the contexts are read from (#7192): the one chosen, else the
    /// home's `.kube/config` where it exists. Its path, nothing of what is in it.
    pub kubeconfig: Option<String>,
    /// Whether the person joins their team's install (#4495): the key is then confirmed by
    /// pasting the one their admin gave them.
    pub joining: bool,
    /// The cluster operator key a kept cluster pool pinned here (#4495).
    pub pinned: Option<String>,
    /// Whether its Pool names a key now that the pin never vouched for (#4495). The key itself
    /// isn't sent: it is shown only once the key pasted from the admin matched it.
    pub key_changed: bool,
    /// The program the chosen context signs in with, where the person hasn't said yes to it:
    /// nothing is asked of the cluster until they do.
    pub signs_in: Option<crate::clusterpools::SignInProgram>,
}

/// What the tab draws.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupShown {
    /// The kind of pool this setup makes: `docker`, `cluster` (#4492) or `remote-docker` (#6266).
    pub kind: String,
    /// The pool this setup made.
    pub pool: Option<String>,
    /// The name typed on the Pool step, for the box to hold.
    pub name: Option<String>,
    /// The step the person has reached.
    pub at: Option<String>,
    pub steps: Vec<PoolSetupStep>,
    /// The pool was made by hand under the name typed, and purlis noticed (#4481).
    pub noticed: bool,
    /// Pools this machine keeps that this setup isn't on.
    pub others: Vec<String>,
    /// The name a new pool is recommended, which no pool here has (#6256).
    pub recommended: String,
    pub contexts: PoolSetupContexts,
    /// **The pool's state, where there is one to say** (#7191): the status bar's. A failed add
    /// keeps the pool, `refused`, with its reason. Remote trains A's `RemoteState` replaces what
    /// reads this once it is on `main`.
    #[specta(optional)]
    pub pool_state: Option<PoolSetupPoolState>,
    /// **The machine the pool's runner is on, or is made on** (#9925): `this Mac` (or `this
    /// machine`), or the host of a pool on another machine, for the Pool step to name.
    #[specta(optional)]
    pub machine: Option<String>,
    /// **The draft these answers are in** (ADR 0144), which the window names in what it asks for
    /// next, so a press never lands in a draft started since. None where nothing is chosen yet.
    #[specta(optional)]
    pub draft: Option<String>,
    /// **Pools being set up whose file can't be read** (ADR 0144): each stops nothing else.
    #[specta(optional)]
    pub not_read: Option<Vec<PoolSetupNotRead>>,
}

/// A pool being set up whose file can't be read (ADR 0144): the file, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupNotRead {
    pub file: String,
    pub why: String,
}

/// **A pool's state, as the status bar reads it** (#7191): `unreachable`, `refused`,
/// `host-key-changed`, `runner-gone` or `pool-forgotten`, with the reason of a refusal.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupPoolState {
    pub pool: String,
    pub state: String,
    pub reason: Option<String>,
}

/// What the Pool step's button did: nothing made, and why, where a team's image breaks the
/// contract; none where the pool was made.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupCreated {
    pub breaks: Vec<String>,
}

/// A core value's word, as it serializes.
#[cfg(unix)]
fn word(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|said| said.as_str().map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(unix)]
fn action_shown(next: &purlis_core::poolsetup::Action) -> PoolSetupAction {
    PoolSetupAction {
        id: word(&next.id),
        label: next.label.clone(),
        does: next.does.clone(),
        command: next.command.clone(),
        url: next.url.clone(),
    }
}

/// What the core answered, as the window takes it.
#[cfg(unix)]
pub fn shown(found: purlis_core::poolsetup::Resumed) -> PoolSetupShown {
    let purlis_core::poolsetup::Resumed {
        setup,
        name,
        noticed,
        recommended,
        draft,
        not_read,
    } = found;
    let key = |key: &purlis_core::poolsetup::connecting::KeyShown| PoolSetupKey {
        algorithm: key.algorithm.clone(),
        fingerprint: key.fingerprint.clone(),
    };
    PoolSetupShown {
        draft,
        not_read: Some(
            not_read
                .into_iter()
                .map(|one| PoolSetupNotRead {
                    file: one.path.display().to_string(),
                    why: one.why,
                })
                .collect(),
        ),
        machine: Some(setup.machine.clone()),
        pool: setup.pool.clone(),
        name,
        noticed,
        recommended,
        others: setup.others.clone(),
        kind: word(&setup.kind),
        pool_state: setup.pool_state.as_ref().map(|status| PoolSetupPoolState {
            pool: status.pool.clone(),
            state: status.state.word().to_owned(),
            reason: status.state.reason().map(str::to_owned),
        }),
        contexts: PoolSetupContexts {
            names: setup.contexts.names.clone(),
            recommended: setup.contexts.recommended.clone(),
            chosen: setup.contexts.chosen.clone(),
            pools: setup.contexts.pools.clone(),
            kubeconfig: setup.contexts.kubeconfig.clone(),
            joining: setup.contexts.joining,
            pinned: setup.contexts.pinned.clone(),
            key_changed: setup.contexts.named_now.is_some(),
            signs_in: setup.contexts.asks.as_ref().map(Into::into),
        },
        at: setup.at.as_ref().map(word),
        steps: setup
            .steps
            .iter()
            .map(|step| PoolSetupStep {
                id: word(&step.id),
                name: step.name.to_owned(),
                state: word(&step.state),
                line: step.line.clone(),
                findings: step.findings.clone(),
                next: step.next.as_ref().map(action_shown),
                also: step.also.as_ref().map(action_shown),
                parts: step
                    .parts
                    .iter()
                    .map(|part| PoolSetupPart {
                        id: word(&part.id),
                        name: part.name.to_owned(),
                        done: part.done,
                        line: part.line.clone(),
                        next: part.next.as_ref().map(action_shown),
                    })
                    .collect(),
                admin: step.admin.clone(),
                forge: step.forge.as_ref().map(|forge| PoolSetupForge {
                    kind: word(&forge.kind),
                    host: forge.host.clone(),
                    browser: forge.browser,
                }),
                undo: step.undo.as_ref().map(|undo| PoolSetupSee {
                    note: undo.note.clone(),
                    text: undo.text.clone(),
                }),
                other: step.other.as_ref().map(action_shown),
                machine: step.machine.as_ref().map(|machine| PoolSetupMachine {
                    route: machine.route.clone(),
                    identity: machine.identity.clone(),
                    host: machine.host.clone(),
                    key: machine.key.as_ref().map(key),
                    known: machine.known,
                    trusted: machine.trusted.as_ref().map(key),
                    now: machine.now.as_ref().map(key),
                    engine: machine.engine.clone(),
                    over: machine.over.to_owned(),
                    tls: machine.tls.as_ref().map(|tls| PoolSetupTlsFiles {
                        ca: tls.ca.clone(),
                        cert: tls.cert.clone(),
                        key: tls.key.clone(),
                        key_vault: tls.key_vault.clone(),
                        key_name: tls.key_name.clone(),
                    }),
                    ca: machine.ca.as_ref().map(|ca| PoolSetupCa {
                        fingerprint: ca.fingerprint.clone(),
                        subject: ca.subject.clone(),
                        file: ca.file.clone(),
                    }),
                    trusted_ca: machine.trusted_ca.clone(),
                    ca_now: machine.ca_now.clone(),
                    context: machine.context.clone(),
                    owned: Some(machine.owned),
                    pin: machine.pin.clone(),
                    checked: Some(
                        machine
                            .checked
                            .iter()
                            .map(|cause| (*cause).to_owned())
                            .collect(),
                    ),
                    disk_unmeasured: Some(machine.disk_unmeasured),
                    took: Some(
                        machine
                            .took
                            .iter()
                            .map(|one| PoolSetupCheckTook {
                                cause: one.cause.to_owned(),
                                took_ms: one.took_ms,
                                waiting_on: one.waiting_on.clone(),
                            })
                            .collect(),
                    ),
                }),
                prefill: step.prefill.as_ref().map(|prefill| PoolSetupPrefill {
                    route: prefill.route.clone(),
                    context: prefill.context.clone(),
                }),
                cause: step.cause.map(str::to_owned),
                skippable: step.skippable,
                see: step.see.as_ref().map(|see| PoolSetupSee {
                    note: see.note.clone(),
                    text: see.text.clone(),
                }),
                checks: step.checks.iter().map(PoolSetupCheck::of).collect(),
                // The rail's time: what the step's own timed checks took, together.
                took_ms: purlis_core::poolsetup::timing::added(
                    step.checks.iter().map(|check| check.took_ms),
                ),
            })
            .collect(),
    }
}

#[cfg(unix)]
fn config_root() -> Result<std::path::PathBuf, String> {
    purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine to keep a pool in.".to_owned())
}

/// **Each step's state, read now**: the pool this setup made, else a new one's.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PoolSetupShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup", "reading Pool setup", move || {
            use purlis_core::dockerpool::Docker;
            use purlis_core::poolsetup::{self, Here};
            let config = config_root()?;
            let docker = poolsetup::docker_here();
            let kubectl = poolsetup::cluster::kubectl_here();
            let here = Here {
                config: &config,
                plane: Some(&root),
                docker: docker.as_ref(),
                engine: Docker::engine_on_this_machine(),
                kubectl: kubectl.as_ref().map_err(String::as_str),
            };
            Ok(shown(
                poolsetup::resumed(&here).map_err(|why| why.to_string())?,
            ))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Forget the pool an add refused** (#7191), from the status bar: no pool was made, so the
/// refusal Pool setup keeps is all there is to forget. Nothing on any machine is touched.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_forget_refused() -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_forget_refused",
            "forgetting the refused pool",
            move || {
                purlis_core::poolsetup::declined::forget_kept(&config_root()?)
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Try now** (#7191), on the status bar of a pool that can't be reached: every failing forward
/// is tried again at once, not after its wait (the forward's own retry, as Check again does
/// first), and the pool is read again. It runs no doctor: that is Check pool's.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_try_now(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PoolSetupShown, String> {
    purlis_core::sshroute::pool::look_again();
    pool_setup(planes, plane).await
}

/// **Where pool `pool`'s link stands now** (#7865 part 1), for the status bar's strip: what
/// `purlis pool status` says, read from the links this window keeps. It reaches no machine, so the
/// tab may ask it each second.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_standing(pool: String) -> Result<PoolSetupStanding, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_standing",
            "reading where a pool's link stands",
            move || standing_under(&config_root()?, &pool),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = pool;
        Err("Pool setup is not on this system yet.".to_owned())
    }
}

/// [`pool_setup_standing`]'s read, under the config home `config`: this machine's for the
/// command, a test's own for the spawn-count gate (#8972), since a fenced test build refuses
/// this machine's. The command asks it through its door; this is the work alone.
#[cfg(unix)]
pub(crate) fn standing_under(
    config: &std::path::Path,
    pool: &str,
) -> Result<PoolSetupStanding, String> {
    crate::poolstatus::answer(config, crate::poolstatus::kept(), pool)
        .map(|standing| PoolSetupStanding::of(&standing))
}

/// **Where a pool's link stands, as the status bar's strip reads it** (#7865): the core's
/// [`purlis_core::poolstatus::Standing`], in words of its fixed sets and numbers alone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupStanding {
    /// `linked`, `connecting`, `unreachable`, `refused`, `host-key-changed`, `key-changed`,
    /// `runner-gone` or `not-linked`.
    pub state: String,
    /// Why the last try failed, as its step line says it.
    pub cause: Option<String>,
    /// The tries since the link was last up that failed.
    pub attempt: u32,
    /// How long until the next try, where one is due.
    pub next_try_in_ms: Option<u32>,
    /// The last link's steps, `link_dial` last.
    pub last_link: Vec<PoolSetupStepTime>,
    /// The round trip the link's last answered ping measured.
    pub rtt_ms: Option<u32>,
    /// What the window's last check of the pool's machine found: a cause word, or `passed`.
    pub last_found: Option<String>,
}

/// One step of a pool's last link, and how long it took.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupStepTime {
    /// The step's name, as the step contract says it (`link_dial`).
    pub step: String,
    /// `done`, `refused`, `cancelled` or `gave_up`.
    pub outcome: String,
    pub ms: u32,
}

impl PoolSetupStanding {
    #[cfg(unix)]
    fn of(standing: &purlis_core::poolstatus::Standing) -> PoolSetupStanding {
        PoolSetupStanding {
            state: word(&standing.state),
            cause: standing.cause.clone(),
            attempt: standing.attempt,
            next_try_in_ms: standing.next_try_in_ms.map(small),
            last_link: standing
                .last_link
                .iter()
                .map(|took| PoolSetupStepTime {
                    step: took.step.clone(),
                    outcome: took.outcome.clone(),
                    ms: small(took.ms),
                })
                .collect(),
            rtt_ms: standing.rtt_ms.map(small),
            last_found: standing.last_found.clone(),
        }
    }
}

/// **Check again** (#6266, #6272): [`pool_setup`], with every pool on another machine whose
/// forward has been failing tried again and looked at again now, not after its wait, and, for a
/// pool on another machine, every check of doctor's run on it (ADR 0123 §7), as `purlis pool
/// doctor` runs them.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_check_again(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PoolSetupShown, String> {
    purlis_core::sshroute::pool::look_again();
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_check_again", "checking the pool", move || {
            use purlis_core::dockerpool::Docker;
            use purlis_core::poolsetup::{self, Here};
            let config = config_root()?;
            let docker = poolsetup::docker_here();
            let kubectl = poolsetup::cluster::kubectl_here();
            let here = Here {
                config: &config,
                plane: Some(&root),
                docker: docker.as_ref(),
                engine: Docker::engine_on_this_machine(),
                kubectl: kubectl.as_ref().map_err(String::as_str),
            };
            Ok(shown(
                poolsetup::doctored(&here).map_err(|why| why.to_string())?,
            ))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps that the person chose Docker on Where.** Nothing else changes.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_choose_docker() -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_choose_docker", "keeping your choice", || {
            purlis_core::poolsetup::choose_kind(
                &config_root()?,
                purlis_core::poolsetup::Kind::Docker,
            )
            .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps that the person chose Docker on another machine on Where** (#6266). Nothing else
/// changes, here or there.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_choose_remote_docker() -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_choose_remote_docker",
            "keeping your choice",
            || {
                purlis_core::poolsetup::choose_kind(
                    &config_root()?,
                    purlis_core::poolsetup::Kind::RemoteDocker,
                )
                .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps that the person chose their team's cluster on Where**, through kubeconfig context
/// `context` (#4492): its name alone. Nothing on the cluster changes. With no context, only the
/// kind is kept, as Add a cluster pool… opens Pool setup: Where then recommends a context.
/// `kubeconfig` is the one file the context is read from (#7192): a path, never `KUBECONFIG`'s
/// list; none is kubectl's default.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_choose_cluster(
    context: Option<String>,
    kubeconfig: Option<String>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_choose_cluster",
            "keeping your choice",
            move || {
                use purlis_core::poolsetup::{self, Kind};
                let config = config_root()?;
                if let Some(context) = context {
                    // Empty is kubectl's default file; `~/` is the home, as the field's hint says.
                    let file = kubeconfig
                        .as_deref()
                        .map(str::trim)
                        .filter(|typed| !typed.is_empty())
                        .map(|typed| {
                            match (
                                typed.strip_prefix("~/"),
                                purlis_core::envvar::var_os("HOME"),
                            ) {
                                (Some(rest), Some(home)) => {
                                    std::path::PathBuf::from(home).join(rest)
                                }
                                _ => std::path::PathBuf::from(typed),
                            }
                        });
                    let file = file.as_deref();
                    return poolsetup::choose_cluster_in(&config, file, &context)
                        .map_err(|why| why.to_string());
                }
                poolsetup::choose_kind(&config, Kind::Cluster).map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (context, kubeconfig);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps the folder a kubeconfig's credential plugin is in** (#7192), named where purlis found
/// it in none of the usual install folders. Only that folder is added to the commands purlis runs
/// for the cluster.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_plugin_folder(folder: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_plugin_folder",
            "keeping the folder",
            move || {
                let config = config_root()?;
                let home = purlis_core::envvar::var_os("HOME").map(std::path::PathBuf::from);
                purlis_core::poolsetup::choose_plugin_folder_typed(
                    &config,
                    &folder,
                    home.as_deref(),
                )
                .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps the machine picked or typed on Connect**, or forgets it (#6266). It contacts
/// nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_machine(
    route: Option<String>,
    identity: Option<String>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_machine", "keeping your choice", move || {
            purlis_core::poolsetup::choose_machine(
                &config_root()?,
                route.as_deref(),
                identity.as_deref().map(std::path::Path::new),
            )
            .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (route, identity);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **The pin the window was shown, as it hands it back** (#6271): one that does not read is no
/// pin, so a mark given for it is refused.
pub(crate) fn shown_pin(pin: &str) -> serde_json::Value {
    serde_json::from_str(pin).unwrap_or(serde_json::Value::Null)
}

/// **Keeps who the person said can sign in to the machine Connect trusted** (#6271, ADR 0123 §5):
/// only they, and people they trust with their logins (`owned`), or others might, for `pin`, the
/// pin the window showed. The window's alone (`ui::WINDOW_ONLY`): it is what lets the pool's
/// runner receive vault values. A pool
/// already made is marked on its row instead (`set_remote_pool_owned`).
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_choose_owned(owned: bool, pin: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_choose_owned",
            "keeping your answer",
            move || {
                purlis_core::poolsetup::choose_owned(&config_root()?, owned, &shown_pin(&pin))
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (owned, pin);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Applies one part of a cluster's install** (#4493), on that part's own button: `upstream`,
/// `definitions`, `signing-key` or `operator`, to the cluster chosen on Where, with the person's
/// own kubectl and sign-in.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_install(part: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_install",
            "installing on your cluster",
            move || {
                use purlis_core::poolsetup::{self, install::PartId};
                let part: PartId = serde_json::from_value(serde_json::Value::String(part.clone()))
                    .map_err(|_| format!("there is no part of the install called {part}"))?;
                let kubectl = poolsetup::cluster::kubectl_here()?;
                poolsetup::install_part(&config_root()?, &kubectl, part)
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = part;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Makes the Pool `name` in the cluster chosen on Where** (#4494), of runner image `image` by
/// digest, on the Pool step's own button, with the person's own kubectl and sign-in.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_cluster_pool(name: String, image: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_cluster_pool",
            "making a pool in your cluster",
            move || {
                use purlis_core::poolsetup;
                let kubectl = poolsetup::cluster::kubectl_here()?;
                poolsetup::create_cluster_pool(&config_root()?, &kubectl, &name, &image)
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (name, image);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **The machines the person's SSH settings name**, for Connect to offer (#6266). It contacts
/// nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_ssh_hosts() -> Result<Vec<String>, String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_ssh_hosts", "reading your SSH hosts", || {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            Ok(purlis_core::sshroute::hosts_here(home.as_deref()))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// A connection of Podman's own, as Connect offers it (#6269): its name, the route to that
/// machine's Podman socket, and the key file it signs in with, where it names one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupPodmanConnection {
    pub name: String,
    pub route: String,
    pub identity: Option<String>,
}

/// **The person's Podman connections** (`podman system connection list`), for Connect to offer
/// (#6269). It contacts no machine: this machine's `podman` lists what it keeps.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_podman_connections() -> Result<Vec<PoolSetupPodmanConnection>, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_podman_connections",
            "reading your Podman connections",
            || {
                Ok(purlis_core::sshroute::podman_connections_here()
                    .into_iter()
                    .map(|one| PoolSetupPodmanConnection {
                        name: one.name,
                        route: one.route.spelled(),
                        identity: one.route.identity().map(|path| path.display().to_string()),
                    })
                    .collect())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **A context of the person's Docker, as Connect offers it** (#6268): its name, whether it is
/// the one their `docker` uses now, and what its endpoint was read into: `over` `ssh` or `tls`
/// with its `route`, `here` for a socket on this machine (the local kind), or `refused` with
/// why purlis doesn't use it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupDockerContext {
    pub name: String,
    pub current: bool,
    pub over: String,
    pub route: Option<String>,
    pub refused: Option<String>,
}

/// **The person's Docker contexts** (`docker context ls`, then `docker context inspect`), for
/// Connect to offer (#6268). It contacts no machine: this machine's `docker` lists what it keeps.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_docker_contexts() -> Result<Vec<PoolSetupDockerContext>, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_docker_contexts",
            "reading your Docker contexts",
            || {
                use purlis_core::dockercontext::Endpoint;
                let Some(docker) = purlis_core::poolsetup::docker_here() else {
                    return Ok(Vec::new());
                };
                Ok(purlis_core::dockercontext::contexts_here(docker.program())
                    .into_iter()
                    .map(|one| {
                        let route = one.endpoint.route();
                        let (over, refused) = match &one.endpoint {
                            Endpoint::Here => ("here", None),
                            Endpoint::Ssh(_) => ("ssh", None),
                            Endpoint::Tls { .. } => ("tls", None),
                            Endpoint::Refused(why) => ("refused", Some(why.clone())),
                        };
                        PoolSetupDockerContext {
                            name: one.name,
                            current: one.current,
                            over: over.to_owned(),
                            route,
                            refused,
                        }
                    })
                    .collect())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps the Docker context `name` picked on Connect** (#6268, ADR 0123 §2): read again now,
/// once, into the route its endpoint names, its TLS files and its name; a context on this
/// machine's own socket chooses the local kind. It contacts nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_docker_context(name: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_docker_context",
            "keeping your choice",
            move || keep_docker_context(&config_root()?, &name),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = name;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// [`pool_setup_docker_context`], on the machine's `config`.
#[cfg(unix)]
fn keep_docker_context(config: &std::path::Path, name: &str) -> Result<(), String> {
    let docker = purlis_core::poolsetup::docker_here()
        .ok_or_else(|| "purlis found no docker on this machine.".to_owned())?;
    let contexts = purlis_core::dockercontext::contexts_here(docker.program());
    let context = contexts
        .iter()
        .find(|one| one.name == name)
        .ok_or_else(|| {
            format!(
                "Your Docker has no context named {} now. Pick it again from the list.",
                purlis_core::shown::short(name)
            )
        })?;
    purlis_core::poolsetup::choose_docker_context(config, context).map_err(|why| why.to_string())
}

/// **Keep the pool as it is** (#6268, ADR 0123 §7): pool `pool` stays on its route, and forgets
/// the Docker context it was read from, so doctor stops comparing them.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_keep_pool_as_it_is(pool: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_keep_pool_as_it_is",
            "keeping the pool as it is",
            move || {
                purlis_core::runners::forget_docker_context(&config_root()?, &pool)
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = pool;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Pins the cluster pool `pool`'s key again** (#4495), on the Pool step's own press: the key its
/// Pool names now, only where it is `key`, the one the person pasted from their cluster's admin.
/// Anything else pins nothing ([`purlis_core::pools::pin_again`]).
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_pin_again(pool: String, key: String) -> Result<(), String> {
    crate::answer(
        "pool_setup_pin_again",
        "pinning the cluster operator's key",
        move || {
            let config = config_root()?;
            let kubectl = crate::clusterpools::kubectl(&config)?;
            purlis_core::pools::pin_again(&config, &kubectl, &pool, &key)
                .map_err(|why| crate::devices::shown_safely(&why.to_string()))
        },
    )
    .await
}

/// **Get help** on Pool setup's step `step` (#4497): a chat on the project's default profile, at
/// the project's root, started on the core's message about the step and `error`, the words the
/// window showed where a press failed. Only under the project's sandbox, where no chat changes a
/// pool; fixes stay the person's, in Pool setup. The window's alone (`WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_get_help(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    step: String,
    error: Option<String>,
    columns: u16,
    rows: u16,
) -> Result<crate::savefix::Fixing, String> {
    let held = planes.held(&plane)?;
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_get_help",
            "starting a chat to help with Pool setup",
            move || {
                use purlis_core::dockerpool::Docker;
                use purlis_core::poolsetup::{self, Here, StepId};
                let step: StepId = serde_json::from_value(serde_json::Value::String(step.clone()))
                    .map_err(|_| {
                        format!(
                            "Pool setup has no step called {}",
                            purlis_core::shown::short(&step)
                        )
                    })?;
                let root = held.root().to_path_buf();
                let config = config_root()?;
                let docker = poolsetup::docker_here();
                let kubectl = poolsetup::cluster::kubectl_here();
                let here = Here {
                    config: &config,
                    plane: Some(&root),
                    docker: docker.as_ref(),
                    engine: Docker::engine_on_this_machine(),
                    kubectl: kubectl.as_ref().map_err(String::as_str),
                };
                let setup = poolsetup::resumed(&here)
                    .map_err(|why| why.to_string())?
                    .setup;
                let prompt = poolsetup::help::opening(&setup, step, error.as_deref())
                    .map_err(|why| why.to_string())?;
                let label = poolsetup::help::label(step);
                let (profile, _kind) =
                    crate::curation::default_profile(&root, "no chat was started to help")?;
                let started = crate::curation::start_sent(
                    &held,
                    crate::curation::ChatTyped {
                        profile,
                        persona: None,
                        cwd: root.clone(),
                        label: label.clone(),
                        prompt,
                        then_a_space: false,
                        starts_runs: None,
                        studio: None,
                        skill: None,
                    },
                    purlis_core::engine::Size { columns, rows },
                    crate::curation::SentFor::PoolSetupHelp,
                )?;
                Ok(crate::savefix::Fixing {
                    session: started.session,
                    name: started.name,
                    label,
                    persona: None,
                    harness: started.ready.declaration().map(|d| d.name.clone()),
                    workspace: None,
                    existing: false,
                })
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (held, step, error, columns, rows);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps that the person sent Send to your admin's words** (#4496), about the cluster chosen
/// on Where, from the project `plane` the tab is in: Check the cluster then waits for their
/// admin, across a close, and is checked again by itself. Nothing is sent anywhere by purlis.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_ask_admin(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<(), String> {
    // The project as the registry holds it, never a path the caller names (charter-app#127).
    let project = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_ask_admin",
            "keeping that you asked your admin",
            move || {
                purlis_core::poolsetup::admin::asked(&config_root()?, Some(&project), seconds_now())
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = project;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Forgets that the person waits for their admin** (#4496): Stop waiting, or the ready Ask
/// answered.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_stop_waiting(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(unix)]
    {
        let forgot = crate::answer(
            "pool_setup_stop_waiting",
            "forgetting that you asked your admin",
            move || {
                purlis_core::poolsetup::admin::forget(&config_root()?)
                    .map_err(|why| why.to_string())
            },
        )
        .await;
        let _ = tauri::Emitter::emit(&app, POOL_SETUP_READY, ());
        forgot
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// Now, in seconds since the epoch.
#[cfg(unix)]
fn seconds_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The event every window hears when Pool setup's ready Ask comes or goes (#4496).
pub const POOL_SETUP_READY: &str = "pool-setup-ready";

/// How often the wait for an admin is checked again in the background: a low rate, since only
/// a person changes it, and the open tab checks far oftener (spec #4469, Rechecks).
const RECHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(600);

/// **Checks the wait for an admin again now and then** (#4496), on a thread of its own: only where
/// the person waits, through this machine's kubectl with their own sign-in. Once it is ready,
/// every window hears it, and the ready Ask shows.
pub fn recheck_now_and_then(app: &tauri::AppHandle) {
    #[cfg(unix)]
    {
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("pool-setup-recheck".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(RECHECK_EVERY);
                    let Ok(config) = config_root() else { continue };
                    let waits = purlis_core::poolsetup::read_choices(&config)
                        .ok()
                        .and_then(|choices| choices.admin)
                        .is_some_and(|asked| asked.ready.is_none());
                    if !waits {
                        continue;
                    }
                    let kubectl = purlis_core::poolsetup::cluster::kubectl_here();
                    let now = seconds_now();
                    if matches!(
                        purlis_core::poolsetup::admin::recheck(
                            &config,
                            kubectl.as_ref().map_err(Clone::clone),
                            now
                        ),
                        Ok(true)
                    ) {
                        let _ = tauri::Emitter::emit(&app, POOL_SETUP_READY, ());
                    }
                }
            });
    }
    #[cfg(not(unix))]
    {
        let _ = app;
    }
}

/// **Keeps the cluster operator's image named under Install's Options** (#4493), or none.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_operator_image(image: Option<String>) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_operator_image",
            "keeping your choice",
            move || {
                purlis_core::poolsetup::choose_operator_image(&config_root()?, image.as_deref())
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = image;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps the TLS files named under Connect's Options** for a `tcp://` machine (#6267, ADR
/// 0123 §4): the CA, the client certificate, and the key's file or a vault entry of this project's
/// (`key_vault` and `key_name`), or forgets them where `ca` is empty. Their paths and names alone
/// are kept, never what they hold. It contacts nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_tls_files(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ca: String,
    cert: String,
    key: Option<String>,
    key_vault: Option<String>,
    key_name: Option<String>,
) -> Result<PoolSetupShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_tls_files", "keeping the TLS files", move || {
            use purlis_core::tlsroute::{Files, KeyFrom};
            let config = config_root()?;
            let filled = |text: Option<String>| text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
            // A path typed from the home, as the fields suggest (`~/.docker/ca.pem`), is kept
            // absolute: the core takes nothing else.
            let env = purlis_core::secrets::Env::from_process();
            let path = |typed: &str| purlis_core::secrets::expanduser(typed.trim(), &env);
            let files = if ca.trim().is_empty() {
                None
            } else {
                let key = match (filled(key), filled(key_vault), filled(key_name)) {
                    (Some(key), None, None) => KeyFrom::File(path(&key)),
                    (None, Some(vault), Some(key)) => KeyFrom::Vault {
                        plane: root.clone(),
                        vault,
                        key,
                    },
                    _ => {
                        return Err(
                            "Name your client certificate's key: its file, or the vault and key                              that hold it."
                                .to_owned(),
                        );
                    }
                };
                Some(Files::new(path(&ca), path(&cert), key)?)
            };
            purlis_core::poolsetup::choose_tls_files(&config, files)
                .map_err(|why| why.to_string())?;
            read_shown(&config, &root, None)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, ca, cert, key, key_vault, key_name);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Connect to <machine>** (#6266, ADR 0123 §3): the key the machine Connect keeps shows, met
/// with nothing signed in, and what is read, with it laid over Connect. Nothing is kept.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_connect(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PoolSetupShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_connect", "contacting the machine", move || {
            use purlis_core::poolsetup::{self, Pressed};
            let config = config_root()?;
            let chosen = poolsetup::read_choices(&config)
                .map_err(|why| why.to_string())?
                .connect
                .ok_or_else(|| "Pick the machine first.".to_owned())?;
            let docker = poolsetup::docker_here()
                .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())?;
            // Over SSH the key the machine shows; over TLS the CA its files name (#6267).
            let pressed: Pressed = poolsetup::connecting::meet_chosen(&config, &docker, &chosen);
            read_shown(&config, &root, Some(pressed))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Trust this machine** (#6266, ADR 0123 §3): the machine met again, its key held to
/// `fingerprint`, the one the person saw, the sign-in and the engine checked, and the pin kept
/// for the Pool step. What went wrong is laid over Connect, and nothing is kept then.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_trust(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    fingerprint: String,
) -> Result<PoolSetupShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_trust", "checking the machine", move || {
            use purlis_core::poolsetup::{self, On, Pressed};
            let config = config_root()?;
            // One draft for the whole press: what is trusted is kept in the one it was asked in.
            let on = On::from(&config).kept();
            let chosen = on
                .choices()
                .map_err(|why| why.to_string())?
                .connect
                .ok_or_else(|| "Pick the machine first.".to_owned())?;
            let docker = poolsetup::docker_here()
                .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())?;
            match poolsetup::connecting::trust_chosen(on, &docker, &chosen, &fingerprint)
                .map_err(|why| why.to_string())?
            {
                Ok(()) => read_shown(&config, &root, None),
                Err(finding) => read_shown(&config, &root, Some(Pressed::Found(finding))),
            }
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, fingerprint);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// What **Trust and create the pool** did (#7191): what is shown now, and what stopped it where
/// the pool wasn't made.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupTrustedAndCreated {
    /// Pool setup as it stands, with a finding of Connect's laid over Connect.
    pub shown: PoolSetupShown,
    /// What a team's image breaks, where it makes nothing.
    pub breaks: Vec<String>,
    /// Why the add was refused, where it was: the pool is kept, Refused, with this reason.
    pub refused: Option<String>,
}

/// **Trust and create the pool** (#7191, Refined 2): for Docker on another machine, Connect and
/// Pool in one press. The machine Connect read is trusted at `fingerprint`, which the person saw;
/// every check of the pool's image is asked of its engine, so a full disk or a missing image is a
/// finding before the machine is called connected; `owned` is who can sign in there; and the pool
/// is made. A refused add keeps the pool, Refused, with its reason. `start` is the id the window
/// named as it was pressed, as [`pool_setup_create`]'s is: the window reads the step under way by
/// it, the runner image's download among them.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_trust_and_create(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    fingerprint: String,
    owned: bool,
    adding: PoolAdding,
    start: Option<String>,
) -> Result<PoolSetupTrustedAndCreated, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        let asked = adding.asked();
        let done = crate::answer(
            "pool_setup_trust_and_create",
            "checking the machine and making the pool",
            move || {
                use purlis_core::poolsetup::{self, On, Pressed, asked::Created};
                use purlis_session_protocol::steps;
                // Held for the whole press, on the thread that does it.
                let _starting = start
                    .as_deref()
                    .and_then(steps::StartId::parse)
                    .map(steps::starting);
                let machine = crate::runnerlinks::Machine::here(&config_root()?)?;
                // One draft for the whole press, and every write of it goes there.
                let on = On::from(&machine.config).kept();
                let chosen = on
                    .choices()
                    .map_err(|why| why.to_string())?
                    .connect
                    .ok_or_else(|| "Pick the machine first.".to_owned())?;
                let tls = purlis_core::tlsroute::is_tcp(&chosen.route);
                let desktop = machine.desktop_made()?.pinned();
                let answered = poolsetup::connecting::trust_and_create(
                    on,
                    &machine.docker,
                    &chosen,
                    &fingerprint,
                    owned,
                    &asked,
                    &desktop,
                );
                let (pressed, breaks, refused) = match answered {
                    Ok(Ok(Created::Added)) => (None, Vec::new(), None),
                    Ok(Ok(Created::Breaks(problems))) => (None, problems, None),
                    Ok(Err(finding)) => (Some(Pressed::Found(finding)), Vec::new(), None),
                    Err(why) => (
                        None,
                        Vec::new(),
                        Some(crate::dockerpools::refused_said(&why.to_string())),
                    ),
                };
                let made = pressed.is_none() && breaks.is_empty() && refused.is_none();
                Ok((
                    PoolSetupTrustedAndCreated {
                        shown: read_shown(&machine.config, &root, pressed)?,
                        breaks,
                        refused,
                    },
                    made && tls,
                ))
            },
        )
        .await;
        // Every window asks again which chats run on an older sandbox, as a pool over TLS added
        // by the Pool step's button says so (#6472).
        if let Ok((_, true)) = &done {
            let _ = tauri::Emitter::emit(&app, TLS_POOL_ADDED, ());
        }
        done.map(|(created, _)| created)
    }
    #[cfg(not(unix))]
    {
        let _ = (app, root, fingerprint, owned, adding);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Check and trust again** (#6270, ADR 0123 §3): pool `pool`'s machine met again as Connect
/// to meets a new one, without its pin, laid over Connect for the person to check: the key it
/// shows now, or the CA its file holds now. Nothing is kept.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_check_and_trust_again(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
) -> Result<PoolSetupShown, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_check_and_trust_again",
            "contacting the machine",
            move || {
                use purlis_core::poolsetup;
                let config = config_root()?;
                let docker = poolsetup::docker_here()
                    .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())?;
                let pressed = poolsetup::connecting::meet_pool(&config, &docker, &pool)
                    .map_err(|why| why.to_string())?;
                read_shown(&config, &root, Some(pressed))
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pool);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Trust this machine, for a pool met again** (#6270, ADR 0123 §3): pool `pool`'s machine met
/// again and held to `fingerprint`, the one the person saw, its engine read anew, and that pin
/// kept for the pool in place of the one that no longer held. What went wrong is laid over
/// Connect, and nothing is kept then.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_trust_again(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
    fingerprint: String,
) -> Result<PoolSetupShown, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_trust_again",
            "checking the machine",
            move || {
                use purlis_core::poolsetup::{self, Pressed};
                let config = config_root()?;
                let docker = poolsetup::docker_here()
                    .ok_or_else(|| "purlis found no docker command on this machine.".to_owned())?;
                let trusted =
                    poolsetup::connecting::trust_pool(&config, &docker, &pool, &fingerprint)
                        .map_err(|why| why.to_string())?;
                links_back_once_trusted(trusted.is_ok(), || {
                    held.chats().sessions().link_pool_now(&pool);
                });
                match trusted {
                    Ok(()) => read_shown(&config, &root, None),
                    Err(finding) => read_shown(&config, &root, Some(Pressed::Found(finding))),
                }
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, held, pool, fingerprint);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **A host key the person said is all right brings the link back** (#7187): Host key changed
/// never retries on its own, so once the new key is kept the pool's link is taken at once
/// (`link_now`), and the chats dimmed for it return without a Try now.
#[cfg(unix)]
fn links_back_once_trusted(trusted: bool, link_now: impl FnOnce()) {
    if trusted {
        link_now();
    }
}

/// What Pool setup shows now, with `pressed` laid over Connect.
#[cfg(unix)]
fn read_shown(
    config: &std::path::Path,
    root: &std::path::Path,
    pressed: Option<purlis_core::poolsetup::Pressed>,
) -> Result<PoolSetupShown, String> {
    use purlis_core::dockerpool::Docker;
    use purlis_core::poolsetup::{self, Here};
    let docker = poolsetup::docker_here();
    let kubectl = poolsetup::cluster::kubectl_here();
    let here = Here {
        config,
        plane: Some(root),
        docker: docker.as_ref(),
        engine: Docker::engine_on_this_machine(),
        kubectl: kubectl.as_ref().map_err(String::as_str),
    };
    Ok(shown(
        poolsetup::resumed_pressed(&here, pressed).map_err(|why| why.to_string())?,
    ))
}

/// **Keeps the name typed on the Pool step**, or none, so coming back finds it: in `draft`, the one
/// the window shows, whose name it has as `shown`. Answers the draft it is in, which is a new one
/// where none was shown. Refused where that draft is gone, or its name is another by now.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_name(
    draft: Option<String>,
    shown: Option<String>,
    name: Option<String>,
) -> Result<Option<String>, String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_name", "keeping your choice", move || {
            purlis_core::poolsetup::rename(
                &config_root()?,
                draft.as_deref(),
                shown.as_deref(),
                name.as_deref(),
            )
            .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (draft, shown, name);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Keeps that this setup goes on with pool `name`**, once it has made it from `draft`, the one the
/// window showed: that draft goes, and no other.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_pool(draft: Option<String>, name: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_pool", "keeping your choice", move || {
            purlis_core::poolsetup::go_on_with(&config_root()?, draft.as_deref(), &name)
                .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (draft, name);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **The setup Add a pool replaced** (#9952): the pool it was on, which stays, or what was chosen
/// for one not made, which goes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupLeft {
    /// The pool it was on. None where it had made none, so nothing of it is kept.
    pub pool: Option<String>,
    /// The name typed for a pool not made.
    pub name: Option<String>,
    /// The kind chosen on Where: `docker`, `cluster` or `remote-docker`.
    pub kind: Option<String>,
}

/// **What Add a pool did** (#9952).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupAdded {
    /// The setup it replaced, where anything was chosen in one.
    pub left: Option<PoolSetupLeft>,
    /// Why the machine it was asked to start on was not kept. The new setup stands without it.
    pub unpicked: Option<String>,
}

/// The event every window hears when Add a pool replaced a setup (#9952): Pool setup's choices
/// are one file for the machine, so another window's open setup was replaced with it. Sent once
/// the new setup is whole on file, the machine it starts on included, since a window that hears
/// it reads that file again.
pub const POOL_SETUP_STARTED: &str = "pool-setup-started";

/// What [`POOL_SETUP_STARTED`] says: the window Add was pressed in, and what it replaced.
#[cfg(unix)]
#[derive(Debug, Clone, serde::Serialize)]
struct PoolSetupStarted {
    window: String,
    left: PoolSetupLeft,
}

/// The event every window hears when a pool gained its proof (#9952), so Pools are read again.
pub const POOL_TRIED: &str = "pool-tried";

/// **Add a pool** (#6256, #9925): starts a new pool's setup at its first step, whatever setup was
/// left unfinished; a pool such a setup made is offered on its own row in Pools. `on` is the
/// machine Connect again starts it on (#6268), kept in the same press. Answers the setup it
/// replaced, where anything was chosen in one, and tells every window (#9952).
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_add(
    window: tauri::Window,
    on: Option<PoolSetupPrefill>,
) -> Result<PoolSetupAdded, String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_add", "starting a new pool", move || {
            add_and_tell(&window, window.label(), &config_root()?, on.as_ref())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (window, on);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// [`pool_setup_add`], pressed in the window labelled `window`, on the machine's `config`.
#[cfg(unix)]
fn add_and_tell<R: tauri::Runtime>(
    windows: &impl tauri::Emitter<R>,
    window: &str,
    config: &std::path::Path,
    on: Option<&PoolSetupPrefill>,
) -> Result<PoolSetupAdded, String> {
    let left = purlis_core::poolsetup::start_adding(config)
        .map_err(|why| why.to_string())?
        .map(|left| PoolSetupLeft {
            pool: left.pool,
            name: left.name,
            kind: left.kind.as_ref().map(word),
        });
    let unpicked = on.and_then(|on| {
        match &on.context {
            Some(context) => keep_docker_context(config, context),
            None => purlis_core::poolsetup::choose_machine(config, Some(&on.route), None)
                .map_err(|why| why.to_string()),
        }
        .err()
    });
    // Last, once all of it is written: another window reads the setup again as it hears this.
    if let Some(left) = &left {
        let started = PoolSetupStarted {
            window: window.to_owned(),
            left: left.clone(),
        };
        let _ = windows.emit(POOL_SETUP_STARTED, started);
    }
    Ok(PoolSetupAdded { left, unpicked })
}

/// **The command that does what the Pool step's button would do with `adding`**: See what this
/// does, from the value the button sends (Q30). It reads nothing and changes nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_command(adding: PoolAdding) -> Result<String, String> {
    #[cfg(unix)]
    {
        Ok(adding.asked().command())
    }
    #[cfg(not(unix))]
    {
        let _ = adding;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Makes the pool `adding` asks for**, on the Pool step's own button: what `purlis pool add`
/// runs, a team's image held to the contract first. `start` is the id the window named as Create
/// was pressed (#8489): the steps it makes are that Start's, so the window reads which one is
/// under way (`start_chat_step`), the runner image's download among them, as Start chat does.
/// `draft` is the one the window shows: it goes once the pool is made, Pool setup goes on with that
/// pool, and a refusal is kept in it.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_create(
    app: tauri::AppHandle,
    draft: Option<String>,
    adding: PoolAdding,
    start: Option<String>,
) -> Result<PoolSetupCreated, String> {
    #[cfg(unix)]
    {
        let asked = adding.asked();
        let over_tls = asked
            .on
            .as_deref()
            .is_some_and(purlis_core::tlsroute::is_tcp);
        let created = crate::answer("pool_setup_create", "adding a pool", move || {
            use purlis_core::poolsetup::On;
            use purlis_core::poolsetup::asked::{self, Created};
            use purlis_session_protocol::steps;
            // Held for the whole make, on the thread that makes it.
            let _starting = start
                .as_deref()
                .and_then(steps::StartId::parse)
                .map(steps::starting);
            let machine = crate::runnerlinks::Machine::here(&config_root()?)?;
            let desktop = machine.desktop_made()?.pinned();
            let on = On::named(&machine.config, draft.as_deref()).map_err(|why| why.to_string())?;
            let made = asked::create_in_setup(on, &machine.docker, &asked, &desktop)
                .map_err(|why| crate::dockerpools::refused_said(&why.to_string()))?;
            Ok(PoolSetupCreated {
                breaks: match made {
                    Created::Added => Vec::new(),
                    Created::Breaks(problems) => problems,
                },
            })
        })
        .await;
        // Every window asks again which chats run on an older sandbox: one started before a pool
        // over Docker's TLS API was added reads its certificate and key until it restarts (#6472).
        if over_tls && created.as_ref().is_ok_and(|made| made.breaks.is_empty()) {
            let _ = tauri::Emitter::emit(&app, TLS_POOL_ADDED, ());
        }
        created
    }
    #[cfg(not(unix))]
    {
        let _ = (app, draft, adding, start);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// The event an added pool over Docker's TLS API raises, on which each window asks again which
/// chats run on an older sandbox (#6472), as an added cluster pool's does
/// ([`crate::clusterpools::CLUSTER_POOL_ADDED`]).
pub const TLS_POOL_ADDED: &str = "tls-pool-added";

/// One of this machine's profiles against a pool's limit (#4482).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupProfileSize {
    pub name: String,
    /// What a send to the runner carries, in MiB rounded up, and in files; null where unread.
    pub mib: Option<u32>,
    pub files: Option<u32>,
    /// Why it could not be measured.
    pub unread: Option<String>,
    /// Each limit it is over, in words, with what to raise it to.
    pub over: Vec<PoolSetupOver>,
    /// The project's default, or a profile an open chat runs on.
    pub in_use: bool,
}

/// A limit a profile, or a workspace's code (#9925), is over.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupOver {
    /// The limit's key, as `pool_limit_set` takes it.
    pub key: String,
    pub said: String,
    /// What to raise it to, where a value would do.
    pub raise_to: Option<u32>,
    /// What its runner's older purlis holds it to, and what helps, where only that does (#5175).
    pub older_runner: Option<OlderRunner>,
}

/// **What helps a profile over what a pool's older runner takes** (#5175): by what makes its image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum OlderRunner {
    /// A pool of purlis's own image: a new runner on the current image, which the window makes.
    Move,
    /// A pool of a team's own image, which purlis never moves: built anew, and the pool added again.
    OwnImage,
    /// A cluster pool, whose image its Pool in the cluster names.
    Cluster,
}

/// **What helps a pool of a team's own image whose runner runs an older purlis** (#5175), which the
/// window says as the core does (`OLDER_RUNNER_OWN_IMAGE` in `bindings.ts`).
pub const OLDER_RUNNER_OWN_IMAGE: &str = "purlis never moves your team's image: build it from \
                                          this version of purlis, remove the pool, then add it \
                                          again.";

/// **What helps a cluster pool whose runner runs an older purlis** (#5175), which the window says
/// as the core does (`OLDER_RUNNER_CLUSTER` in `bindings.ts`).
pub const OLDER_RUNNER_CLUSTER: &str = "Ask whoever looks after this pool in the cluster to put \
                                        its runner on the current image.";

/// What helps pool `pool`'s older runner, of the pool as this machine keeps it.
#[cfg(unix)]
fn older_runner_way(config: &std::path::Path, pool: &str) -> OlderRunner {
    let docker = purlis_core::runners::pools(config)
        .unwrap_or_default()
        .into_iter()
        .find(|one| one.name() == pool);
    match docker {
        Some(one) if one.image().is_purlis_own() => OlderRunner::Move,
        Some(_) => OlderRunner::OwnImage,
        None => OlderRunner::Cluster,
    }
}

/// **Which of purlis's two images pool `pool` uses** (#9610): the runner image where it is not
/// kept here.
#[cfg(unix)]
pub(crate) fn kind_of(config: &std::path::Path, pool: &str) -> purlis_core::runnerimage::Kind {
    purlis_core::runners::pools(config)
        .unwrap_or_default()
        .into_iter()
        .find(|one| one.name() == pool)
        .map(|one| one.image_kind())
        .unwrap_or_default()
}

/// This machine's profiles against pool `pool`'s limits (#4482).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupSizes {
    pub most_mib: u32,
    pub most_files: u32,
    pub profiles: Vec<PoolSetupProfileSize>,
}

/// A count as the window takes it.
#[cfg(unix)]
fn small(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// **This machine's profiles against pool `pool`'s limits**, the ones in use in `plane` marked:
/// measured as a send measures them, with no file read, and held to what its runner takes where
/// one link can tell (#4719). It changes nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_sizes(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
) -> Result<PoolSetupSizes, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_sizes", "measuring your profiles", move || {
            let config = config_root()?;
            // Held to what the pool's runner takes where it can say, as a send to it is (#4719).
            let highest = crate::poolprofiles::runner_speaks(&config, &pool).map_or_else(
                purlis_core::poollimits::Chosen::default,
                purlis_core::profilestore::onrunner::highest_on_a_runner_of,
            );
            let sizes =
                purlis_core::poolsetup::signins::sizes(&config, Some(&root), &pool, &highest)
                    .map_err(|why| why.to_string())?;
            let way = older_runner_way(&config, &pool);
            Ok(PoolSetupSizes {
                most_mib: small(sizes.most_mib),
                most_files: small(sizes.most_files),
                profiles: sizes
                    .profiles
                    .into_iter()
                    .map(|one| PoolSetupProfileSize {
                        name: one.name,
                        mib: one.mib.map(small),
                        files: one.files.map(small),
                        unread: one.unread,
                        over: one
                            .hits
                            .iter()
                            .map(|hit| PoolSetupOver {
                                key: hit.limit.limit().key.to_owned(),
                                said: hit.said(),
                                raise_to: hit.suggested.map(small),
                                older_runner: hit.older_runner.then_some(way),
                            })
                            .collect(),
                        in_use: one.in_use,
                    })
                    .collect(),
            })
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pool);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **This workspace's largest clone against pool `pool`'s limit** (#9925), Try it's: the clone
/// of `workspace`, or of the project's first workspace where the tab is filed in none, whose refs
/// reach the most, and, where that is over the pool's Largest code sent to a runner, the limit
/// hit. None where the project has no workspace or no clone. It changes nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_code_size(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
    workspace: Option<String>,
) -> Result<Option<PoolSetupCodeSize>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer("pool_setup_code_size", "measuring your code", move || {
            let Some((workspace, _)) = workspace_to_try(&root, workspace.as_deref()) else {
                return Ok(None);
            };
            let Some(largest) = purlis_core::poolsetup::codesize::largest_clone(&root, &workspace)
                .map_err(|why| why.to_string())?
            else {
                return Ok(None);
            };
            let over = purlis_core::poolsetup::codesize::over_the_limit(
                &config_root()?,
                &pool,
                largest.mib,
            )
            .map_err(|why| why.to_string())?;
            Ok(Some(PoolSetupCodeSize {
                workspace,
                clone: largest.clone,
                mib: small(largest.mib),
                limit_mib: over.as_ref().map(|hit| small(hit.in_force)),
                over: over.map(|hit| PoolSetupOver {
                    key: hit.limit.limit().key.to_owned(),
                    said: hit.said(),
                    raise_to: hit.suggested.map(small),
                    older_runner: None,
                }),
            }))
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pool, workspace);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **A workspace's largest clone against a pool's limit** (#9925): a send checks each clone on
/// its own, so the largest is the one named, with the limit it is over, where it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupCodeSize {
    /// The workspace measured.
    pub workspace: String,
    /// Its largest clone, by name.
    pub clone: String,
    /// What that clone's refs reach, in MiB: the most a send of its whole history carries.
    pub mib: u32,
    /// The pool's Largest code sent to a runner in force, where `mib` is over it.
    pub limit_mib: Option<u32>,
    /// The pool's Largest code sent to a runner, where `mib` is over it.
    pub over: Option<PoolSetupOver>,
}

/// **What Sign-ins' button runs, by hand, for the profiles ticked** (#4718, #5174, Q30): `adding`
/// recorded on pool `pool`, each of `taking_off` taken off it, then each of `signing_in` signed in
/// there, as the core spells it. None where the button would run nothing. It only spells.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_sign_ins_by_hand(
    pool: String,
    adding: Vec<String>,
    taking_off: Vec<String>,
    signing_in: Vec<String>,
) -> Result<Option<PoolSetupSee>, String> {
    use purlis_core::poolsetup::signins;
    let names_none = purlis_core::machine::config_root()
        .is_some_and(|config| signins::names_none(&config, &pool));
    Ok(
        signins::by_hand(&pool, &adding, &taking_off, &signing_in, names_none).map(|see| {
            PoolSetupSee {
                note: see.note,
                text: see.text,
            }
        }),
    )
}

/// **Whether the window offers Replace the runner on a pool whose runner is not this desktop's
/// version** (#8650), and why not where it does not.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RunnerUpdate {
    /// The pool is of purlis's own image, and this version's runner image is known: Update
    /// runner moves the pool to it ([`pool_setup_move_runner`]).
    Offered,
    /// Neither, and why, in words a sentence is made of.
    NotOffered { why: String },
}

/// **Whether Replace the runner is offered**, for a pool that `way` says how to help, by what the
/// release offers a new pool, `offered` (#8650).
#[cfg(unix)]
pub(crate) fn runner_update(
    way: OlderRunner,
    offered: Result<crate::dockerpools::RunnerImageOffered, String>,
) -> RunnerUpdate {
    let why = match way {
        OlderRunner::Move => match offered.map(image_to_move_to) {
            Ok(Ok(_)) => return RunnerUpdate::Offered,
            Ok(Err(why)) => why,
            Err(why) => format!("purlis couldn't read this version's runner image: {why}"),
        },
        OlderRunner::OwnImage => OLDER_RUNNER_OWN_IMAGE.to_owned(),
        // A runner behind is marked only on this desktop's own runner, a Docker pool's
        // (`poolprofiles::this_desktops_runner`), so a pool that is no Docker pool here was
        // removed between the refusal and this question.
        OlderRunner::Cluster => "this pool is no longer one of this desktop's Docker pools, so \
                                 purlis has no runner here to replace"
            .to_owned(),
    };
    RunnerUpdate::NotOffered { why }
}

/// **This version's runner image, which a pool's runner is moved to**, of what the release
/// offers a new pool, `offered`; or why there is none to move to.
#[cfg(unix)]
fn image_to_move_to(offered: crate::dockerpools::RunnerImageOffered) -> Result<String, String> {
    use crate::dockerpools::RunnerImageOffered;
    match offered {
        RunnerImageOffered::Ours { image } => Ok(image),
        RunnerImageOffered::Newer { version, .. } => Err(format!(
            "the pool stays on its runner, because the current runner image is for purlis \
             {version}. Update purlis, and new chats move to a runner of that version."
        )),
        RunnerImageOffered::NoneNamed => Err(
            "the pool stays on its runner, because this version's release has no runner \
             image. Update purlis when a newer version is out."
                .to_owned(),
        ),
        RunnerImageOffered::LocalBuild => Err(
            "the pool stays on its runner, because a local build of purlis names no \
             runner image. Run a released purlis to move it."
                .to_owned(),
        ),
    }
}

/// **Whether pool `pool`'s runner can be moved to this desktop's version from the window**
/// (#8650): asked where a sign-in was refused because its runner runs another version, so the
/// strip offers Replace the runner, or says why not. It reads the release as
/// [`pool_setup_move_runner`] does, and changes nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_runner_update(
    app: tauri::AppHandle,
    pool: String,
) -> Result<RunnerUpdate, String> {
    #[cfg(unix)]
    {
        let (way, kind) = crate::answer(
            "pool_setup_runner_update",
            "reading what the pool's runner is made from",
            move || {
                let config = config_root()?;
                Ok::<_, String>((older_runner_way(&config, &pool), kind_of(&config, &pool)))
            },
        )
        .await?;
        // Only a pool the window can move asks the release anything.
        let offered = match way {
            OlderRunner::Move => crate::poolfollow::image_offered_as(&app, kind).await,
            OlderRunner::OwnImage | OlderRunner::Cluster => {
                Ok(crate::dockerpools::RunnerImageOffered::NoneNamed)
            }
        };
        Ok(runner_update(way, offered))
    }
    #[cfg(not(unix))]
    {
        let _ = (app, pool);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Moves pool `pool` to a runner on the current image, as the person pressed** (#5175): this
/// version's image, as a new pool is offered it, made beside the old runner, which keeps its chats
/// until they end ([`purlis_core::pools::follow`]). Whether there is such an image is read here,
/// not as the step is measured, which reads no manifest. A pool of a team's own image is refused,
/// and one on that image already says so. Refused while another change of its runner runs
/// ([`crate::poolchange`]). The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_move_runner(app: tauri::AppHandle, pool: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        use crate::poolchange::{Changing, Told};
        // To the image of its own kind (#9610): one that builds code keeps its tools.
        let config = config_root()?;
        let kind = kind_of(&config, &pool);
        let changing = Changing::begin(&config, &pool, kind.into(), Told::Caller)?;
        let offered = crate::poolfollow::image_offered_as(&app, kind).await?;
        let image = image_to_move_to(offered)?;
        crate::answer(
            "pool_setup_move_runner",
            "moving a pool to this version",
            move || {
                let image = purlis_core::dockerpool::Image::pinned(&image).map_err(|why| why.0)?;
                let machine = crate::runnerlinks::Machine::here(&config)?;
                let moved = move_on(
                    &machine,
                    &pool,
                    kind,
                    &image,
                    &changing,
                    &|to| crate::runnerlinks::chats_on(to),
                    &|to| crate::runnerlinks::left_on(to, &machine.config),
                    &crate::runnerlinks::repos_held_on,
                );
                crate::poolfollow::links_to_gone_runners_end(&app, &config);
                moved
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, pool);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// [`pool_setup_move_runner`]'s work on `machine`, to `image`, each step told to `changing`. The
/// old runner is asked what keeps it through `chats_on`, `left_on` and `held_on`, as
/// [`crate::poolfollow::drain_pool`] asks it.
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn move_on(
    machine: &crate::runnerlinks::Machine,
    pool: &str,
    kind: purlis_core::runnerimage::Kind,
    image: &purlis_core::dockerpool::Image,
    changing: &crate::poolchange::Changing,
    chats_on: &dyn Fn(&crate::runnerlinks::ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&crate::runnerlinks::ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(
        &crate::runnerlinks::ToARunner,
    ) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Result<(), String> {
    use purlis_core::driver::{Driver as _, OnDocker, Release};

    let desktop = machine.desktop()?.pinned();
    let docker = machine.for_pool(pool)?.docker;
    // Pulled before the pools' lock is taken, which a pull would hold for minutes.
    if let Err(why) = docker.declared(image) {
        return Err(crate::dockerpools::refused_said(&why.0));
    }
    changing.making();
    let to = Release::Image {
        kind,
        image,
        only_where_needed: false,
    };
    let moved = OnDocker::of(machine.for_drivers(), pool)
        .update(&to, &desktop)
        .map_err(|why| crate::dockerpools::refused_said(&why.to_string()))?;
    if moved.is_none() {
        return Err(format!(
            "pool {pool} is on this version's image already, so a new runner would be no newer. \
             Remove the pool in Settings › Pools and add it again."
        ));
    }
    crate::poolfollow::drain_as_the_change_ends(machine, pool, chats_on, left_on, held_on);
    Ok(())
}

/// **Keeps that the person skipped step `step` on pool `pool`, or takes the skip back.** Refused
/// for a step the ones after it need.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_skip(pool: String, step: String, skipped: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_skip", "keeping your choice", move || {
            use purlis_core::poolsetup::{self, StepId};
            let step: StepId = serde_json::from_value(serde_json::Value::String(step))
                .map_err(|_| "Pool setup has no step of that name.".to_owned())?;
            let config = config_root()?;
            if skipped {
                poolsetup::skip(&config, &pool, step)
            } else {
                poolsetup::unskip(&config, &pool, step)
            }
            .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (pool, step, skipped);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// **Starts pool `pool`'s runner again**, on the Sign-ins step's own button: one a day without a
/// link stopped its own container, which is checked as it was made before it starts, as a link to
/// it would start it. A cluster's is asked for as a chat's start there asks. It goes back to
/// sleep by itself.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_wake(pool: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("pool_setup_wake", "waking the runner", move || {
            let config = config_root()?;
            if purlis_core::runners::cluster_pools(&config)
                .map_err(|why| why.to_string())?
                .iter()
                .any(|one| one.name() == pool)
            {
                let kubectl = purlis_core::pools::kubectl_here(&config)?
                    .within(purlis_core::poolsetup::cluster::SIGNING_IN_WITHIN);
                return purlis_core::pools::wake_cluster_runner(&config, &kubectl, &pool)
                    .map_err(|why| crate::devices::shown_safely(&why.to_string()));
            }
            let machine = crate::runnerlinks::Machine::here(&config)?;
            let kept = purlis_core::runners::runner_for(&machine.config, &pool)
                .map_err(|why| why.to_string())?;
            let docker = machine.for_pool(&pool)?.docker;
            crate::runnerlinks::checked_or_woken(&docker, &machine.config, &kept, true)
                .map_err(|why| why.0)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = pool;
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// Why Try it didn't pass, and the step that mends it, where one does (#4483).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupFailed {
    /// What happened and what to do, in a sentence or two.
    pub why: String,
    /// The step to go to, by its id: `signins` for a sign-in. Null where trying again is it.
    pub step: Option<String>,
}

/// What Try it found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSetupTried {
    /// Why it didn't pass; null where a real chat started and the proof is kept, or where the
    /// person cancelled it.
    pub failed: Option<PoolSetupFailed>,
    /// The person cancelled it (#4976): nothing was kept, and its chat is closed.
    pub cancelled: bool,
    /// **The link's round trip** (#6272, ADR 0123 §6), measured once a chat started on a pool on
    /// another machine: `about` is `link`. None for a pool on this machine.
    pub link: Option<PoolSetupCheck>,
    /// **The forge lines** (#8288, ADR 0128): `gh` and `git push`, each as a Probe on the pool's
    /// runner proved it by its exit, or `skip` with the reason it was not checked. Empty where
    /// Try it stopped before its chat started.
    pub forge: Vec<PoolSetupCheck>,
    /// The workspace its chat started in, where it got that far: where Open a chat opens.
    pub workspace: Option<String>,
}

/// **How long Try it waits for its chat's harness to report its start** once the chat is under
/// way, as long as a grade waits for its chat's (`skillgrade`'s `A_CHAT_BEGINS_WITHIN`). A chat
/// that waits on something no hook tells of, such as a question at its launch, has spent nothing
/// by then.
#[cfg(unix)]
const TRY_BEGINS_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

/// How often Try it looks whether its chat has reported its start.
#[cfg(unix)]
const TRY_LOOKS_EVERY: std::time::Duration = std::time::Duration::from_millis(500);

/// The size Try it's chat runs at: it is closed before anyone reads it.
#[cfg(unix)]
const TRY_SIZE: purlis_core::engine::Size = purlis_core::engine::Size {
    columns: 120,
    rows: 40,
};

/// A Try it's own Cancel (#4976).
#[cfg(unix)]
type Cancel = std::sync::Arc<std::sync::atomic::AtomicBool>;

/// The pools a Try it is under way on, each with its own Cancel (#4976), so a second press waits
/// for the first and a Cancel stops only the try it was pressed on.
#[cfg(unix)]
static TRYING: std::sync::Mutex<std::collections::BTreeMap<String, Cancel>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// **Try it** (#4483, Q32): starts a real chat on pool `pool`, on the Try it step's own button,
/// waits for the hook its harness reports its session's start by (ADR 0076), closes it, and keeps
/// that it started (`purlis_core::poolsetup::tried`). Nothing is typed into it. A start that is
/// refused, or a chat that never reports its start, comes back as `failed`, with the step that
/// mends it where one does.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_try(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    pool: String,
    workspace: Option<String>,
) -> Result<PoolSetupTried, String> {
    let held = planes.held(&plane)?;
    #[cfg(unix)]
    {
        crate::answer("pool_setup_try", "trying the pool", move || {
            let docker = purlis_core::poolsetup::docker_here();
            try_it(
                &held,
                &config_root()?,
                docker.as_ref(),
                &pool,
                workspace.as_deref(),
            )
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (held, pool, workspace);
        Err(crate::dockerpools::NOT_HERE.to_owned())
    }
}

/// [`pool_setup_try`]'s work, off the window: Try it on pool `pool` of the project `held`, with
/// this machine's config home `config` and its `docker`, where it has one. What the parity suite
/// drives on a real Docker pool (`behaviour::pool_setup_try`, #4977).
#[cfg(unix)]
pub(crate) fn try_it(
    held: &std::sync::Arc<crate::planes::Held>,
    config: &std::path::Path,
    docker: Option<&purlis_core::dockerpool::Docker>,
    pool: &str,
    workspace: Option<&str>,
) -> Result<PoolSetupTried, String> {
    purlis_core::runners::usable_pool_name(pool)?;
    let Some(trying) = Trying::on(pool) else {
        return Err(format!("Try it is already under way on {pool}."));
    };
    try_on(held, config, docker, pool, workspace, &trying)
}

/// **Cancels the Try it under way on pool `pool`** (#4976), on the person's press, as Cancel on
/// the picker stops a start: its start stops waiting for the runner, its wait for the chat's start
/// ends, and its chat is closed. Nothing is kept. Silent where no Try it is under way there.
#[tauri::command]
#[specta::specta]
pub fn pool_setup_try_cancel(pool: String) {
    #[cfg(unix)]
    {
        if cancel_trying(&pool) {
            tracing::info!("purlis: the person cancelled Try it on pool {pool}");
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pool;
    }
}

/// Tells the Try it on `pool` to stop: whether one was under way there.
#[cfg(unix)]
fn cancel_trying(pool: &str) -> bool {
    let trying = TRYING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    trying.get(pool).is_some_and(|cancel| {
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        true
    })
}

/// **A Try it under way on one pool**: held for as long as it runs, and let go however it ends,
/// a panic too, so a second press waits for the first and a failed one never locks the pool.
/// It holds its own Cancel, never the picker's: a Cancel on a chat being started elsewhere in
/// the project leaves it alone, and its own leaves those alone.
#[cfg(unix)]
struct Trying(String, Cancel);

#[cfg(unix)]
impl Trying {
    /// Holds `pool`, or none where a Try it is already under way on it.
    fn on(pool: &str) -> Option<Trying> {
        let mut trying = TRYING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if trying.contains_key(pool) {
            return None;
        }
        let cancel = Cancel::default();
        trying.insert(pool.to_owned(), std::sync::Arc::clone(&cancel));
        Some(Trying(pool.to_owned(), cancel))
    }

    /// Whether the person cancelled it.
    fn cancelled(&self) -> bool {
        self.1.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg(unix)]
impl Drop for Trying {
    fn drop(&mut self) {
        TRYING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.0);
    }
}

/// **Try it's chat, ended however Try it ends**: unwatched and closed on drop, a panic too, so
/// no chat it started is left running.
#[cfg(unix)]
struct TryChat<'a> {
    held: &'a std::sync::Arc<crate::planes::Held>,
    number: u32,
    session: Option<u32>,
}

#[cfg(unix)]
impl Drop for TryChat<'_> {
    fn drop(&mut self) {
        self.held.hooks().skill_runs().unwatch(self.number);
        if let Some(session) = self.session
            && let Err(why) = self.held.close_chat(session)
        {
            tracing::warn!("purlis: Try it's chat {session} did not close ({why})");
        }
    }
}

/// A failure of Try it, as the window takes it.
#[cfg(unix)]
fn failed(why: String, step: Option<purlis_core::poolsetup::StepId>) -> PoolSetupTried {
    PoolSetupTried {
        failed: Some(PoolSetupFailed {
            why,
            step: step.as_ref().map(word),
        }),
        cancelled: false,
        link: None,
        forge: Vec::new(),
        workspace: None,
    }
}

/// **The longest Try it waits for its runner to start its chat**, Cancel or not: far past a
/// runner woken and an image pulled, and short of a try nobody can end.
#[cfg(unix)]
const TRY_STARTS_WITHIN: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// **Cancels a try once `within` has passed**, and says so, unless the try ended first: dropped,
/// it lets its waiting thread go at once.
#[cfg(unix)]
struct Backstop {
    ran_out: std::sync::Arc<std::sync::atomic::AtomicBool>,
    done: Option<std::sync::mpsc::Sender<()>>,
}

#[cfg(unix)]
impl Backstop {
    fn after(within: std::time::Duration, cancel: &Cancel) -> Backstop {
        use std::sync::atomic::Ordering;
        let ran_out = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let (flag, cancel) = (
            std::sync::Arc::clone(&ran_out),
            std::sync::Arc::clone(cancel),
        );
        let spawned = std::thread::Builder::new()
            .name("purlis-try-backstop".into())
            .spawn(move || {
                if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = ended.recv_timeout(within)
                {
                    flag.store(true, Ordering::SeqCst);
                    cancel.store(true, Ordering::SeqCst);
                }
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: Try it runs without its backstop ({why})");
        }
        Backstop {
            ran_out,
            done: Some(done),
        }
    }

    fn ran_out(&self) -> bool {
        self.ran_out.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg(unix)]
impl Drop for Backstop {
    fn drop(&mut self) {
        // Its thread hears the end of the try as the channel closes.
        self.done.take();
    }
}

/// A Try it the person cancelled.
#[cfg(unix)]
const CANCELLED: PoolSetupTried = PoolSetupTried {
    failed: None,
    cancelled: true,
    link: None,
    forge: Vec::new(),
    workspace: None,
};

/// Why Try it's chat didn't report its start.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotStarted {
    /// The person cancelled the try.
    Cancelled,
    /// What happened, and what to do.
    Failed(String),
}

/// **The step that mends a start the pool refused**: Sign-ins, where its runner found the
/// profile signed out (`purlis_core::profilestore::sign_in::is_refusal`); else none.
#[cfg(unix)]
fn step_of_a_refused_start(why: &str) -> Option<purlis_core::poolsetup::StepId> {
    purlis_core::profilestore::sign_in::is_refusal(why)
        .then_some(purlis_core::poolsetup::StepId::Signins)
}

/// **The workspace Try it starts its chat in, and its folder**: workspace `asked`, where the
/// tab is filed in one, else the project's first workspace by name. None where the project has
/// none.
#[cfg(unix)]
fn workspace_to_try(
    root: &std::path::Path,
    asked: Option<&str>,
) -> Option<(String, std::path::PathBuf)> {
    // A folder of the project's own, reached without a link: what a branch folder is held to.
    let found = |name: &str| {
        purlis_core::worktree::confine::workspace_dir(root, name)
            .ok()
            .map(|dir| (name.to_owned(), dir))
    };
    if let Some(chosen) = asked.and_then(found) {
        return Some(chosen);
    }
    let mut names: Vec<String> = std::fs::read_dir(root.join("workspaces"))
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.iter().find_map(|name| found(name))
}

/// A wait in words: `2 minutes`, or `30 seconds` under a minute.
#[cfg(unix)]
fn said_as_time(wait: std::time::Duration) -> String {
    use purlis_core::counts::counted;
    match wait.as_secs() {
        secs @ 0..60 => counted(secs, "second", "seconds"),
        secs => counted(secs.div_ceil(60), "minute", "minutes"),
    }
}

/// **Waits for the chat `heard` tells of to report its session's start** (ADR 0076): its
/// harness's `SessionStart` hook, and nothing it prints. Why it didn't, said for pool `pool`,
/// where it ended first, its program was found gone (`still_running`, asked each look: a program
/// that exits reports no end of its own), or `within` passed; or that the person cancelled
/// (`cancelled`, asked each look, #4976).
#[cfg(unix)]
fn waited_for_its_start(
    heard: &std::sync::mpsc::Receiver<crate::skillrun::Watched>,
    pool: &str,
    within: std::time::Duration,
    still_running: impl Fn() -> bool,
    cancelled: impl Fn() -> bool,
) -> Result<(), NotStarted> {
    use crate::skillrun::Watched;
    use std::sync::mpsc::RecvTimeoutError;
    let began = std::time::Instant::now();
    let ended = || {
        NotStarted::Failed(format!(
            "The chat on {pool} ended before it had started. Open a chat there yourself to see \
             what it says, then try again."
        ))
    };
    loop {
        if cancelled() {
            return Err(NotStarted::Cancelled);
        }
        match heard.recv_timeout(TRY_LOOKS_EVERY.min(within)) {
            Ok(Watched::Began) => return Ok(()),
            Ok(Watched::Closed) | Err(RecvTimeoutError::Disconnected) => return Err(ended()),
            Ok(_) | Err(RecvTimeoutError::Timeout) if !still_running() => return Err(ended()),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {
                if began.elapsed() >= within {
                    return Err(NotStarted::Failed(format!(
                        "The chat on {pool} didn't start within {}. Its harness may be waiting on \
                         a question, so open a chat there yourself and answer it, then try again.",
                        said_as_time(within)
                    )));
                }
            }
        }
    }
}

/// [`try_it`]'s work, with the pool held for it.
#[cfg(unix)]
fn try_on(
    held: &std::sync::Arc<crate::planes::Held>,
    config: &std::path::Path,
    docker: Option<&purlis_core::dockerpool::Docker>,
    pool: &str,
    workspace: Option<&str>,
    trying_now: &Trying,
) -> Result<PoolSetupTried, String> {
    use purlis_core::poolsetup::{self, Here, trying};
    use purlis_core::reopen::Chat;

    // A runner chat the person starts waits as a local one does while a prerequisite of the
    // project is open (ADR 0130 §5), before the pool or a profile is read, so what it tries is
    // what is there once they answer. Try it's own Cancel ends the wait, as it ends the try.
    if let Err(why) =
        crate::prerequisites::hold_start(held, &purlis_core::sandbox::Made::Window, &trying_now.1)
    {
        return Ok(if trying_now.cancelled() {
            CANCELLED
        } else {
            failed(why, None)
        });
    }
    let root = held.root().to_path_buf();
    let here = Here {
        config,
        plane: Some(&root),
        docker,
        engine: purlis_core::dockerpool::Docker::engine_on_this_machine(),
        // Try it asks nothing of a cluster: a cluster pool's chat start answers for its runner.
        kubectl: Err("not asked"),
    };
    let facts = poolsetup::read_pool(&here, pool).map_err(|why| why.to_string())?;
    let (set, _check) = purlis_core::profiles::for_launch(&root);
    let declared = purlis_core::harness_declaration::read(&root);
    let candidates: Vec<trying::Candidate> = set
        .profiles()
        .iter()
        .map(|profile| trying::Candidate {
            name: profile.name.clone(),
            reports_its_start: declared
                .get(&profile.kind)
                .and_then(purlis_core::harness_declaration::Declaration::ready_to_type)
                == Some(purlis_core::harness::ReadyToType::WhenItReportsItsStart),
        })
        .collect();
    let profile =
        match trying::profile_to_try(pool, &facts.sign_ins, set.default.as_deref(), &candidates) {
            Ok(profile) => profile,
            Err(not) => return Ok(failed(not.why, not.step)),
        };

    // A chat at the project's root runs on this machine, so Try it starts in a workspace.
    let Some((workspace, cwd)) = workspace_to_try(&root, workspace) else {
        return Ok(failed(
            "Try it starts its chat in a workspace, and this project has none yet. Add a \
             workspace, then try again."
                .to_owned(),
            None,
        ));
    };
    let number = held.chats().sessions().deal();
    let name = number.to_string();
    let start = purlis_core::start::Start {
        profile: Some(profile.clone()),
        persona: None,
        name: name.clone(),
        cwd: Some(cwd.clone()),
        resume: None,
        show_footer: false,
        resuming: None,
        // No opt-out of its own: sandboxed as the person's own new chat would be.
        without_sandbox: None,
        held: None,
        grants: Default::default(),
        // The person's press on Try it, in the window.
        made: purlis_core::sandbox::Made::Window,
    };
    // Readied as the pool's runner judges it, since the runner composes it (#2446): on a Linux
    // desktop a sandboxed Claude Code chat runs only on a sandbox-only profile, which no pool
    // keeps, and on the runner it runs wrapped on the profile the Sign-ins step kept.
    let ready = match purlis_core::start::ready_for_a_runner(&start, &root) {
        Ok(ready) => ready,
        Err(why) => return Ok(failed(crate::asking::start_refused(held, why), None)),
    };
    let chat = Chat {
        program: ready.program.clone(),
        args: Vec::new(),
        cwd: ready.cwd.clone(),
        name,
        resume: ready.session.clone(),
        active: false,
        profile: Some(profile.clone()),
        persona: None,
        show_footer: false,
        pinned: false,
        number: Some(number),
        label: Some(format!("Try it on {pool}")),
        from: None,
        renamed_from: None,
        // On this pool, whatever the project's or its workspaces' own setting says (#4536).
        runs_on: Some(purlis_core::machine::StartChoice::Pool(pool.to_owned())),
        // It lives for seconds: a relaunch after a quit mid-try never puts it back (#4976).
        unrecorded: true,
        ..Default::default()
    };
    // Watched before it starts, so its first hook is never missed.
    let heard = held.hooks().skill_runs().watch(number);
    let mut chat_held = TryChat {
        held,
        number,
        session: None,
    };
    if trying_now.cancelled() {
        return Ok(CANCELLED);
    }
    // A start the person can cancel waits for its runner without a limit of its own, so Try it
    // keeps one: a page reloaded mid-try has no Cancel to press, and a runner that keeps its link
    // and never answers would hold the pool's try for good.
    let backstop = Backstop::after(TRY_STARTS_WITHIN, &trying_now.1);
    // Its own Cancel stops the start as the picker's does (#4976): the wait for the runner ends,
    // and a chat that comes up after is closed.
    let started = crate::hostedsessions::cancelled_by(std::sync::Arc::clone(&trying_now.1), || {
        held.chats().start_ready(&chat, &ready, TRY_SIZE)
    });
    let ran_out = || {
        failed(
            format!(
                "The runner of {pool} didn't answer within {}. Check the Pool step, then try \
                 again.",
                said_as_time(TRY_STARTS_WITHIN)
            ),
            None,
        )
    };
    let session = match started {
        Ok(session) => session,
        Err(_) if backstop.ran_out() => return Ok(ran_out()),
        Err(_) if trying_now.cancelled() => return Ok(CANCELLED),
        Err(why) => {
            let step = step_of_a_refused_start(&why);
            return Ok(failed(crate::asking::start_refused(held, why), step));
        }
    };
    chat_held.session = Some(session);
    tracing::info!("purlis: Try it started chat {number} on pool {pool}");
    let ended = waited_for_its_start(
        &heard,
        pool,
        TRY_BEGINS_WITHIN,
        || held.chats().sessions().running().contains(&session),
        || trying_now.cancelled(),
    )
    .err();
    drop(chat_held);
    match ended {
        Some(NotStarted::Cancelled) if backstop.ran_out() => return Ok(ran_out()),
        Some(NotStarted::Cancelled) => return Ok(CANCELLED),
        Some(NotStarted::Failed(why)) => return Ok(failed(why, None)),
        // The limit ran out as the chat closed: said, not read as the person's Cancel.
        None if backstop.ran_out() => return Ok(ran_out()),
        None => {}
    }
    // The chat's own limit is spent with the chat: the forge check keeps one of its own, so that
    // a runner that stalls there never reads as the person's Cancel.
    drop(backstop);
    // With its chat closed, a Probe on the same runner proves gh and git push by their exits
    // (#8288). What it finds is said beside the chat's proof: it never undoes it. A cancel during
    // it keeps nothing, as a cancel anywhere in Try it does, so the proof is recorded after it.
    let forge = forge_proved(
        held,
        config,
        &ForgeTry {
            pool,
            workspace: &workspace,
            workspace_dir: &cwd,
            profile: &profile,
        },
        trying_now,
    );
    let Some(forge) = tried_unless_cancelled(forge, trying_now, || {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        poolsetup::tried(config, pool, at).map_err(|why| {
            format!("A chat started on {pool}, and purlis couldn't keep that it did: {why}")
        })
    })?
    else {
        return Ok(CANCELLED);
    };
    Ok(PoolSetupTried {
        failed: None,
        cancelled: false,
        link: link_measured(config, docker, pool),
        forge,
        workspace: Some(workspace),
    })
}

/// **Records the pool as tried, unless the person cancelled** (#8288): a Cancel that lands as the
/// Probe ends, or after it, keeps nothing, as a Cancel anywhere in Try it does. None where it
/// did not record.
#[cfg(unix)]
fn tried_unless_cancelled(
    forge: Option<Vec<PoolSetupCheck>>,
    trying_now: &Trying,
    record: impl FnOnce() -> Result<(), String>,
) -> Result<Option<Vec<PoolSetupCheck>>, String> {
    let Some(forge) = forge else {
        return Ok(None);
    };
    if trying_now.cancelled() {
        return Ok(None);
    }
    record()?;
    Ok(Some(forge))
}

/// What Try it's forge lines are proved on.
#[cfg(unix)]
#[cfg_attr(not(feature = "forge-wiring"), allow(dead_code))]
struct ForgeTry<'a> {
    pool: &'a str,
    workspace: &'a str,
    workspace_dir: &'a std::path::Path,
    profile: &'a str,
}

/// One forge line: `gh` or `git push`, with `verdict` `ok`, `missing` or `skip`.
#[cfg(unix)]
fn forge_line(verdict: &str, title: &str, more: Option<&str>) -> PoolSetupCheck {
    PoolSetupCheck {
        about: "identity".to_owned(),
        verdict: verdict.to_owned(),
        title: title.to_owned(),
        more: more.map(str::to_owned),
        took_ms: None,
        waiting_on: None,
    }
}

/// **Both forge lines unchecked, for `why`** (#8288): what the person reads where a Probe was not
/// run or did not say. A line that was not checked is never an `ok`.
#[cfg(unix)]
pub(crate) fn forge_lines_unchecked(why: &str) -> Vec<PoolSetupCheck> {
    vec![
        forge_line("skip", "gh wasn't checked", Some(why)),
        forge_line("skip", "git push wasn't checked", Some(why)),
    ]
}

/// **Try it's forge lines, read from a Probe's exit** (#8288, ADR 0128): `gh` and the dry-run
/// `git push`, each `ok`, `missing` or `skip`. Nothing the Probe printed is read (ADR 0076).
#[cfg(all(unix, feature = "forge-wiring"))]
fn forge_lines_of(probed: &crate::forgeroute::probe::Probed) -> Option<Vec<PoolSetupCheck>> {
    use crate::forgeroute::probe::{NotChecked, Probed};
    use purlis_session_protocol::probe::{Line, Reading};
    Some(match probed {
        Probed::Cancelled => return None,
        Probed::Read { reading, repo } => {
            let line = |name: &str, line: Line, ok: String, missing: String, more: &str| match line
            {
                Line::Passed => forge_line("ok", &ok, None),
                Line::Failed => forge_line("missing", &missing, Some(more)),
                Line::NotChecked => forge_line(
                    "skip",
                    &format!("{name} wasn't checked"),
                    Some("The check before it failed."),
                ),
            };
            vec![
                line(
                    "gh",
                    reading.gh(),
                    "gh works as your sign-in".to_owned(),
                    "gh failed on the pool's runner".to_owned(),
                    "gh couldn't reach the forge with this sign-in from there. Check the Forge \
                     sign-in step and that the forge answers from the runner, then try again.",
                ),
                line(
                    "git push",
                    reading.push(),
                    format!("git push to {repo} works (a dry run, nothing pushed)"),
                    format!("git push to {repo} failed on the pool's runner"),
                    "git couldn't push to this repository from there. Check that your sign-in may \
                     push to it and that the forge answers from the runner, then try again.",
                ),
            ]
        }
        Probed::NotChecked(NotChecked::NoClone) => forge_lines_unchecked(
            "No clone in this workspace is on a forge purlis serves, so there was nothing to push to.",
        ),
        Probed::NotChecked(NotChecked::TokenConnection) => {
            forge_lines_unchecked(POOL_ON_A_TOKEN_CONNECTION)
        }
        Probed::NotChecked(NotChecked::HostBefore) => forge_lines_unchecked(RUNNER_BEFORE_PROBES),
        Probed::NotChecked(NotChecked::Refused(why)) => forge_lines_unchecked(why),
        Probed::NotChecked(NotChecked::NoRoute) => forge_lines_unchecked(
            "purlis couldn't make a route for this repository just now, so nothing was checked. \
             Check that your forge answers and the repository is one you signed in for, then try \
             again.",
        ),
        // `gh` ran and passed before the check could not go on, and the push was never tried.
        Probed::NotChecked(NotChecked::Reading(Reading::NotSetUp)) => vec![
            forge_line("ok", "gh works as your sign-in", None),
            forge_line(
                "skip",
                "git push wasn't checked",
                Some("The runner couldn't set the push up, so it proved nothing. Try again."),
            ),
        ],
        Probed::NotChecked(NotChecked::Reading(_)) => {
            forge_lines_unchecked(THE_CHECK_DID_NOT_FINISH)
        }
    })
}

/// What Try it says where the pool's runner is not paired with this machine (#8288, N5).
#[cfg(unix)]
pub(crate) const POOL_ON_A_TOKEN_CONNECTION: &str = "This pool's runner uses its own token connection, so gh and git push there don't use your \
     sign-in. Try it checks them where your sign-in reaches the runner.";

/// What Try it says where the runner's purlis is before the one that runs a Probe (#8288, N5).
#[cfg(all(unix, feature = "forge-wiring"))]
const RUNNER_BEFORE_PROBES: &str = "The runner's purlis is older than the one that checks gh and git push. Update the runner, \
     then try again.";

/// **Runs the Probe and says its two lines** (#8288): none where the person cancelled it.
#[cfg(all(unix, feature = "forge-wiring"))]
fn forge_proved(
    held: &std::sync::Arc<crate::planes::Held>,
    config: &std::path::Path,
    of: &ForgeTry<'_>,
    trying_now: &Trying,
) -> Option<Vec<PoolSetupCheck>> {
    let ask = crate::forgeroute::probe::ProbeAsk {
        project: held.root(),
        pool: of.pool,
        workspace: of.workspace,
        workspace_dir: of.workspace_dir,
        profile: of.profile,
    };
    proved_within(FORGE_CHECK_WITHIN, &trying_now.1, |cancel| {
        crate::forgeroute::probe::probe_a_pool_runner(config, &ask, |probe| {
            held.chats().sessions().run_probe(probe, cancel)
        })
    })
}

/// **The longest Try it waits on its forge check**, its start included: past the longest a Probe
/// runs, and short of a try nobody can end.
#[cfg(all(unix, feature = "forge-wiring"))]
const FORGE_CHECK_WITHIN: std::time::Duration = std::time::Duration::from_secs(180);

/// How often the forge check's wait looks whether the person cancelled Try it.
#[cfg(all(unix, feature = "forge-wiring"))]
const FORGE_CHECK_LOOKS_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// **Runs the forge check under a cancel of its own** (#8288), which the person's Cancel sets,
/// and so does `within` running out. Only the person's keeps nothing: a check that ran out of
/// time says it didn't finish, and the chat's proof is kept. None where the person cancelled.
#[cfg(all(unix, feature = "forge-wiring"))]
fn proved_within(
    within: std::time::Duration,
    person: &Cancel,
    check: impl FnOnce(&Cancel) -> crate::forgeroute::probe::Probed,
) -> Option<Vec<PoolSetupCheck>> {
    use std::sync::atomic::Ordering;
    let cancel = Cancel::default();
    let ran_out = std::sync::atomic::AtomicBool::new(false);
    let probed = std::thread::scope(|scope| {
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let (cancel, ran_out) = (&cancel, &ran_out);
        scope.spawn(move || {
            let began = std::time::Instant::now();
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                ended.recv_timeout(FORGE_CHECK_LOOKS_EVERY)
            {
                if person.load(Ordering::SeqCst) {
                    cancel.store(true, Ordering::SeqCst);
                    return;
                }
                if began.elapsed() >= within {
                    ran_out.store(true, Ordering::SeqCst);
                    cancel.store(true, Ordering::SeqCst);
                    return;
                }
            }
        });
        let probed = check(cancel);
        // The watching thread hears the end of the check as the channel closes, a panic too.
        drop(done);
        probed
    });
    // Out of time with nothing read, whatever the wait it ran out in came back as: that answer is
    // of the cancel this set, not of anything the person or the runner said.
    let out_of_time = ran_out.load(Ordering::SeqCst) && !person.load(Ordering::SeqCst);
    if out_of_time && !matches!(probed, crate::forgeroute::probe::Probed::Read { .. }) {
        return Some(forge_lines_unchecked(THE_CHECK_DID_NOT_FINISH));
    }
    forge_lines_of(&probed)
}

/// What Try it says where the forge check did not finish on the runner (#8288).
#[cfg(all(unix, feature = "forge-wiring"))]
const THE_CHECK_DID_NOT_FINISH: &str =
    "The check didn't finish on the runner, so it proved nothing. Try again.";

/// Without the forge routes, gh and git push there are the runner's own (#8288, N5).
#[cfg(all(unix, not(feature = "forge-wiring")))]
fn forge_proved(
    _held: &std::sync::Arc<crate::planes::Held>,
    _config: &std::path::Path,
    _of: &ForgeTry<'_>,
    _trying_now: &Trying,
) -> Option<Vec<PoolSetupCheck>> {
    Some(forge_lines_unchecked(POOL_ON_A_TOKEN_CONNECTION))
}

/// **Try it's line for the link** (#6272, ADR 0123 §6): the round trip to the machine of pool
/// `pool`, where it is on another machine, measured over the connection its link rides.
#[cfg(unix)]
fn link_measured(
    config: &std::path::Path,
    docker: Option<&purlis_core::dockerpool::Docker>,
    pool: &str,
) -> Option<PoolSetupCheck> {
    let kept = purlis_core::runners::pools(config)
        .ok()?
        .into_iter()
        .find(|one| one.name() == pool)?;
    // The link's round trip is a real one: how long it took is said beside it (#7191).
    let check = purlis_core::poolsetup::doctoring::link_of(docker?, &kept)?;
    Some(PoolSetupCheck {
        about: word(&check.about),
        verdict: word(&check.verdict),
        title: check.title,
        more: check.more,
        took_ms: check.took_ms,
        waiting_on: check.waiting_on,
    })
}

/// One pool as the chat picker offers it (#4484, D on #4469).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolInPicker {
    pub pool: String,
    /// False where a chat can't start there: the picker doesn't offer it.
    pub offered: bool,
    /// "Setup not finished", and why: where setup isn't finished, and where a chat can't start.
    pub said: Option<String>,
}

/// Every pool `config` keeps, as a picker offers it: the chat picker's, and "Ask <persona>…"'s
/// (#9727).
#[cfg(unix)]
pub(crate) fn pools_in_the_picker(config: &std::path::Path) -> Result<Vec<PoolInPicker>, String> {
    use purlis_core::poolsetup::{InThePicker, in_the_picker};
    let pools = purlis_core::runners::pool_names(config).map_err(|why| why.to_string())?;
    Ok(in_the_picker(config, &pools)
        .into_iter()
        .map(|(pool, standing)| {
            let (offered, said) = match standing {
                InThePicker::Offered => (true, None),
                InThePicker::NotFinished(said) => (true, Some(said)),
                InThePicker::NotOffered(said) => (false, Some(said)),
            };
            PoolInPicker {
                pool,
                offered,
                said,
            }
        })
        .collect())
}

/// **How each pool this machine keeps stands in the chat picker of `plane`** (#4484): read from
/// what this machine keeps and its forge accounts (#8244), with nothing asked of Docker, a runner
/// or the keychain. A plane that isn't open is refused. It changes nothing.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_in_the_picker(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<PoolInPicker>, String> {
    planes.held(&plane)?;
    #[cfg(unix)]
    {
        crate::answer(
            "pool_setup_in_the_picker",
            "reading how your pools stand",
            move || pools_in_the_picker(&config_root()?),
        )
        .await
    }
    // No pool runs here.
    #[cfg(not(unix))]
    {
        Ok(Vec::new())
    }
}

/// **Opens the Docker app**, on the person's press, where this system has one to open. Refused
/// elsewhere, with what to do instead.
#[tauri::command]
#[specta::specta]
pub async fn pool_setup_open_docker() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        crate::answer("pool_setup_open_docker", "opening Docker", || {
            let opened = purlis_core::forklock::output(
                std::process::Command::new("/usr/bin/open").args(["-a", "Docker"]),
            )
            .map_err(|why| why.to_string())?;
            if opened.status.success() {
                Ok(())
            } else {
                Err("purlis couldn't open Docker. Open it the way you usually do.".to_owned())
            }
        })
        .await
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("purlis can't open Docker here. Start it the way you usually do.".to_owned())
    }
}

#[cfg(all(test, unix))]
mod tests {
    /// The app on Tauri's mock runtime with two windows, and what each hears of
    /// [`super::POOL_SETUP_STARTED`]: its payload, and the machine on file as it was heard.
    #[expect(clippy::type_complexity, reason = "one test helper's answer")]
    fn two_windows_hearing(
        config: &std::path::Path,
    ) -> (
        tauri::App<tauri::test::MockRuntime>,
        std::sync::mpsc::Receiver<(&'static str, serde_json::Value, Option<String>)>,
    ) {
        use tauri::Listener;
        let app = tauri::test::mock_builder()
            .build(tauri_context!(test = true))
            .expect("the app builds");
        let (heard, hears) = std::sync::mpsc::channel();
        for label in ["main", "window-2"] {
            let (heard, config) = (heard.clone(), config.to_path_buf());
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .expect("a window")
                .listen(super::POOL_SETUP_STARTED, move |event| {
                    let on_file = purlis_core::poolsetup::read_choices(&config).expect("choices");
                    let said = serde_json::from_str(event.payload()).expect("a payload");
                    let _ = heard.send((label, said, on_file.connect.map(|one| one.route)));
                });
        }
        (app, hears)
    }

    /// **Every window hears which setup Add replaced, once the machine picked is on file**
    /// (#9952): a window that hears it reads the setup again, and one read before the machine
    /// was written would write its next step over it.
    #[test]
    fn add_a_pool_tells_every_window_what_it_replaced_once_the_machine_picked_is_kept() {
        let config = tempfile::tempdir().expect("a folder");
        purlis_core::poolsetup::choose_name(config.path(), Some("builds")).expect("a name kept");
        let (app, hears) = two_windows_hearing(config.path());
        let on = super::PoolSetupPrefill {
            route: "ssh://me@build-box".to_owned(),
            context: None,
        };

        let added = super::add_and_tell(app.handle(), "main", config.path(), Some(&on));

        let left = super::PoolSetupLeft {
            pool: None,
            name: Some("builds".to_owned()),
            kind: None,
        };
        assert_eq!(
            added,
            Ok(super::PoolSetupAdded {
                left: Some(left),
                unpicked: None,
            })
        );
        let mut told: Vec<_> = hears.try_iter().collect();
        told.sort_by_key(|(label, ..)| *label);
        let said = serde_json::json!({
            "window": "main",
            "left": { "pool": null, "name": "builds", "kind": null },
        });
        let on_file = Some("ssh://me@build-box".to_owned());
        assert_eq!(
            told,
            [
                ("main", said.clone(), on_file.clone()),
                ("window-2", said, on_file),
            ]
        );
    }

    /// A machine that can't be kept leaves the new setup standing, so the windows hear of it
    /// all the same (#9952).
    #[test]
    fn add_a_pool_tells_every_window_though_the_machine_picked_was_refused() {
        let config = tempfile::tempdir().expect("a folder");
        purlis_core::poolsetup::choose_name(config.path(), Some("builds")).expect("a name kept");
        let (app, hears) = two_windows_hearing(config.path());
        let on = super::PoolSetupPrefill {
            route: format!("ssh://me@{}", "b".repeat(600)),
            context: None,
        };

        let added = super::add_and_tell(app.handle(), "main", config.path(), Some(&on));

        assert!(added.expect("a new setup").unpicked.is_some());
        assert_eq!(hears.try_iter().count(), 2);
    }

    /// Nothing chosen before is nothing replaced, so no window starts its setup over (#9952).
    #[test]
    fn add_a_pool_that_replaced_nothing_tells_no_window() {
        let config = tempfile::tempdir().expect("a folder");
        let (app, hears) = two_windows_hearing(config.path());

        let added = super::add_and_tell(app.handle(), "main", config.path(), None);

        assert_eq!(added.expect("a new setup").left, None);
        assert_eq!(hears.try_iter().count(), 0);
    }

    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::{
        NotStarted, OLDER_RUNNER_OWN_IMAGE, OlderRunner, RunnerUpdate, links_back_once_trusted,
        runner_update, said_as_time, step_of_a_refused_start, waited_for_its_start,
    };
    use crate::dockerpools::RunnerImageOffered;
    use crate::skillrun::Watched;
    use purlis_core::poolsetup::StepId;

    /// **Try it's forge lines are read from a Probe's exit and nothing else** (#8288, ADR 0076):
    /// a pass is two `ok` lines, a failed gh leaves push unchecked, and a Probe that did not say
    /// is never an `ok`.
    #[cfg(feature = "forge-wiring")]
    #[test]
    fn try_its_forge_lines_say_only_what_the_probes_exit_proved() {
        use crate::forgeroute::probe::{NotChecked, Probed};
        use purlis_session_protocol::probe::Reading;
        let read = |reading| Probed::Read {
            reading,
            repo: "acme/app".to_owned(),
        };
        let verdicts = |probed: &Probed| -> Vec<String> {
            super::forge_lines_of(probed)
                .expect("lines")
                .into_iter()
                .map(|line| line.verdict)
                .collect()
        };

        assert_eq!(verdicts(&read(Reading::Passed)), ["ok", "ok"]);
        assert_eq!(verdicts(&read(Reading::GhFailed)), ["missing", "skip"]);
        assert_eq!(verdicts(&read(Reading::PushFailed)), ["ok", "missing"]);
        for not in [
            NotChecked::NoClone,
            NotChecked::TokenConnection,
            NotChecked::NoRoute,
            NotChecked::HostBefore,
            NotChecked::Refused("no".to_owned()),
            NotChecked::Reading(Reading::DidNotFinish),
        ] {
            assert_eq!(
                verdicts(&Probed::NotChecked(not.clone())),
                ["skip", "skip"],
                "{not:?}"
            );
        }
        // The check could not go on after gh passed: gh is said, the push is not.
        assert_eq!(
            verdicts(&Probed::NotChecked(NotChecked::Reading(Reading::NotSetUp))),
            ["ok", "skip"]
        );
        assert!(super::forge_lines_of(&Probed::Cancelled).is_none());
    }

    /// **A pool on a token connection, or a runner before 1.108, says so** (#8288, N5).
    #[cfg(feature = "forge-wiring")]
    #[test]
    fn a_pool_on_a_token_connection_or_an_older_runner_says_why_nothing_was_checked() {
        use crate::forgeroute::probe::{NotChecked, Probed};
        let why = |not| {
            super::forge_lines_of(&Probed::NotChecked(not)).expect("lines")[0]
                .more
                .clone()
                .unwrap_or_default()
        };

        assert!(why(NotChecked::TokenConnection).contains("token connection"));
        for said in [
            why(NotChecked::TokenConnection),
            why(NotChecked::HostBefore),
            why(NotChecked::NoRoute),
        ] {
            assert!(
                !said.contains("desktop"),
                "this machine, not this desktop: {said}"
            );
        }
        assert!(why(NotChecked::HostBefore).contains("Update the runner"));
        assert!(!why(NotChecked::NoRoute).contains("token connection"));
        assert!(why(NotChecked::NoRoute).contains("couldn't make a route"));
    }

    /// #8650: Replace the runner is offered where the pool is of purlis's own image and this
    /// version's runner image is known; otherwise the step says why in a sentence.
    #[test]
    fn replace_the_runner_is_offered_only_where_this_versions_image_is_known() {
        let ours = || {
            Ok(RunnerImageOffered::Ours {
                image: "ghcr.io/purlis/runner@sha256:aa".to_owned(),
            })
        };
        assert_eq!(
            runner_update(OlderRunner::Move, ours()),
            RunnerUpdate::Offered
        );

        let not_offered = |way, offered| match runner_update(way, offered) {
            RunnerUpdate::NotOffered { why } => why,
            RunnerUpdate::Offered => panic!("offered"),
        };
        assert!(
            not_offered(OlderRunner::Move, Ok(RunnerImageOffered::NoneNamed))
                .contains("this version's release has no runner image")
        );
        assert!(
            not_offered(
                OlderRunner::Move,
                Ok(RunnerImageOffered::Newer {
                    image: "ghcr.io/purlis/runner@sha256:bb".to_owned(),
                    version: "0.5.2-dev.2723".to_owned(),
                })
            )
            .contains("0.5.2-dev.2723")
        );
        assert!(
            not_offered(OlderRunner::Move, Ok(RunnerImageOffered::LocalBuild))
                .contains("local build")
        );
        assert!(
            not_offered(OlderRunner::Move, Err("the network is down".to_owned()))
                .contains("the network is down")
        );
        // The same words the step says beside a profile an older runner can't take (#5175).
        assert_eq!(
            not_offered(OlderRunner::OwnImage, ours()),
            OLDER_RUNNER_OWN_IMAGE
        );
        // Only a pool gone from this desktop's Docker pools since its refusal reads as no Docker
        // pool: a cluster pool's runner is never this desktop's, so it marks no runner behind.
        assert!(
            not_offered(OlderRunner::Cluster, ours())
                .contains("no longer one of this desktop's Docker pools")
        );
    }

    /// #7187: a host key the person trusts brings the link back; one that does not hold does not.
    #[test]
    fn a_trusted_host_key_takes_the_link_at_once_and_a_failed_trust_does_not() {
        let mut linked = 0;
        links_back_once_trusted(true, || linked += 1);
        assert_eq!(linked, 1);
        links_back_once_trusted(false, || linked += 1);
        assert_eq!(linked, 1);
    }

    const RUNNING: fn() -> bool = || true;
    const NOT_CANCELLED: fn() -> bool = || false;

    #[test]
    fn try_it_passes_on_its_chats_start_hook_and_nothing_before_it() {
        let (tell, heard) = channel();
        tell.send(Watched::TurnEnded).unwrap();
        tell.send(Watched::Began).unwrap();
        assert_eq!(
            waited_for_its_start(
                &heard,
                "dev-box",
                Duration::from_secs(5),
                RUNNING,
                NOT_CANCELLED
            ),
            Ok(())
        );
    }

    #[test]
    fn a_chat_that_ends_before_it_starts_fails_try_it_at_once() {
        let (tell, heard) = channel();
        tell.send(Watched::Closed).unwrap();
        let why = failed_with(waited_for_its_start(
            &heard,
            "dev-box",
            Duration::from_secs(60),
            RUNNING,
            NOT_CANCELLED,
        ));
        assert!(why.contains("ended before it had started"), "{why}");
    }

    #[test]
    fn a_chat_that_never_reports_its_start_fails_try_it_once_the_wait_is_over() {
        let (_tell, heard) = channel();
        let why = failed_with(waited_for_its_start(
            &heard,
            "dev-box",
            Duration::from_millis(50),
            RUNNING,
            NOT_CANCELLED,
        ));
        assert!(why.contains("didn't start within"), "{why}");
    }

    #[test]
    fn a_chat_whose_program_is_gone_fails_try_it_at_once_and_says_it_ended() {
        let (_tell, heard) = channel();
        let began = std::time::Instant::now();
        let why = failed_with(waited_for_its_start(
            &heard,
            "dev-box",
            Duration::from_secs(60),
            || false,
            NOT_CANCELLED,
        ));
        assert!(why.contains("ended before it had started"), "{why}");
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "it waited out the minute"
        );
    }

    fn failed_with(waited: Result<(), NotStarted>) -> String {
        match waited {
            Err(NotStarted::Failed(why)) => why,
            other => panic!("it didn't fail: {other:?}"),
        }
    }

    /// **A Cancel that lands as the Probe ends keeps nothing** (#8288): the pool is not recorded
    /// as tried, and the window is told it was cancelled, as for a cancel anywhere in Try it.
    #[test]
    fn a_cancel_that_lands_as_the_probe_ends_does_not_record_the_pool_as_tried() {
        let trying = super::Trying::on("cancel-racing-the-probe").unwrap();
        let recorded = std::cell::Cell::new(false);
        let forge = || {
            Some(vec![super::forge_line(
                "ok",
                "gh works as your sign-in",
                None,
            )])
        };

        // The cancel is pressed while the Probe's end is already on its way back.
        trying.1.store(true, std::sync::atomic::Ordering::SeqCst);
        let kept = super::tried_unless_cancelled(forge(), &trying, || {
            recorded.set(true);
            Ok(())
        });

        assert!(matches!(kept, Ok(None)), "{kept:?}");
        assert!(
            !recorded.get(),
            "a cancelled try recorded the pool as tried"
        );
    }

    /// And a try that is not cancelled records it, with the lines it read.
    #[test]
    fn a_try_that_is_not_cancelled_records_the_pool_as_tried_with_its_forge_lines() {
        let trying = super::Trying::on("probe-ended-in-peace").unwrap();
        let recorded = std::cell::Cell::new(false);

        let kept = super::tried_unless_cancelled(
            Some(vec![super::forge_line(
                "ok",
                "gh works as your sign-in",
                None,
            )]),
            &trying,
            || {
                recorded.set(true);
                Ok(())
            },
        );

        assert_eq!(
            kept.map(|lines| lines.map(|lines| lines.len())),
            Ok(Some(1))
        );
        assert!(recorded.get());
    }

    /// A forge check that stalls until its cancel is set, as one whose runner never answers.
    #[cfg(feature = "forge-wiring")]
    fn stalls(cancel: &super::Cancel) -> crate::forgeroute::probe::Probed {
        let began = std::time::Instant::now();
        while !cancel.load(std::sync::atomic::Ordering::SeqCst) {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "its cancel was never set"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        crate::forgeroute::probe::Probed::Cancelled
    }

    /// **A forge check that stalls says it didn't finish, and the pool is still recorded as
    /// tried** (#8288): the chat's proof stands, and nothing reads as the person's Cancel.
    #[cfg(feature = "forge-wiring")]
    #[test]
    fn a_forge_check_that_stalls_says_it_did_not_finish_and_keeps_the_chats_proof() {
        let trying = super::Trying::on("forge-check-stalls").unwrap();
        let recorded = std::cell::Cell::new(false);

        let lines = super::proved_within(Duration::from_millis(200), &trying.1, stalls);
        let kept = super::tried_unless_cancelled(lines, &trying, || {
            recorded.set(true);
            Ok(())
        });

        let kept = kept.expect("recorded").expect("not read as cancelled");
        assert!(recorded.get(), "the pool is recorded as tried");
        assert_eq!(
            kept.iter().map(|line| &*line.verdict).collect::<Vec<_>>(),
            ["skip", "skip"]
        );
        assert!(
            kept[0]
                .more
                .as_deref()
                .is_some_and(|why| why.contains("didn't finish")),
            "{kept:?}"
        );
        assert!(!trying.cancelled(), "the person pressed nothing");
    }

    /// **Out of time in a wait before the Probe's start, it says the same** (#8288): that wait
    /// comes back as a refusal in the cancel's words, which neither the person nor the runner said.
    #[cfg(feature = "forge-wiring")]
    #[test]
    fn a_forge_check_out_of_time_with_a_refusal_says_it_did_not_finish() {
        use crate::forgeroute::probe::{NotChecked, Probed};
        let trying = super::Trying::on("forge-check-refused-late").unwrap();

        let lines = super::proved_within(Duration::from_millis(200), &trying.1, |cancel| {
            stalls(cancel);
            Probed::NotChecked(NotChecked::Refused(
                "the person cancelled this start".to_owned(),
            ))
        })
        .expect("not read as cancelled");

        assert_eq!(lines.len(), 2, "both forge lines are said: {lines:?}");
        for line in &lines {
            assert!(
                line.more
                    .as_deref()
                    .is_some_and(|why| why.contains("didn't finish")),
                "{lines:?}"
            );
        }
    }

    /// And the person's Cancel during a stalled check still keeps nothing.
    #[cfg(feature = "forge-wiring")]
    #[test]
    fn a_cancel_during_a_stalled_forge_check_keeps_nothing() {
        let trying = super::Trying::on("forge-check-cancelled").unwrap();

        let lines = super::proved_within(Duration::from_secs(60), &trying.1, |cancel| {
            trying.1.store(true, std::sync::atomic::Ordering::SeqCst);
            stalls(cancel)
        });

        assert!(lines.is_none(), "{lines:?}");
    }

    #[test]
    fn a_cancel_ends_try_its_wait_at_once_and_is_no_failure() {
        let (_tell, heard) = channel();
        let began = std::time::Instant::now();
        assert_eq!(
            waited_for_its_start(&heard, "dev-box", Duration::from_secs(60), RUNNING, || true),
            Err(NotStarted::Cancelled)
        );
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "it waited out the minute"
        );
    }

    #[test]
    fn a_try_cancelled_on_one_pool_leaves_a_try_on_another_running() {
        let (one, other) = (
            super::Trying::on("one").unwrap(),
            super::Trying::on("other").unwrap(),
        );
        assert!(
            super::Trying::on("one").is_none(),
            "a second press runs alongside the first"
        );
        assert!(super::cancel_trying("one"));
        assert!(one.cancelled());
        assert!(!other.cancelled());
        assert!(
            !super::cancel_trying("nowhere"),
            "there was no try to cancel"
        );
    }

    #[test]
    fn a_try_s_backstop_cancels_it_once_its_time_is_out_and_says_it_ran_out() {
        let cancel = super::Cancel::default();
        let backstop = super::Backstop::after(Duration::from_millis(20), &cancel);
        let began = std::time::Instant::now();
        while !cancel.load(std::sync::atomic::Ordering::SeqCst) {
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "it never ran out"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(backstop.ran_out());
    }

    #[test]
    fn a_try_that_ends_first_is_never_cancelled_by_its_backstop() {
        let cancel = super::Cancel::default();
        drop(super::Backstop::after(Duration::from_millis(50), &cancel));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!cancel.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn a_start_its_runner_found_signed_out_sends_the_person_to_sign_ins() {
        let refused = "work is not signed in on the runner of pool dev-box. Nothing was started.";
        assert_eq!(step_of_a_refused_start(refused), Some(StepId::Signins));
        assert_eq!(step_of_a_refused_start("the runner did not answer"), None);
    }

    #[test]
    fn a_wait_is_said_in_words_with_its_unit_counted() {
        assert_eq!(said_as_time(Duration::from_secs(120)), "2 minutes");
        assert_eq!(said_as_time(Duration::from_secs(60)), "1 minute");
        assert_eq!(said_as_time(Duration::from_secs(1)), "1 second");
    }
}
