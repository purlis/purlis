// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A start with no launch is composed in the host (#2171): its binary composes it from the
//! project's own files, and what the window starts beside a start of its own the host starts
//! here. The chat is issued its token by its project's channel, its confinement is the program's
//! own from the first and asks nobody, and what the start decided reaches the host's event log.
//! The binary's composition is a stand-in here; the core's is the app's behaviour suite.

#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use purlis_host::standin::{StandInConfines, StandIns};
use purlis_host::{Channel, Compose, Ended, HandOn, Hear, Hosting, Record, ToCompose};
use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::link;
use purlis_session_protocol::session::{
    self, Beside, Client, ConfinePlan, Layer, Listed, ProgramKind, Reporting, StartProgram,
};
use purlis_terminal::session::Spec;
use serde_json::json;
use tokio::io::duplex;

const PROJECT: &str = "01J9PRJCT00000000000000000";
const PATIENCE: Duration = Duration::from_secs(5);

static HELD: std::sync::LazyLock<Credentials> =
    std::sync::LazyLock::new(|| Credentials::mint().unwrap());

/// Composes a start with no launch as its binary would: it asks the host for the confinement
/// it plans and writes what it decided, then runs `/bin/echo` naming its confinement and its
/// token. A start whose first message is `refuse` is refused once its confinement is started.
struct ComposesItself;

impl Compose for ComposesItself {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<Spec, String> {
        assert!(starting.start.launch.is_none(), "a start the host composes");
        let confined = starting.beside.confine(&plan())?;
        starting.beside.record(json!({ "decided": "sandboxed" }))?;
        if starting.start.first_message.as_deref() == Some("refuse") {
            return Err("this one is refused".into());
        }
        // Armed with a skill, as the core's composition says each it armed (#4218).
        if starting.start.first_message.as_deref() == Some("armed") {
            starting.beside.armed(vec![armed_skill()]);
        }
        // Without a skill its persona names, as the core's composition says (#2977).
        if starting.start.first_message.as_deref() == Some("lacking") {
            starting.beside.not_there(not_there());
        }
        let mut spec = Spec::new("/bin/echo", starting.size);
        spec.env
            .push(("CONFINED".into(), confined.confinement.into()));
        spec.env.push((
            "TOKEN".into(),
            starting
                .reporting
                .map(|reporting| reporting.token.clone())
                .unwrap_or_default()
                .into(),
        ));
        let ids = |id: &Option<String>| id.clone().unwrap_or_default().into();
        spec.env.push(("CHAT".into(), ids(&starting.start.program)));
        spec.env.push(("RUN".into(), ids(&starting.start.run)));
        spec.env
            .push(("STARTED_BY".into(), starting.started_by.word().into()));
        Ok(spec)
    }
}

fn armed_skill() -> session::ArmedSkill {
    session::ArmedSkill {
        name: "deploy".into(),
        level: "project".into(),
    }
}

fn not_there() -> session::SkillsNotThere {
    session::SkillsNotThere {
        missing: vec!["superpowers:test-driven-development".into()],
        no_built_in: vec!["purlis-secret".into()],
        no_workspace: vec!["workspaces/ghost:x".into()],
        broken: vec![session::SkillNotLoaded {
            name: "half-made".into(),
            level: "project".into(),
            local: false,
            why: "its SKILL.md opens with no frontmatter".into(),
        }],
        ..Default::default()
    }
}

fn plan() -> ConfinePlan {
    ConfinePlan {
        listed: vec![Listed {
            host: "api.anthropic.com".into(),
            layer: Layer::Open,
        }],
        never: Vec::new(),
        withdrawn: Vec::new(),
        anything: false,
        tunnel_ports: vec![443],
        plain_ports: vec![80],
        any_port: false,
        beside: Beside::Wrapped,
        given: Vec::new(),
        forge: None,
    }
}

struct Hears;

impl Hear for Hears {
    fn open(
        &self,
        _project: &str,
        _path: &Path,
        _hand_on: HandOn,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(Some(Arc::new(TokenPerChat)))
    }
}

struct TokenPerChat;

impl Channel for TokenPerChat {
    fn report_to(&self, number: u32) -> Result<Reporting, String> {
        Ok(Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("token-{number}"),
        })
    }
    fn bind(&self, _number: u32, _pid: u32) {}
    fn ended(&self, _number: u32, _pid: u32) {}
    fn forget(&self, _number: u32) {}
    fn replied(&self, _id: u64, _reply: serde_json::Value) {}
}

/// The host's event log: what was written in it.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<serde_json::Value>>>);

impl Record for Log {
    fn record(&self, entry: serde_json::Value) -> Result<(), String> {
        self.0.lock().unwrap().push(entry);
        Ok(())
    }

    fn ended(&self, _ended: &Ended<'_>) {}
}

struct Linked {
    hosting: Hosting,
    client: Client,
    runs: StandIns,
    confines: StandInConfines,
    log: Log,
    _project: tempfile::TempDir,
}

async fn linked() -> Linked {
    linked_as(Scope::LocalUi).await
}

/// [`linked`], the start's link admitted as `scope`; the project is held on a window's link.
async fn linked_as(scope: Scope) -> Linked {
    let (runs, confines, log) = (
        StandIns::default(),
        StandInConfines::default(),
        Log::default(),
    );
    let hosting = Hosting::with(ComposesItself, runs.clone(), Hears, confines.clone())
        .recording_with(log.clone());
    let kept = hosting.clone();
    let (a, b) = duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    tokio::spawn(session::serve(served.unwrap(), hosting.clone(), None));
    let (window, _views, _events) = Client::new(client.unwrap());
    let project = tempfile::tempdir().unwrap();
    window
        .hold_project(PROJECT, project.path().to_str().unwrap())
        .await
        .expect("held");
    let client = if scope == Scope::LocalUi {
        window
    } else if scope == Scope::RemoteLink {
        std::mem::forget(window);
        Client::new(over_the_link_between_hosts(hosting).await).0
    } else {
        let (a, b) = duplex(256 * 1024);
        let (client, served) = tokio::join!(
            link::connect(a, session::speaks(), scope, HELD.of(scope)),
            link::serve_any(b, session::speaks(), &HELD)
        );
        tokio::spawn(session::serve(served.unwrap(), hosting, None));
        std::mem::forget(window);
        Client::new(client.unwrap()).0
    };
    Linked {
        hosting: kept,
        client,
        runs,
        confines,
        log,
        _project: project,
    }
}

/// A link to `hosting` as the link between hosts carries it: served as `remote-link`, from the
/// desktop it pinned.
async fn over_the_link_between_hosts(hosting: Hosting) -> link::Link {
    use purlis_session_protocol::hostlink::{self, Handshake, Identity, LinkKey, Liveness, Pinned};
    let identity = |device: &str| Identity {
        device: device.into(),
        key: LinkKey::generate().unwrap(),
    };
    let (desktop, runner) = (
        identity("01JA0DESKT0P00000000000000"),
        identity("01JB0RUNNER0000000000000000"),
    );
    let pinned = |identity: &Identity| Pinned {
        device: identity.device.clone(),
        key: identity.key.public(),
    };
    let (peer, runner_pinned) = (pinned(&desktop), pinned(&runner));
    let (a, b) = duplex(256 * 1024);
    tokio::spawn(async move {
        let answered = hostlink::answer(
            b,
            Handshake::THIS_BUILD,
            &runner,
            &peer,
            Liveness::default(),
        )
        .await
        .unwrap();
        session::serve(answered.link, hosting, None).await
    });
    hostlink::connect(
        a,
        Handshake::THIS_BUILD,
        &desktop,
        &runner_pinned,
        Liveness::default(),
    )
    .await
    .unwrap()
}

fn composed(first_message: Option<&str>) -> StartProgram {
    StartProgram {
        persona: Some("steward".into()),
        profile: Some("work".into()),
        first_message: first_message.map(str::to_owned),
        ..StartProgram::of(PROJECT, ProgramKind::Harness)
    }
}

fn env_of(spec: &Spec, name: &str) -> Option<String> {
    spec.env
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.to_string_lossy().into_owned())
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + PATIENCE;
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "{what} never happened"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_start_with_no_launch_runs_with_its_token_in_a_confinement_of_its_own() {
    let linked = linked().await;

    let program = linked
        .client
        .start_program(composed(None))
        .await
        .expect("started");

    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    assert_eq!(env_of(&spec, "TOKEN").as_deref(), Some("token-1"));
    let started = linked.confines.seen()[0].confine.clone();
    assert_eq!(env_of(&spec, "CONFINED"), Some(started.confinement.clone()));
    assert_eq!(started.project, PROJECT);
    assert_eq!(started.plan, plan());
    assert!(!started.asks, "no window hears what it would ask about");
    assert_eq!(
        *linked.log.0.lock().unwrap(),
        [json!({ "decided": "sandboxed" })]
    );

    linked.client.close(&program).await.expect("closed");
    until("its confinement ends with it", || {
        linked.confines.ended(&started.confinement)
    })
    .await;
}

/// **#8288: a Probe is issued no hook token**: it reports nothing, as nothing it says is read, so
/// its program is handed no socket or token of the project's hooks.
#[tokio::test]
async fn a_probe_is_issued_no_hook_token() {
    let linked = linked().await;
    let mut probe = composed(None);
    probe.kind = ProgramKind::Probe;
    probe.probe_clone = Some("purlis".into());

    linked.client.start_program(probe).await.expect("started");

    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    assert_eq!(env_of(&spec, "TOKEN").as_deref(), Some(""));
}

/// A Probe of project [`PROJECT`] on profile `work`, pushing from `purlis`.
fn a_probe_on_work() -> StartProgram {
    let mut probe = composed(None);
    probe.kind = ProgramKind::Probe;
    probe.probe_clone = Some("purlis".into());
    probe
}

/// **#8288 (PR 2): a running Probe is no chat in what the host lists of its chats**: the window
/// reads a program the host answers as a chat as one it must put back, show or close, and a
/// Probe is none of them. It lives for seconds, and the desktop that started it waits for its end.
#[tokio::test]
async fn a_running_probe_is_no_chat_in_what_the_host_lists() {
    let linked = linked().await;
    let chat = linked
        .client
        .start_program(composed(None))
        .await
        .expect("a chat started");
    linked
        .client
        .start_program(a_probe_on_work())
        .await
        .expect("a probe started");

    let listed = linked.client.list().await.expect("listed");
    let open = linked.client.open_chats_of(PROJECT).await.expect("open");

    assert_eq!(
        listed
            .iter()
            .map(|one| one.chat.as_str())
            .collect::<Vec<_>>(),
        [chat.as_str()],
        "the chats the host lists"
    );
    assert_eq!(open.len(), 1, "the chats the host says are open: {open:?}");
    assert_eq!(
        Some(open[0].number),
        listed[0].number,
        "the one it says is open is the chat"
    );
    // What a window takes back after a relaunch: a Probe, running or ended, is none of it.
    let session::Answer::Programs(taken_back) = linked
        .client
        .call(session::Command::ProgramsOf {
            project: PROJECT.into(),
        })
        .await
        .expect("programs asked")
    else {
        panic!("not a list of programs");
    };
    assert!(
        taken_back
            .iter()
            .all(|program| program.kind != ProgramKind::Probe),
        "a probe is taken back: {taken_back:?}"
    );
}

/// **#8288 (PR 2): a Probe leaves no gap in the numbers of the chats**: it is no chat of the
/// window's, so the chat that is started after it is the pool's first, not its second.
#[tokio::test]
async fn a_closed_probe_leaves_no_gap_in_the_numbers_of_the_chats_after_it() {
    let linked = linked().await;
    let probe = linked
        .client
        .start_program(a_probe_on_work())
        .await
        .expect("a probe started");
    linked
        .client
        .call(session::Command::Close { program: probe })
        .await
        .expect("a probe closed");

    linked
        .client
        .start_program(composed(None))
        .await
        .expect("a chat started");

    let listed = linked.client.list().await.expect("listed");
    assert_eq!(
        listed.iter().map(|one| one.number).collect::<Vec<_>>(),
        [Some(1)],
        "the chat's number"
    );
}

/// **#8288 (PR 2): a chat started while a Probe runs keeps the number its window dealt it**: a
/// Probe holds none, where one it held would have the chat started under another and closed.
#[tokio::test]
async fn a_chat_started_while_a_probe_runs_keeps_the_number_its_window_dealt_it() {
    let linked = linked().await;
    linked
        .client
        .start_program(a_probe_on_work())
        .await
        .expect("a probe started");
    let mut chat = composed(None);
    chat.number = Some(1);

    linked
        .client
        .start_program(chat)
        .await
        .expect("a chat started");

    let listed = linked.client.list().await.expect("listed");
    assert_eq!(
        listed.iter().map(|one| one.number).collect::<Vec<_>>(),
        [Some(1)],
        "the chat's number"
    );
}

/// **#8288 (PR 2): a running Probe does not keep a profile from being forgotten**: it ends in
/// seconds, nobody starts it by a profile's work, and a profile held for forgetting would wait on
/// a check it never needs. A chat on the profile still does.
#[tokio::test]
async fn a_running_probe_does_not_block_forgetting_its_profile() {
    let linked = linked().await;
    linked
        .client
        .start_program(a_probe_on_work())
        .await
        .expect("a probe started");

    assert!(
        linked.hosting.hold_to_forget("work", None).is_ok(),
        "only a probe runs on it"
    );

    linked
        .client
        .start_program(composed(None))
        .await
        .expect("a chat started");
    assert!(
        linked.hosting.hold_to_forget("work", None).is_err(),
        "a chat on it still keeps it"
    );
}

/// **#8288: a start of any kind but a Probe that names a Probe's clone is refused**, a browser's
/// among them, before anything of it starts.
#[tokio::test]
async fn a_start_that_is_not_a_probe_naming_a_clone_is_refused_whatever_its_kind() {
    let linked = linked().await;
    for kind in [
        ProgramKind::Harness,
        ProgramKind::Shell,
        ProgramKind::Browser,
    ] {
        let mut start = composed(None);
        start.kind = kind;
        start.probe_clone = Some("purlis".into());

        let refused = linked.client.start_program(start).await.unwrap_err();

        let refusal = refused.refusal().expect("a refusal");
        assert_eq!(
            refusal.why,
            purlis_session_protocol::probe::NOT_A_PROBE_WITH_A_CLONE,
            "{kind:?}"
        );
    }
    assert!(linked.runs.ran().is_empty(), "nothing started");
}

/// **A profile is held to forget only with nothing on it** (#4142): a chat on it keeps it, and
/// where forgetting it deletes a harness's own folders, so does a chat on no profile there, or
/// one that named no harness. While it is held, no start on what goes begins.
#[tokio::test]
async fn a_profile_is_held_to_forget_only_with_no_chat_on_it() {
    let linked = linked().await;
    let named = |profile: Option<&str>, harness: Option<&str>| StartProgram {
        profile: profile.map(str::to_owned),
        harness: harness.map(str::to_owned),
        ..composed(None)
    };
    let adopted = |name: &str, harness: &str| linked.hosting.hold_to_forget(name, Some(harness));

    let held = adopted("claude", "claude").expect("held");
    for refused in [
        named(None, Some("claude")),
        named(None, None),
        named(Some("claude"), None),
    ] {
        linked.client.start_program(refused).await.unwrap_err();
    }
    linked
        .client
        .start_program(named(Some("work"), Some("claude")))
        .await
        .expect("on another profile, it does not use them");
    linked
        .client
        .start_program(named(None, Some("codex")))
        .await
        .expect("another harness");
    drop(held);

    assert!(
        linked.hosting.hold_to_forget("work", None).is_err(),
        "a chat on it"
    );
    assert!(adopted("codex", "codex").is_err(), "a chat on no profile");
    assert!(adopted("claude", "claude").is_ok());

    linked
        .client
        .start_program(named(None, None))
        .await
        .expect("started");
    assert!(
        adopted("claude", "claude").is_err(),
        "the project's default may be it"
    );
    assert!(
        linked.hosting.hold_to_forget("other", None).is_ok(),
        "a made profile's folder is its own"
    );
}

#[tokio::test]
async fn a_start_the_host_could_not_compose_ends_the_confinement_it_asked_for() {
    let linked = linked().await;

    let refused = linked
        .client
        .start_program(composed(Some("refuse")))
        .await
        .unwrap_err();

    assert_eq!(
        refused.refusal().map(|refusal| refusal.code.as_str()),
        Some(session::NOT_STARTED)
    );
    assert!(linked.runs.ran().is_empty(), "nothing ran");
    let started = linked.confines.seen()[0].confine.confinement.clone();
    until("its confinement ends with the start", || {
        linked.confines.ended(&started)
    })
    .await;
}

/// Its ids as the window names them: the chat's own and its run's.
fn named_ids(mut start: StartProgram) -> StartProgram {
    start.program = Some("01J9CHAT000000000000000000".into());
    start.run = Some("01J9RUN0000000000000000000".into());
    start
}

#[tokio::test]
async fn a_start_from_the_window_runs_under_the_ids_the_window_named() {
    let linked = linked().await;

    let program = linked
        .client
        .start_program(named_ids(composed(None)))
        .await
        .expect("started");

    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    assert_eq!(program, "01J9CHAT000000000000000000");
    assert_eq!(
        env_of(&spec, "CHAT").as_deref(),
        Some("01J9CHAT000000000000000000")
    );
    assert_eq!(
        env_of(&spec, "RUN").as_deref(),
        Some("01J9RUN0000000000000000000")
    );
    assert_eq!(env_of(&spec, "STARTED_BY").as_deref(), Some("local-ui"));
}

/// **A runner keeps the ids its desktop relays for the window** (#2446): what it writes of the
/// chat joins the window's own chat and run (ADR 0066). A chat the runner already holds is not
/// started again under its id.
#[tokio::test]
async fn a_start_relayed_over_the_link_runs_under_the_ids_the_window_named() {
    let linked = linked_as(Scope::RemoteLink).await;

    let program = linked
        .client
        .start_program(named_ids(composed(None)))
        .await
        .expect("started");

    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    assert_eq!(program, "01J9CHAT000000000000000000");
    assert_eq!(
        env_of(&spec, "RUN").as_deref(),
        Some("01J9RUN0000000000000000000")
    );
    assert_eq!(env_of(&spec, "STARTED_BY").as_deref(), Some("remote-link"));
    let again = linked
        .client
        .start_program(named_ids(composed(None)))
        .await
        .unwrap_err();
    assert_eq!(
        again.refusal().map(|refusal| refusal.code.as_str()),
        Some(session::MALFORMED)
    );
    assert_eq!(linked.runs.ran().len(), 1, "nothing ran again");
}

#[tokio::test]
async fn a_start_from_another_scope_runs_under_ids_the_host_minted() {
    let linked = linked_as(Scope::Terminal).await;

    let program = linked
        .client
        .start_program(named_ids(composed(None)))
        .await
        .expect("started");

    let (spec, _) = linked.runs.ran().pop().expect("it ran");
    let (chat, run) = (
        env_of(&spec, "CHAT").unwrap(),
        env_of(&spec, "RUN").unwrap(),
    );
    assert_eq!(chat, program, "it runs under the id it is answered by");
    assert_ne!(chat, "01J9CHAT000000000000000000");
    assert!(!run.is_empty());
    assert_ne!(run, "01J9RUN0000000000000000000");
    assert_eq!(env_of(&spec, "STARTED_BY").as_deref(), Some("terminal"));
}

#[tokio::test]
async fn a_start_whose_confinement_could_not_be_started_runs_nothing() {
    let linked = linked().await;
    linked.confines.refuse("no loopback port was free");

    let refused = linked
        .client
        .start_program(composed(None))
        .await
        .unwrap_err();

    assert_eq!(
        refused.refusal().map(|refusal| refusal.code.as_str()),
        Some(session::NOT_STARTED)
    );
    assert!(
        linked.runs.ran().is_empty(),
        "nothing runs without its proxy"
    );
}

/// **SK-15h, #4218: the skills a start the host composed was armed with are answered** to the
/// start, and to a window that takes the chat back, by name and level; a start whose composition
/// said nothing of them answers none, never an empty set it was not told.
#[tokio::test]
async fn the_skills_a_composed_start_was_armed_with_are_answered_to_its_start_and_its_window() {
    let linked = linked().await;

    let armed = linked
        .client
        .start_program_told(composed(Some("armed")))
        .await
        .expect("started");
    let plain = linked
        .client
        .start_program_told(composed(None))
        .await
        .expect("started");

    assert_eq!(armed.armed_skills, Some(vec![armed_skill()]));
    assert_eq!(plain.armed_skills, None);
    let programs = linked
        .client
        .programs_of(PROJECT)
        .await
        .expect("its programs");
    let said = |program: &str| {
        programs
            .iter()
            .find(|held| held.program == program)
            .and_then(|held| held.armed_skills.clone())
    };
    assert_eq!(said(&armed.program), Some(vec![armed_skill()]));
    assert_eq!(said(&plain.program), None);
}

/// **SK-5d, #2977: the skills a start the host composed starts without there are answered to
/// its start**, by name; a start whose composition said none answers none.
#[tokio::test]
async fn the_skills_a_composed_start_lacks_there_are_answered_to_its_start() {
    let linked = linked().await;

    let lacking = linked
        .client
        .start_program_told(composed(Some("lacking")))
        .await
        .expect("started, without them");
    let plain = linked
        .client
        .start_program_told(composed(None))
        .await
        .expect("started");

    assert_eq!(lacking.skills_not_there, Some(not_there()));
    assert_eq!(plain.skills_not_there, None);
}

/// **#6078: what a composed start lacks there is answered to a window that takes the chat back
/// too**, as its armed skills are: `programs` says it of the chat whose composition said some,
/// and nothing of one whose said none.
#[tokio::test]
async fn the_skills_a_composed_start_lacks_there_are_listed_with_its_program() {
    let linked = linked().await;
    let lacking = linked
        .client
        .start_program_told(composed(Some("lacking")))
        .await
        .expect("started, without them");
    let plain = linked
        .client
        .start_program_told(composed(None))
        .await
        .expect("started");

    let programs = linked
        .client
        .programs_of(PROJECT)
        .await
        .expect("its programs");
    let said = |program: &str| {
        programs
            .iter()
            .find(|held| held.program == program)
            .and_then(|held| held.skills_not_there.clone())
    };
    assert_eq!(said(&lacking.program), Some(not_there()));
    assert_eq!(said(&plain.program), None);
}
