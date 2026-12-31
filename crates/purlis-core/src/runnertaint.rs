// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner a chat ran on without the sandbox starts no browser and is filled no login** (#3298,
//! D-2050-27, the dispatcher's decision of 2026-10-28).
//!
//! A chat with no sandbox runs as the runner's one user, beside its host and the browser engine,
//! so it can change what that runner later runs for a browser. Once one has run on a runner,
//! this desktop keeps that runner's container in `<config>/runners-unsandboxed.json`, which no
//! runner reaches, and the window starts no browser on it and fills it no login until it is made
//! again: a runner made again is a new container. Kept as `{"version": 1, "containers":
//! ["<64 lower-case hex>", …]}`, `0600`, only those of runners this machine still keeps: a mark
//! is let go of only once its runner is (#3702). A cluster runner has no container: it is kept
//! as the SHA-256 of its claim's uid, in the same form ([`cluster_runner_id`], #4071), so a claim
//! made again is a new runner. A native SSH host has none either: it is kept as the SHA-256 of its
//! device id, which it keeps when it is added again, as it keeps what the chat could change
//! (#10266): in a list of its own, `"hosts"`, there only once one is marked, and never let go of,
//! whether or not this machine keeps the host now (#10267).
//!
//! **A start whose answer was lost is kept apart, in `"lost"`, until its runner says what it
//! did** (#10845): it counts as a mark all the while, of the one runner it was sent to where that
//! is known. Only [`withdraw_lost_start`] takes it away, on the word of the very host that was
//! asked before the start that nothing started, or that the chat started in a sandbox that holds
//! its files, and only within [`WITHDRAWN_WITHIN`]. [`confirm_lost_start`] makes it a mark like any
//! other, as does that time passing, and one no host could speak for is a mark from the first.
//! `"why"` keeps which chat set a mark, when and why, and is only ever read to say so.
//!
//! **It fails closed**: a file that cannot be read safely, or is not as this module writes it,
//! counts every runner as one a chat ran on without the sandbox.

use std::path::Path;
use std::time::Duration;

use crate::dockerpool::ContainerId;
use crate::runners::now;

/// The file, in the machine store's folder.
pub const FILE: &str = "runners-unsandboxed.json";

/// **How long after it was sent a lost start's mark may still be withdrawn** (#10845, ADR 0089 as
/// amended 2026-12-29). Past it the mark is one like any other, whatever is said of the start then.
pub const WITHDRAWN_WITHIN: Duration = Duration::from_secs(10 * 60);

/// **Why a runner is marked** (#10845).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// Its host said the chat runs without a sandbox that holds its files.
    Ran,
    /// Its host did not say how a chat there runs.
    NotSaid,
    /// The answer to the chat's start was lost, and its runner did not say in time what the start
    /// did, or could not.
    StartLost,
}

impl Cause {
    /// Why a program its host says runs `sandboxed`, and which [`taints`], marks its runner.
    pub fn of(sandboxed: Option<&purlis_session_protocol::session::RunSandbox>) -> Cause {
        match sandboxed {
            Some(_) => Cause::Ran,
            None => Cause::NotSaid,
        }
    }
}

/// **What set a mark**: the chat, by its number in its project, and when, in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Marked {
    pub cause: Cause,
    /// None where no one chat did: a runner that did not say its chats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// The folder on this machine of the project the chat is in: its number names it only there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
}

impl Marked {
    /// A mark `chat` sets now, for `cause`.
    pub fn now(cause: Cause, chat: Option<u32>) -> Marked {
        Marked {
            cause,
            chat,
            at: Some(now()),
            root: None,
        }
    }

    /// The same, of a chat of the project at `root`.
    #[must_use]
    pub fn in_project(self, root: &Path) -> Marked {
        Marked {
            root: Some(root.to_string_lossy().into_owned()),
            ..self
        }
    }
}

/// **A chat's start whose answer was lost** (#10845), as its runner is asked of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LostStart {
    /// The run it was to begin: a chat started again keeps its id, and never its run.
    pub run: String,
    /// The project it is in, by its stable id.
    pub project: String,
    /// Its folder on this machine: two clones of one project have one id, and a runner answers
    /// each for its own starts alone.
    pub root: String,
    /// The chat's number there.
    pub chat: u32,
    /// When it was sent, in seconds since 1970.
    pub at: u64,
    /// The runner's host that was asked before the start was sent, as [`instance_of`] keeps its
    /// name: only that very host can say what takes the mark away. None where no host can: it gave
    /// no name, the start named no run, or the start was sent without the sandbox.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// The runner it was sent to, where that is known: no other of its pool is marked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<SentTo>,
}

/// **The runner a start was sent to**, as it is marked here ([`runner_reached`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SentTo {
    id: String,
    /// It is a native SSH host.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    native: bool,
}

/// What a host's name for itself is kept as here: its SHA-256, in hex, never the name. None of an
/// empty one, which names no host.
pub fn instance_of(host: &str) -> Option<String> {
    (!host.is_empty()).then(|| sha256_of(host))
}

impl LostStart {
    /// The start of `run`, of chat `chat` of `project` at `root`, sent now to `runner`, whose host
    /// is the `instance` that was asked before it.
    pub fn now(
        run: String,
        project: String,
        root: &Path,
        chat: u32,
        runner: Option<SentTo>,
        instance: Option<String>,
    ) -> LostStart {
        LostStart {
            run,
            project,
            root: root.to_string_lossy().into_owned(),
            chat,
            at: now(),
            instance,
            runner,
        }
    }

    /// **Whether nothing said of it can take its mark away**: no host can speak for it, or it was
    /// sent longer than [`WITHDRAWN_WITHIN`] ago. One a clock set back says is to come counts by
    /// how far off it is.
    pub fn is_settled(&self) -> bool {
        self.instance.is_none() || now().abs_diff(self.at) > WITHDRAWN_WITHIN.as_secs()
    }
}

/// **Why a pool's runners are not trusted** ([`standing`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// A start's answer was lost, and its runner has not said yet what it did.
    Checking(LostStart),
    /// Marked for good, and by what, where that was kept.
    Marked(Option<Marked>),
    /// What this machine keeps of it cannot be read.
    NotReadable,
}

/// `at` as a person reads it: ` on 2026-12-28 at 03:10 UTC`, or nothing for a time no clock has.
fn on_the(at: u64) -> String {
    i64::try_from(at)
        .ok()
        .and_then(|at| jiff::Timestamp::from_second(at).ok())
        .map(|at| at.strftime(" on %Y-%m-%d at %H:%M UTC").to_string())
        .unwrap_or_default()
}

/// What makes a runner marked for good a new one.
const ANEW: &str = "Remove the pool and add it again to make a new runner. A machine without \
     Docker stays the same one, so this holds for good there.";

impl Standing {
    /// What happened there, and what to do or wait for.
    fn said(&self) -> String {
        let marked = match self {
            Standing::Checking(lost) => {
                return format!(
                    "the start of chat {} of {}{} was not answered, and purlis is checking what \
                     it did. If the runner does not show within {} minutes that nothing started, \
                     or that the chat started in the sandbox, it counts as run without it. \
                     purlis can ask the runner only while that project is open.",
                    lost.chat,
                    lost.root,
                    on_the(lost.at),
                    WITHDRAWN_WITHIN.as_secs() / 60
                );
            }
            Standing::NotReadable => {
                return format!(
                    "purlis could not read its record of the runners a chat ran on without the \
                     sandbox, so it counts every runner as one. Look at {} and {FILE} in purlis's \
                     settings folder: each must be a file only you can read, as purlis wrote it.",
                    crate::machine::RUNNERS_FILE
                );
            }
            Standing::Marked(None) => {
                return format!("a chat ran there without the sandbox, or may have. {ANEW}");
            }
            Standing::Marked(Some(marked)) => marked,
        };
        let chat = match (marked.chat, &marked.root) {
            (Some(chat), Some(root)) => format!("chat {chat} of {root}"),
            (Some(chat), None) => format!("chat {chat}"),
            (None, _) => "a chat".to_owned(),
        };
        let at = marked.at.map(on_the).unwrap_or_default();
        match marked.cause {
            Cause::Ran => format!("{chat} ran there without the sandbox{at}. {ANEW}"),
            Cause::NotSaid => format!(
                "{chat} may have run there without the sandbox{at}: the runner did not say how it \
                 runs. {ANEW}"
            ),
            Cause::StartLost => format!(
                "{chat} may have run there without the sandbox: its start was not answered{at}, \
                 and nothing showed that it did not. {ANEW}"
            ),
        }
    }
}

/// [`Standing::said`] of `pool` as `config_root` keeps it now.
fn why_on(config_root: Option<&Path>, pool: &str) -> String {
    // None kept: the window holds the pool untrusted where it could not be written down, or a mark
    // was withdrawn since the caller looked.
    config_root
        .and_then(|config_root| standing(config_root, pool))
        .unwrap_or(Standing::Marked(None))
        .said()
}

/// **What the window says where a runner a chat ran on without the sandbox is asked for a
/// browser or a login**: the pool by its name, and why, as `config_root` keeps it, where the
/// window has one.
pub fn refused_on(config_root: Option<&Path>, pool: &str) -> String {
    format!(
        "no browser starts and no login is filled on pool {pool}'s runner: {}",
        why_on(config_root, pool)
    )
}

/// **What a chat on a marked pool's runner is told once a chat ran there without the sandbox**
/// (#4071): the mark stands, and such a runner is sent no value or token either.
pub fn sent_nothing_on(config_root: &Path, pool: &str) -> String {
    format!(
        "purlis sends pool {pool}'s runner no vault value and no token: {}",
        why_on(Some(config_root), pool)
    )
}

/// **Why purlis signs nothing in on pool `pool`'s runner**, by [`pool_ran_unsandboxed`], and what
/// to do.
pub fn signs_nothing_in_on(config_root: &Path, pool: &str) -> String {
    signs_nothing_in(pool, &why_on(Some(config_root), pool))
}

impl Standing {
    /// [`signs_nothing_in_on`], in the words of this standing of `pool`: for a caller that goes by
    /// both, so that they are of one reading.
    pub fn signs_nothing_in_on(&self, pool: &str) -> String {
        signs_nothing_in(pool, &self.said())
    }
}

fn signs_nothing_in(pool: &str, why: &str) -> String {
    format!("purlis signs nothing in on pool {pool}'s runner: {why}")
}

/// Whether a program of `kind` that its host says runs `sandboxed` makes its runner one a chat
/// ran on without the sandbox: any program but a person's shell or a browser, unless it runs in
/// a sandbox that holds its files (`landlock`, `bubblewrap`, `seatbelt`). A host that does not
/// say counts as none (a host before 1.29).
pub fn taints(
    kind: purlis_session_protocol::session::ProgramKind,
    sandboxed: Option<&purlis_session_protocol::session::RunSandbox>,
) -> bool {
    use purlis_session_protocol::session::{ProgramKind, RunSandbox};
    if matches!(kind, ProgramKind::Shell | ProgramKind::Browser) {
        return false;
    }
    !matches!(
        sandboxed,
        Some(RunSandbox::By(backend))
            if matches!(backend.as_str(), "landlock" | "bubblewrap" | "seatbelt")
    )
}

/// Why the runner kept as `runner` is marked.
#[derive(serde::Serialize, serde::Deserialize)]
struct WhyMarked {
    runner: String,
    #[serde(flatten)]
    marked: Marked,
}

/// A lost start, and the runners it may have run on, as they are marked here.
#[derive(serde::Serialize, serde::Deserialize)]
struct Lost {
    #[serde(flatten)]
    start: LostStart,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    containers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hosts: Vec<String>,
}

impl Lost {
    /// Counts it against the runner kept as `id`, once.
    fn may_have_run_on(&mut self, id: String, native: bool) {
        if self.holds(&id) {
            return;
        }
        if native {
            self.hosts.push(id);
        } else {
            self.containers.push(id);
        }
    }

    fn holds(&self, id: &str) -> bool {
        self.containers
            .iter()
            .chain(&self.hosts)
            .any(|kept| kept == id)
    }
}

/// The marks kept: of runners that are made again as new ones, and of native SSH hosts, with why
/// each is marked where that is known, and the starts it is not known of yet what they did.
#[derive(Default)]
struct Marks {
    containers: Vec<String>,
    hosts: Vec<String>,
    why: Vec<WhyMarked>,
    lost: Vec<Lost>,
}

impl Marks {
    /// Whether the runner kept as `id` is marked for good.
    fn confirmed(&self, id: &str) -> bool {
        self.containers
            .iter()
            .chain(&self.hosts)
            .any(|kept| kept == id)
    }

    fn holds(&self, id: &str) -> bool {
        self.confirmed(id) || self.lost.iter().any(|lost| lost.holds(id))
    }

    /// Marks the runner kept as `id`, a native host or not, for good. The first mark says why.
    fn confirm(&mut self, id: &str, native: bool, marked: Option<&Marked>) {
        if self.confirmed(id) {
            return;
        }
        if native {
            self.hosts.push(id.to_owned());
        } else {
            self.containers.push(id.to_owned());
        }
        self.why.extend(marked.map(|marked| WhyMarked {
            runner: id.to_owned(),
            marked: marked.clone(),
        }));
    }

    /// Keeps `start` as lost on the runner it was sent to, or, where that is not known, on every
    /// one of `pool`'s in `still`: on none that is marked already, or is kept no longer.
    fn may_have_run(
        &mut self,
        still: &[KeptRunner],
        pool: &str,
        start: &LostStart,
    ) -> Result<(), String> {
        let mut sent_to: Vec<SentTo> = match &start.runner {
            // A machine stays the same one, kept here now or not.
            Some(one) if one.native || still.iter().any(|kept| kept.id == one.id) => {
                vec![one.clone()]
            }
            Some(_) => Vec::new(),
            None => runners_of(still, pool)?
                .into_iter()
                .map(KeptRunner::sent_to)
                .collect(),
        };
        sent_to.retain(|runner| !self.confirmed(&runner.id));
        if sent_to.is_empty() {
            return Ok(());
        }
        // One run lost twice is asked of once, on every runner of either.
        let known = self.lost.iter().position(|one| one.start.run == start.run);
        let at = known.unwrap_or(self.lost.len());
        if known.is_none() {
            self.lost.push(Lost {
                start: start.clone(),
                containers: Vec::new(),
                hosts: Vec::new(),
            });
        }
        for runner in sent_to {
            self.lost[at].may_have_run_on(runner.id, runner.native);
        }
        Ok(())
    }

    /// Makes each lost start that is `settled` a mark like any other, for `cause`.
    fn confirm_lost(&mut self, settled: impl Fn(&LostStart) -> bool, cause: Cause) {
        let (settled, left): (Vec<Lost>, Vec<Lost>) = std::mem::take(&mut self.lost)
            .into_iter()
            .partition(|lost| settled(&lost.start));
        self.lost = left;
        for lost in settled {
            let marked = Marked {
                cause,
                chat: Some(lost.start.chat),
                at: Some(lost.start.at),
                root: Some(lost.start.root),
            };
            for id in &lost.containers {
                self.confirm(id, false, Some(&marked));
            }
            for id in &lost.hosts {
                self.confirm(id, true, Some(&marked));
            }
        }
    }

    /// Lets go of each mark of a runner that is not in `still` nor `just_marked`, but a native
    /// host's.
    fn let_go_of_all_but(&mut self, still: &[KeptRunner], just_marked: Option<&str>) {
        let kept = |id: &str| still.iter().find(|kept| kept.id == id);
        // A host marked before it had a list of its own is among the containers.
        for id in std::mem::take(&mut self.containers) {
            match kept(&id) {
                Some(kept) if kept.native => {
                    if !self.hosts.contains(&id) {
                        self.hosts.push(id);
                    }
                }
                None if just_marked != Some(id.as_str()) => {}
                _ => self.containers.push(id),
            }
        }
        let mut why = std::mem::take(&mut self.why);
        why.retain(|why| self.confirmed(&why.runner));
        self.why = why;
        for lost in &mut self.lost {
            lost.containers.retain(|id| kept(id).is_some());
        }
        self.lost
            .retain(|lost| !lost.containers.is_empty() || !lost.hosts.is_empty());
    }
}

/// The marks kept, or `None` where the file is there and cannot be read as this module writes it.
fn read(config_root: &Path) -> Option<Marks> {
    let path = crate::machine::dir(config_root).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Some(Marks::default()),
        Err(_) => return None,
    };
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let fields = value.as_object()?;
    let known = |key: &String| {
        matches!(
            key.as_str(),
            "version" | "containers" | "hosts" | "why" | "lost"
        )
    };
    if fields.get("version").and_then(serde_json::Value::as_u64) != Some(1)
        || !fields.keys().all(known)
    {
        return None;
    }
    let is_an_id = |id: &String| ContainerId::new(id).is_ok();
    let ids = |list: &serde_json::Value| -> Option<Vec<String>> {
        let ids: Vec<String> = serde_json::from_value(list.clone()).ok()?;
        ids.iter().all(is_an_id).then_some(ids)
    };
    let why: Vec<WhyMarked> = match fields.get("why") {
        Some(why) => serde_json::from_value(why.clone()).ok()?,
        None => Vec::new(),
    };
    let lost: Vec<Lost> = match fields.get("lost") {
        Some(lost) => serde_json::from_value(lost.clone()).ok()?,
        None => Vec::new(),
    };
    // A lost start that names no runner would count against none.
    let sound = why.iter().all(|why| is_an_id(&why.runner))
        && lost.iter().all(|lost| {
            let mut ids = lost.containers.iter().chain(&lost.hosts).peekable();
            ids.peek().is_some() && ids.all(is_an_id)
        });
    if !sound {
        return None;
    }
    Some(Marks {
        containers: ids(fields.get("containers")?)?,
        hosts: fields.get("hosts").map_or(Some(Vec::new()), ids)?,
        why,
        lost,
    })
}

/// **Whether a chat ran without the sandbox on the runner whose container is `container`**, or
/// may have, as this machine keeps it in `config_root`: yes too where the file cannot be read.
pub fn ran_unsandboxed(config_root: &Path, container: &ContainerId) -> bool {
    read(config_root).is_none_or(|kept| kept.holds(container.as_str()))
}

/// **Keeps that a chat ran without the sandbox on the runner whose container is `container`**,
/// with those kept before of runners this machine still keeps.
///
/// Refused, and nothing written, where either record cannot be read: an unreadable record of
/// runners says nothing of which to let go of, and one of these is never written over, so it
/// stays one that counts every runner (#3702).
pub fn mark(config_root: &Path, container: &ContainerId) -> Result<(), String> {
    let id = container.as_str();
    change(config_root, Some(id), |marks, still| {
        let native = still.iter().any(|kept| kept.native && kept.id == id);
        marks.confirm(id, native, None);
        Ok(())
    })
}

/// **Keeps that a chat ran without the sandbox on pool `pool`'s runner**, as this machine keeps
/// its runners in `config_root`, and what `marked` it: every runner kept for the pool, the ones
/// still draining after an update too, since a link to the pool reaches whichever of them holds
/// its chat and the window is not told which (#3702). Refused where no runner of the pool is
/// kept, or where either record cannot be read.
pub fn mark_pool(config_root: &Path, pool: &str, marked: &Marked) -> Result<(), String> {
    change(config_root, None, |marks, still| {
        for runner in runners_of(still, pool)? {
            marks.confirm(&runner.id, runner.native, Some(marked));
        }
        Ok(())
    })
}

/// **Keeps that `start`'s answer was lost on pool `pool`** (#10845): the runner it was sent to
/// counts as marked until the start is withdrawn or confirmed, or for good from now on where no
/// host can speak for it ([`LostStart::is_settled`]). No other runner of the pool is marked for it,
/// and none at all where that one is kept no more. Where it is not known which one it was, every
/// runner kept for the pool counts, as [`mark_pool`] marks them. Refused as a mark is.
pub fn mark_lost_start(config_root: &Path, pool: &str, start: &LostStart) -> Result<(), String> {
    change(config_root, None, |marks, still| {
        marks.may_have_run(still, pool, start)?;
        marks.confirm_lost(LostStart::is_settled, Cause::StartLost);
        Ok(())
    })
}

/// **The start whose answer came late ran without the sandbox after all**, as `cause` has it
/// (#10845): the runner it was sent to is marked for good, as [`mark_lost_start`] finds it, whether
/// the start was kept as lost or not.
pub fn mark_late_start(
    config_root: &Path,
    pool: &str,
    start: &LostStart,
    cause: Cause,
) -> Result<(), String> {
    change(config_root, None, |marks, still| {
        marks.may_have_run(still, pool, start)?;
        marks.confirm_lost(|one| one.run == start.run, cause);
        Ok(())
    })
}

/// **The host that was asked before the lost start of `run` showed that it started nothing, or
/// started in a sandbox that holds its files** (#10845): its mark goes, and no other's with it.
/// Nothing where no such start is kept, and one that is settled ([`LostStart::is_settled`]) stays
/// a mark: a change makes it one before anything else.
pub fn withdraw_lost_start(config_root: &Path, run: &str) -> Result<(), String> {
    change(config_root, None, |marks, _| {
        marks.lost.retain(|lost| lost.start.run != run);
        Ok(())
    })
}

/// **The lost start of `run` ran without the sandbox, or its runner cannot say** (#10845), as
/// `cause` has it: every runner it may have run on is marked for good. Nothing where no such
/// start is kept.
pub fn confirm_lost_start(config_root: &Path, run: &str, cause: Cause) -> Result<(), String> {
    change(config_root, None, |marks, _| {
        marks.confirm_lost(|start| start.run == run, cause);
        Ok(())
    })
}

fn sha256_of(text: &str) -> String {
    use sha2::Digest as _;
    crate::runnerlink::hex_of(&sha2::Sha256::digest(text.as_bytes()))
}

/// What a cluster runner is kept as here: the SHA-256 of its claim's uid, in hex (#4071).
fn cluster_runner_id(claim_uid: &str) -> String {
    sha256_of(claim_uid)
}

/// What a native SSH host is kept as here: the SHA-256 of its device id, in hex (#10266).
fn native_host_id(device: &str) -> String {
    sha256_of(device)
}

/// A runner this machine keeps, as it is marked here.
struct KeptRunner {
    pool: String,
    id: String,
    /// It is a native SSH host.
    native: bool,
    /// What a link to it reports ([`crate::runners::Kept::reached`]).
    reached: String,
}

impl KeptRunner {
    fn sent_to(&self) -> SentTo {
        SentTo {
            id: self.id.clone(),
            native: self.native,
        }
    }

    /// Whether a link of its pool that reports `reached` reaches it. A native SSH host's older
    /// version, which drains, reports a name of its own and is the same machine; a host from
    /// before links reported their key reports none.
    fn is_reached_as(&self, reached: &str) -> bool {
        self.native
            || self.reached == reached
            || self.reached.split_once('@').map(|(name, _)| name) == Some(reached)
    }
}

/// **The runner of pool `pool` that a link which reports `reached` reaches**, as this machine
/// keeps its runners in `config_root` (#10845): none where it keeps none that is reached so, or
/// they cannot be read.
pub fn runner_reached(config_root: &Path, pool: &str, reached: &str) -> Option<SentTo> {
    kept_runners(config_root)
        .ok()?
        .iter()
        .find(|kept| kept.pool == pool && kept.is_reached_as(reached))
        .map(KeptRunner::sent_to)
}

/// Every runner kept in `config_root`, of any kind, or why they cannot be read.
fn kept_runners(config_root: &Path) -> Result<Vec<KeptRunner>, String> {
    let said = |why: crate::runners::Refused| {
        format!("purlis could not keep that a chat ran without the sandbox: {why}")
    };
    let docker = crate::runners::read(config_root).map_err(said)?;
    let mut cluster = crate::runners::cluster_runners(config_root).map_err(said)?;
    cluster.extend(crate::runners::fresh_runners(config_root).map_err(said)?);
    let native = crate::runners::host_runners(config_root).map_err(said)?;
    let kept = |pool: &str, id: String, native: bool, reached: String| KeptRunner {
        pool: pool.to_owned(),
        id,
        native,
        reached,
    };
    Ok(docker
        .iter()
        .map(|runner| {
            let id = runner.made.container.as_str().to_owned();
            kept(runner.pool(), id, false, runner.reached())
        })
        .chain(cluster.iter().map(|one| {
            let id = cluster_runner_id(&one.claimed.uid);
            kept(&one.name, id, false, one.reached())
        }))
        .chain(native.iter().map(|one| {
            let id = native_host_id(&one.pinned.device);
            kept(&one.name, id, true, one.reached())
        }))
        .collect())
}

/// Pool `pool`'s runners in `still`, or why there are none to mark.
fn runners_of<'a>(still: &'a [KeptRunner], pool: &str) -> Result<Vec<&'a KeptRunner>, String> {
    let of_pool: Vec<&KeptRunner> = still.iter().filter(|kept| kept.pool == pool).collect();
    if of_pool.is_empty() {
        return Err(format!(
            "purlis could not keep that a chat ran without the sandbox: pool {pool} has no \
             runner kept on this machine"
        ));
    }
    Ok(of_pool)
}

/// Writes the marks as `changes` leaves them, told the runners this machine keeps, under those
/// runners' lock: the marks of those runners, of `just_marked`, and every native host's. Nothing is
/// written where it refuses, or where either record cannot be read.
fn change(
    config_root: &Path,
    just_marked: Option<&str>,
    changes: impl FnOnce(&mut Marks, &[KeptRunner]) -> Result<(), String>,
) -> Result<(), String> {
    let _locked = crate::runners::lock(config_root);
    let still = kept_runners(config_root)?;
    let Some(mut marks) = read(config_root) else {
        return Err(format!(
            "purlis could not change its record of the runners a chat ran on without the sandbox: \
             {} is not as purlis writes it, so it is left as it is and counts every runner as one",
            crate::machine::dir(config_root).join(FILE).display()
        ));
    };
    // Before anything said of them is taken in.
    marks.confirm_lost(LostStart::is_settled, Cause::StartLost);
    changes(&mut marks, &still)?;
    marks.let_go_of_all_but(&still, just_marked);
    // Each list but the first is there only while it holds something.
    let mut text = serde_json::json!({ "version": 1, "containers": marks.containers });
    if !marks.hosts.is_empty() {
        text["hosts"] = marks.hosts.into();
    }
    if !marks.why.is_empty() {
        text["why"] = serde_json::json!(marks.why);
    }
    if !marks.lost.is_empty() {
        text["lost"] = serde_json::json!(marks.lost);
    }
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .and_then(|folder| folder.replace_file(FILE, format!("{text:#}\n").as_bytes()))
        .map_err(|why| format!("purlis could not change its record of the runners a chat ran on without the sandbox: {why}"))
}

/// **The lost starts pool `pool`'s runners may have run, not known of yet** (#10845), and any that
/// the time that passed has settled since, until that is written down. None where either record
/// cannot be read, which says nothing of whether there are any.
pub fn lost_starts(config_root: &Path, pool: &str) -> Option<Vec<LostStart>> {
    let kept = kept_runners(config_root).ok()?;
    let marks = read(config_root)?;
    let of_pool = |lost: &Lost| {
        kept.iter()
            .any(|kept| kept.pool == pool && lost.holds(&kept.id))
    };
    let lost = marks.lost.into_iter().filter(of_pool);
    Some(lost.map(|lost| lost.start).collect())
}

/// How many runners this machine keeps for pool `pool`, the ones still draining too, or `None`
/// where they cannot be read.
pub fn runners_kept(config_root: &Path, pool: &str) -> Option<usize> {
    let kept = kept_runners(config_root).ok()?;
    Some(kept.iter().filter(|kept| kept.pool == pool).count())
}

/// **Why pool `pool`'s runners are not trusted** (#10845), as this machine keeps its runners in
/// `config_root`, or `None` where they are: a mark kept for good before a start not known of
/// yet, on any runner the pool keeps, the ones still draining after an update too. A lost start is
/// a mark once it is settled ([`LostStart::is_settled`]), whether or not that is written down yet.
pub fn standing(config_root: &Path, pool: &str) -> Option<Standing> {
    let (Ok(kept), Some(mut marks)) = (kept_runners(config_root), read(config_root)) else {
        return Some(Standing::NotReadable);
    };
    marks.confirm_lost(LostStart::is_settled, Cause::StartLost);
    let of_pool: Vec<&KeptRunner> = kept.iter().filter(|kept| kept.pool == pool).collect();
    if of_pool.iter().any(|kept| marks.confirmed(&kept.id)) {
        let why = marks
            .why
            .into_iter()
            .find(|why| of_pool.iter().any(|kept| kept.id == why.runner));
        return Some(Standing::Marked(why.map(|why| why.marked)));
    }
    marks
        .lost
        .into_iter()
        .find(|lost| of_pool.iter().any(|kept| lost.holds(&kept.id)))
        .map(|lost| Standing::Checking(lost.start))
}

/// **Whether a chat ran without the sandbox on any runner pool `pool` keeps**, or may have, the
/// ones still draining after an update too, as this machine keeps its runners in `config_root`:
/// yes where either record cannot be read, and while it is not known what a lost start did
/// ([`standing`]). A pool with no runner kept there has none to start a browser on, so it is
/// said no and its start fails as such a start does.
pub fn pool_ran_unsandboxed(config_root: &Path, pool: &str) -> bool {
    standing(config_root, pool).is_some()
}

#[cfg(test)]
mod tests;
