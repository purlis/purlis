// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which pools the window holds untrusted** (D-2050-27, as amended for #10845): one a chat ran on
//! without the sandbox, for good, and one a chat's start was sent to whose answer was lost, until
//! it is known what the start did. The pool is untrusted from the moment the answer is lost, and
//! the runner's host is asked what the start came to until it says, for as long as a mark may be
//! withdrawn ([`runnertaint::WITHDRAWN_WITHIN`]): only the word of the very host that was asked
//! before the start, that nothing started or that the chat started in a sandbox that holds its
//! files, makes the pool trusted again. Its word that the chat ran without one, or that it cannot
//! say, any other host's in its place, and that time running out each mark the runner for good. So
//! does losing a start that was sent without the sandbox, at once.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use purlis_core::runnertaint::{self, Cause, LostStart, Marked, SentTo};
use purlis_session_protocol::session::{self, Answer, Command, ProgramKind, StartProgram};

use super::{
    ANSWER_WITHIN, Connection, HostLink, NOT_IN_TIME, Unanswered, can_be_cancelled, lock,
    pool_named,
};

/// How long the check waits before it asks again, the last of them from then on.
const ASKED_AGAIN_AFTER: [Duration; 5] = [
    Duration::from_millis(500),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(30),
];

/// Why the window itself holds a pool untrusted, whatever could be written down.
#[derive(Default)]
pub(super) struct Untrusted {
    /// A chat ran there without the sandbox, or may have, and nothing is asked of it.
    for_good: bool,
    /// The starts there whose answer was lost, not known of yet.
    lost: Vec<LostStart>,
}

/// What asking of a lost start brought.
enum Said {
    /// Not known yet: it is asked again.
    NotYet,
    /// It did no harm.
    Harmless,
    /// The pool stays marked, for this.
    Marks(Cause),
    /// The host asked cannot say, and never will.
    NotKnown,
}

impl Connection {
    /// The window's own connection and the pool, for one to a pool's runner.
    fn window_and_pool(&self) -> Option<(&Arc<Connection>, &str)> {
        let (window, named) = self.to_a_pool.as_ref()?;
        Some((window, pool_named(named)))
    }

    /// **A chat ran, or may have run, without the sandbox on this connection's pool's runner**
    /// (D-2050-27, D-2050-28): every runner kept for the pool is kept as one, with what `marked`
    /// it, the window holds the pool untrusted whatever that answers, and the browsers it started
    /// there are ended, their data folders with them. Nothing for a connection to this machine's
    /// host. Answers why the runners could not be kept so.
    pub(crate) fn ran_unsandboxed(&self, marked: &Marked) -> Result<(), String> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Ok(());
        };
        window.untrusted_for_good(pool);
        let kept = match window.runners_config() {
            Some(config) => runnertaint::mark_pool(&config, pool, marked),
            None => Ok(()),
        };
        window.ends_the_browsers_on(pool);
        kept
    }

    /// **The answer to `start` on this connection's pool's runner was lost** (#10845): the runner
    /// it was sent to is untrusted, and its pool with it, until [`Self::checks_lost_starts`] has it
    /// from that runner what the start did, or for good where nothing can say it
    /// ([`LostStart::is_settled`]). One that could not be kept is not asked of, and leaves the pool
    /// untrusted.
    pub(super) fn lost_a_start(&self, start: LostStart) -> Result<(), String> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Ok(());
        };
        let kept = {
            let _settling = lock(&window.settling);
            lock(&window.untrusted)
                .entry(pool.to_owned())
                .or_default()
                .lost
                .push(start.clone());
            match window.runners_config() {
                Some(config) => runnertaint::mark_lost_start(&config, pool, &start),
                None => Ok(()),
            }
        };
        if kept.is_err() {
            window.untrusted_for_good(pool);
        }
        window.ends_the_browsers_on(pool);
        kept
    }

    fn untrusted_for_good(&self, pool: &str) {
        lock(&self.untrusted)
            .entry(pool.to_owned())
            .or_default()
            .for_good = true;
    }

    fn ends_the_browsers_on(&self, pool: &str) {
        let ending = lock(&self.ending_browsers).clone();
        if let Some(end) = ending {
            end(pool);
        }
    }

    /// Whether the window holds `pool` untrusted since a chat ran, or may have run, there without
    /// the sandbox (D-2050-27): what is kept in `runners_in` aside.
    pub(crate) fn untrusts(&self, pool: &str) -> bool {
        lock(&self.window().untrusted).contains_key(pool)
    }

    /// The lost starts of the project at `root` this pool's runners may have run, from this window
    /// or one before it. The window lets go of those no longer kept: their runners went. None
    /// where what is kept cannot be read: nothing is let go of then.
    pub(super) fn lost_starts_in(&self, root: &Path) -> Option<Vec<LostStart>> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Some(Vec::new());
        };
        let _settling = lock(&window.settling);
        let kept = window
            .runners_config()
            .map(|config| runnertaint::lost_starts(&config, pool));
        let mut untrusted = lock(&window.untrusted);
        let mut lost = match kept {
            Some(None) => return None,
            Some(Some(kept)) => {
                if let Some(held) = untrusted.get_mut(pool) {
                    held.lost
                        .retain(|one| kept.iter().any(|kept| kept.run == one.run));
                }
                kept
            }
            None => untrusted
                .get(pool)
                .map(|held| held.lost.clone())
                .unwrap_or_default(),
        };
        trusted_again(&mut untrusted, pool);
        let root = root.to_string_lossy();
        lost.retain(|one| one.root == root);
        Some(lost)
    }

    /// The answer to `start` came after the window had given up on it, and says that the chat ran
    /// without the sandbox, by `cause`: the runner it was sent to is marked for good, and the
    /// browsers there are ended. One that says it did no harm settles nothing: it does not say
    /// which host gives it, so that is left to the check.
    pub(super) fn ran_after_all(&self, start: &LostStart, cause: Cause) -> Result<(), String> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Ok(());
        };
        let kept = {
            let _settling = lock(&window.settling);
            window
                .runners_config()
                .map(|config| runnertaint::mark_late_start(&config, pool, start, cause))
        };
        // What is kept says which runner it is. Where nothing is, the window holds the whole pool.
        if !matches!(kept, Some(Ok(()))) {
            window.untrusted_for_good(pool);
        }
        window.ends_the_browsers_on(pool);
        kept.unwrap_or(Ok(()))
    }

    /// `start` is known of: marked for good by `marks`, or, for none, shown to have done no
    /// harm.
    fn settles(&self, start: &LostStart, marks: Option<Cause>) -> Result<(), String> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Ok(());
        };
        // What is said past the time a mark may be withdrawn in changes nothing.
        let marks = marks.or_else(|| start.is_settled().then_some(Cause::StartLost));
        let _settling = lock(&window.settling);
        let config = window.runners_config();
        let kept = config.is_some();
        if let Some(config) = config {
            match marks {
                Some(cause) => runnertaint::confirm_lost_start(&config, &start.run, cause)?,
                None => runnertaint::withdraw_lost_start(&config, &start.run)?,
            }
        }
        let mut untrusted = lock(&window.untrusted);
        if let Some(held) = untrusted.get_mut(pool) {
            held.lost.retain(|one| one.run != start.run);
            // What is kept says which runner it is: the window holds the whole pool only where
            // nothing is.
            held.for_good |= marks.is_some() && !kept;
        }
        trusted_again(&mut untrusted, pool);
        Ok(())
    }

    /// **Asks this pool's runner what each lost start of the project at `root` did, until it is
    /// known of every one** (#10845), on a thread of its own: one for a root, which takes in a
    /// start lost meanwhile. Nothing where none was lost. It asks over the link the window has
    /// open then, and dials none: a link made again, or a window started again, asks as it holds
    /// the project.
    pub(super) fn checks_lost_starts(self: &Arc<Self>, root: &Path) {
        if self.to_a_pool.is_none() {
            return;
        }
        {
            let mut checking = lock(&self.checking);
            let any = self
                .lost_starts_in(root)
                .is_some_and(|lost| !lost.is_empty());
            if !any || !checking.insert(root.to_path_buf()) {
                return;
            }
        }
        // The window's end is not held up by a check.
        let (connection, checked) = (Arc::downgrade(self), root.to_path_buf());
        let checks = move || {
            let mut waits = ASKED_AGAIN_AFTER.into_iter();
            let mut wait = Duration::ZERO;
            while let Some(connection) = connection.upgrade() {
                connection.asks_of_lost_starts(&checked);
                {
                    // Held so that a start lost now is seen here or begins a check of its own.
                    let mut checking = lock(&connection.checking);
                    let left = connection.lost_starts_in(&checked);
                    if left.is_some_and(|lost| lost.is_empty()) {
                        checking.remove(&checked);
                        return;
                    }
                }
                drop(connection);
                wait = waits.next().unwrap_or(wait);
                std::thread::sleep(wait);
            }
        };
        let started = std::thread::Builder::new()
            .name("purlis-lost-starts".to_owned())
            .spawn(checks);
        if let Err(why) = started {
            tracing::warn!("purlis: what a lost start did is not checked now: {why}");
            lock(&self.checking).remove(root);
        }
    }

    /// Asks once of each lost start of the project at `root`, over every link open for it now: the
    /// one to a runner that drains since an update may be the one the start was sent over.
    fn asks_of_lost_starts(&self, root: &Path) {
        let links = self.links_of(root);
        for start in self.lost_starts_in(root).unwrap_or_default() {
            let said = if start.is_settled() {
                Said::Marks(Cause::StartLost)
            } else {
                self.what_it_did(&links, &start)
            };
            let marks = match said {
                Said::NotYet | Said::NotKnown => continue,
                Said::Harmless => None,
                Said::Marks(cause) => Some(cause),
            };
            match self.settles(&start, marks) {
                Ok(()) => tracing::info!(
                    "purlis: chat {}'s start, whose answer was lost, is known of: {}",
                    start.chat,
                    match marks {
                        None => "nothing ran there outside the sandbox",
                        Some(_) => "it counts as run without the sandbox",
                    }
                ),
                // Asked of again: until it is written down, nothing is trusted again.
                Err(why) => tracing::warn!("purlis: {why}"),
            }
        }
    }

    /// What the hosts `links` reach say `start` did, asked of the runner it was sent to alone where
    /// that is known: the first that knows, or, where none of them ever will, as
    /// [`Self::cannot_say`] has it.
    fn what_it_did(&self, links: &[Arc<HostLink>], start: &LostStart) -> Said {
        let (mut asked, mut asked_again) = (false, false);
        for link in links {
            if start.runner.is_some() && self.runner_of(link) != start.runner {
                continue;
            }
            match said_of(link, start) {
                Said::NotYet => asked_again = true,
                Said::NotKnown => {}
                known => return known,
            }
            asked = true;
        }
        if asked_again || !asked {
            Said::NotYet
        } else {
            self.cannot_say(start)
        }
    }

    /// **The runner `link` reaches**, as this machine keeps it: none where its host did not name
    /// it, or this machine keeps no such runner.
    pub(super) fn runner_of(&self, link: &HostLink) -> Option<SentTo> {
        runnertaint::runner_reached(
            &self.runners_config()?,
            self.pool()?,
            link.reached.as_deref()?,
        )
    }

    /// No host asked can say. Where it is not known which runner was sent the start and the pool
    /// keeps another, which drains after an update, that one may be the one: it is asked of on,
    /// until one of them is left or a mark may no longer be withdrawn.
    fn cannot_say(&self, start: &LostStart) -> Said {
        if start.runner.is_some() {
            return Said::Marks(Cause::StartLost);
        }
        let (Some(config), Some(pool)) = (self.runners_config(), self.pool()) else {
            return Said::Marks(Cause::StartLost);
        };
        match runnertaint::runners_kept(&config, pool) {
            Some(0 | 1) => Said::Marks(Cause::StartLost),
            Some(_) | None => Said::NotYet,
        }
    }
}

/// What the host `link` reaches says `start` did. Only the host that was asked before the start is
/// believed that it did no harm.
fn said_of(link: &HostLink, start: &LostStart) -> Said {
    let asked = Command::StartCameTo {
        project: start.project.clone(),
        run: start.run.clone(),
    };
    match link.call_refused_within(asked, ANSWER_WITHIN) {
        Ok(Answer::StartCameTo { host, came_to }) => {
            let said = match came_to {
                session::StartCameTo::Starting {} => Said::NotYet,
                session::StartCameTo::Nothing {} => Said::Harmless,
                session::StartCameTo::Ran { sandbox } => ran_in(Some(&sandbox)),
                session::StartCameTo::NotKnown {} => Said::NotKnown,
            };
            let instance = runnertaint::instance_of(&host);
            if matches!(said, Said::Marks(_)) || (instance.is_some() && instance == start.instance)
            {
                said
            } else {
                Said::NotKnown
            }
        }
        // A host before 1.135 took the place of the one that was asked.
        Err(refused) if refused.code == session::UNKNOWN_COMMAND => Said::NotKnown,
        // No answer, or a link that is down: nothing was said of the start.
        Ok(_) | Err(_) => Said::NotYet,
    }
}

/// Forgets why `pool` is untrusted, once there is no more of it.
fn trusted_again(untrusted: &mut std::collections::HashMap<String, Untrusted>, pool: &str) {
    if untrusted
        .get(pool)
        .is_some_and(|held| !held.for_good && held.lost.is_empty())
    {
        untrusted.remove(pool);
    }
}

/// What a start that ran in `sandbox`, as its host applied it, comes to. Only a kind of program
/// that taints a runner is ever lost, and a harness stands for each.
fn ran_in(sandbox: Option<&session::RunSandbox>) -> Said {
    if runnertaint::taints(ProgramKind::Harness, sandbox) {
        Said::Marks(Cause::of(sandbox))
    } else {
        Said::Harmless
    }
}

/// **Whether `start` asks for no sandbox** (#10845): by its own word, or as a program the window
/// composed itself and named no confinement for.
pub(super) fn goes_without_the_sandbox(start: &StartProgram) -> bool {
    start.without_sandbox
        || start
            .launch
            .as_ref()
            .is_some_and(|launch| launch.confinement.is_none())
}

impl HostLink {
    /// **Which host this link reaches now**, as [`runnertaint::instance_of`] keeps the name it
    /// gives itself (1.135, #10845), asked just before a start is sent to it: only that very host
    /// can say later that the start did no harm. None where it gives no name, as one before
    /// 1.135.
    ///
    /// It is waited for as the start itself is: until the person cancels, or, for a start nobody
    /// can cancel, for the pool's answer wait. Refused where it gives no answer: the start was
    /// never sent then, so nothing started.
    pub(super) fn its_instance(&self) -> Result<Option<String>, String> {
        use purlis_core::poollimits::LimitId::AnswerWait;
        if self.version() < session::SAYS_WHAT_STARTED {
            return Ok(None);
        }
        let secs = self.limits().in_force(AnswerWait);
        let within = (!can_be_cancelled()).then(|| Duration::from_secs(secs));
        match self.call_held_for_a_start(Command::WhichHost, within) {
            Ok(Answer::ThisHost { host }) => Ok(runnertaint::instance_of(&host)),
            Ok(_) => Ok(None),
            Err(Unanswered::Host(refused)) if refused.code == session::UNKNOWN_COMMAND => Ok(None),
            Err(Unanswered::Host(refused)) => Err(refused.why),
            Err(Unanswered::Here(why)) if why == NOT_IN_TIME => {
                let hit = self.limits().waited(AnswerWait, secs, None);
                Err(format!(
                    "the runner did not answer in time: {}",
                    self.limit_said(hit)
                ))
            }
            Err(Unanswered::Here(why)) => Err(why),
        }
    }
}
