// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Which pools the window holds untrusted** (D-2050-27, as amended for #10845): one a chat ran on
//! without the sandbox, for good, and one a chat's start was sent to whose answer was lost, until
//! it is known what the start did. The pool is untrusted from the moment the answer is lost, and
//! the runner's host is asked what the start came to until it says: only its word that nothing
//! started, or that the chat started in a sandbox that holds its files, makes the pool trusted
//! again. Its word that the chat ran without one, or that it cannot say, marks the pool for good.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use purlis_core::runnertaint::{self, Cause, LostStart, Marked};
use purlis_session_protocol::session::{self, Answer, Command, ProgramKind};

use super::{ANSWER_WITHIN, Connection, HostLink, lock, pool_named};

/// How long the check waits before it asks again, the last of them from then on.
const ASKED_AGAIN_AFTER: [Duration; 5] = [
    Duration::from_millis(500),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(30),
];

/// How long a runner's host is given to say which one it is before a start is sent to it: past it
/// the start goes without, and the host cannot say of it that nothing started.
const NAMES_ITSELF_WITHIN: Duration = Duration::from_secs(5);

/// How long after it was sent a start may still come to be listed by a host before 1.134, which
/// says only what it runs: longer than the three minutes a relay gives a start (#7187).
const LISTED_WITHIN_SECS: u64 = 5 * 60;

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

    /// **The answer to `start` on this connection's pool's runner was lost** (#10845): the pool
    /// is untrusted as [`Self::ran_unsandboxed`] leaves it, until [`Self::checks_lost_starts`] has
    /// it from the runner what the start did. One that could not be kept is not asked of, and
    /// leaves the pool untrusted.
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

    /// The answer to `start` came after the window had given up on it: what it says is as good as
    /// the check's. It is `marks` where the chat ran without the sandbox.
    pub(super) fn answered_late(&self, start: &LostStart, marks: Option<Cause>) {
        if let Err(why) = self.settles(start, marks) {
            tracing::warn!("purlis: {why}");
        }
    }

    /// `start` is known of: marked for good by `marks`, or, for none, as if it had been answered.
    fn settles(&self, start: &LostStart, marks: Option<Cause>) -> Result<(), String> {
        let Some((window, pool)) = self.window_and_pool() else {
            return Ok(());
        };
        let _settling = lock(&window.settling);
        if let Some(config) = window.runners_config() {
            match marks {
                Some(cause) => runnertaint::confirm_lost_start(&config, &start.run, cause)?,
                None => runnertaint::withdraw_lost_start(&config, &start.run)?,
            }
        }
        let mut untrusted = lock(&window.untrusted);
        if let Some(held) = untrusted.get_mut(pool) {
            held.lost.retain(|one| one.run != start.run);
            held.for_good |= marks.is_some();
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
            let marks = match self.what_it_did(&links, &start) {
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

    /// What the hosts `links` reach say `start` did: the first that knows, or, where none of them
    /// ever will, as [`Self::cannot_say`] has it.
    fn what_it_did(&self, links: &[Arc<HostLink>], start: &LostStart) -> Said {
        let mut asked_again = links.is_empty();
        for link in links {
            match said_of(link, start) {
                Said::NotYet => asked_again = true,
                Said::NotKnown => {}
                known => return known,
            }
        }
        if asked_again {
            Said::NotYet
        } else {
            self.cannot_say()
        }
    }

    /// No host asked can say. Where the pool keeps another runner, which drains after an
    /// update, that one may be the one that was sent the start: it is asked of on, until one of
    /// them is left.
    fn cannot_say(&self) -> Said {
        let (Some(config), Some(pool)) = (self.runners_config(), self.pool()) else {
            return Said::Marks(Cause::StartLost);
        };
        match runnertaint::runners_kept(&config, pool) {
            Some(0 | 1) => Said::Marks(Cause::StartLost),
            Some(_) | None => Said::NotYet,
        }
    }
}

/// What the host `link` reaches says `start` did.
fn said_of(link: &HostLink, start: &LostStart) -> Said {
    let asked = Command::StartCameTo {
        project: start.project.clone(),
        run: start.run.clone(),
        host: start.host.clone(),
    };
    match link.call_refused_within(asked, ANSWER_WITHIN) {
        Ok(Answer::StartCameTo(came_to)) => match came_to {
            session::StartCameTo::Starting {} => Said::NotYet,
            session::StartCameTo::Nothing {} => Said::Harmless,
            session::StartCameTo::Ran { sandbox } => ran_in(Some(&sandbox)),
            session::StartCameTo::NotKnown {} => Said::NotKnown,
        },
        Err(refused) if refused.code == session::UNKNOWN_COMMAND => {
            what_an_older_host_lists(link, start)
        }
        // No answer, or a link that is down: nothing was said of the start.
        Ok(_) | Err(_) => Said::NotYet,
    }
}

/// The same, of a host before 1.134, which says only which programs it has: one it lists says
/// how it runs, and one it does not may have run and been closed.
fn what_an_older_host_lists(link: &HostLink, start: &LostStart) -> Said {
    let asked = Command::ProgramsOf {
        project: start.project.clone(),
    };
    match link.call_refused_within(asked, ANSWER_WITHIN) {
        Ok(Answer::Programs(programs)) => {
            let its = programs
                .iter()
                .find(|one| one.run.as_deref() == Some(start.run.as_str()));
            match its {
                Some(program) => ran_in(program.sandbox.as_ref()),
                None if start.age_secs() < LISTED_WITHIN_SECS => Said::NotYet,
                None => Said::NotKnown,
            }
        }
        Err(refused) if refused.code == session::PROGRAMS_NOT_KNOWN => Said::NotKnown,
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

impl HostLink {
    /// **Which host this link reaches now, by the name it gives itself** (1.134, #10845), asked
    /// just before a start is sent to it: only the very host a start was sent to can say later that
    /// nothing started. None where it does not say.
    pub(super) fn its_host(&self) -> Option<String> {
        if self.version() < session::SAYS_WHAT_STARTED {
            return None;
        }
        match self.call_refused_within(Command::WhichHost, NAMES_ITSELF_WITHIN) {
            Ok(Answer::ThisHost { host }) => Some(host),
            Ok(_) | Err(_) => None,
        }
    }
}
