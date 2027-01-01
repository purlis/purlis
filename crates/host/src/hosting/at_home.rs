// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The projects this host is the home of** (#10618, ADR 0134): opened as the host starts, and
//! held with no window until a device says otherwise.
//!
//! The binary says whether each may open ([`crate::Homes`]), and only one it says is open is
//! held here. Holding one is what a window's hold is, less the link: its hook channel and its
//! decider are opened once, and a window that holds it too finds them as they are.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::session::{self, Answer, AtHome, HomeStands, Refusal, StartProgram};

use super::{
    Held, HeldAt, Hosting, Peer, Saving, State, Stopped, held_at, held_by, link_of,
    no_such_project, not_started,
};

impl Held {
    /// Whether anything holds it: a link, or this host as its home. One held by neither is kept
    /// only for the programs in it, until its grace period passes.
    pub(super) fn is_held(&self) -> bool {
        self.home || !self.links.is_empty()
    }
}

/// How soon what could not be kept of a chat is written again, and the longest it waits after that.
const WRITES_AGAIN_AFTER: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(60));

/// How many chats a home starts again at once: each is a harness and its sandbox coming up, and one
/// that hangs leaves room for the others.
const BACK_AT_ONCE: usize = 3;

/// How long a window that opens a project waits for the starts its home has under way there: less than
/// it waits for an answer, thirty seconds.
const ITS_STARTS_WITHIN: Duration = Duration::from_secs(20);

/// How often it is looked whether they are over.
const LOOKS_EVERY: Duration = Duration::from_millis(50);

/// Why a window's start of a chat waits on its home's own, which was given up.
const GIVING_UP: &str = "this chat was being started again when the project was opened, and that start \
                         took too long: it is being ended, and then the chat can be started. Try \
                         again in a moment. If it stays so, restarting purlis's session host on \
                         that machine ends it";

/// How long a stop waits until it is kept that the chat is not to be started again. It goes on then: no
/// disk holds a stop up.
const KEPT_WITHIN: Duration = Duration::from_secs(2);

/// Writes, of the chats of one project, what may be started again no more, as they are once it is called.
/// It blocks.
type Writes = Arc<dyn Fn(&Hosting) -> Result<(), String> + Send + Sync>;

/// What writes one project's part of a stop. It blocks.
type Job = Box<dyn FnOnce() + Send>;

/// Why a home's start of a chat again came to nothing where a window was told of none.
pub(super) const A_WINDOW_HAS_IT: &str =
    "a window opened its project meanwhile, and starts it itself";

/// How often a host asks whether it is the home, or is a runner's now: nothing tells it that
/// another version's host ended, or that this machine was paired.
const ASKS_AGAIN_AFTER: Duration = Duration::from_secs(1);

impl Hosting {
    /// Opens each project this host is the home of, as it starts and before it serves anyone.
    /// One that may not open stays closed, which is said here and to whoever asks
    /// ([`Self::home_projects`]).
    ///
    /// **One host is the home, whatever versions run side by side**: a project's hooks are heard
    /// at one socket, so a second home would leave the first one's chats unheard. While a host
    /// of another version is, this one opens nothing, and opens its projects once that one ends.
    pub fn open_its_projects(&self) {
        let Some(homes) = self.inner.homes.get() else {
            return;
        };
        let is_home = homes.is_the_home();
        if is_home == Ok(false) {
            crate::say(
                "a session host of another version is the home of this machine's projects, or its \
                 chats still run in them, so this one opens them once that is over",
            );
        } else {
            // Why it can be none is said of each project there is.
            self.opens_each_that_may(homes.as_ref());
        }
        self.goes_on_asking(Arc::clone(homes), is_home == Ok(true));
    }

    /// Asks on, on a thread of its own, for as long as this host lives: a host that is not the home
    /// yet, or could not tell, opens its projects once it is, and one whose machine is paired
    /// meanwhile is the home of none. `opened` says whether it opened them already.
    fn goes_on_asking(&self, homes: Arc<dyn crate::Homes>, mut opened: bool) {
        let host = Arc::downgrade(&self.inner);
        // What a project's channel asks of the runtime later is asked of the one opening it.
        let runtime = tokio::runtime::Handle::try_current().ok();
        let asks = std::thread::Builder::new()
            .name("purlisd-asks-if-home".into())
            .spawn(move || {
                // Paired while no host ran: what ran here before does not come back once it is unpaired.
                if !opened
                    && homes.is_a_runners() == Ok(true)
                    && let Some(inner) = host.upgrade()
                {
                    let _runtime = runtime.as_ref().map(tokio::runtime::Handle::enter);
                    Hosting { inner }.no_chat_is_to_run(Vec::new());
                }
                loop {
                    std::thread::sleep(ASKS_AGAIN_AFTER);
                    // It ends with its host.
                    if host.strong_count() == 0 {
                        return;
                    }
                    let paired = homes.is_a_runners() == Ok(true);
                    let moved = if opened {
                        paired
                    } else {
                        !paired && homes.is_the_home() == Ok(true)
                    };
                    if !moved {
                        continue;
                    }
                    let Some(inner) = host.upgrade() else {
                        return;
                    };
                    let hosting = Hosting { inner };
                    // Devices are served by now: none opens or leaves one meanwhile.
                    let _turn = hosting.inner.homes_turn.blocking_lock();
                    let _runtime = runtime.as_ref().map(tokio::runtime::Handle::enter);
                    if paired {
                        hosting.is_the_home_of_none();
                    } else {
                        hosting.opens_each_that_may(homes.as_ref());
                    }
                    opened = !paired;
                }
            });
        if let Err(why) = asks {
            crate::say(&format!(
                "this host cannot ask again whether it is the home of its projects, so what it \
                 opened now stays as it is until it starts again: {why}"
            ));
        }
    }

    /// Ends every hold this host has as its home: this machine is a desktop's runner now.
    fn is_the_home_of_none(&self) {
        let gone = {
            let mut state = self.state();
            let homes: Vec<HeldAt> = state
                .projects
                .iter()
                .filter(|(_, held)| held.home)
                .map(|(at, _)| at.clone())
                .collect();
            self.held_at_home_no_more(&mut state, &homes)
        };
        drop(gone);
        self.inner.changed.notify_one();
        crate::say("this machine is a desktop's runner now, so it is the home of no project");
        // Nor do its chats come back once it is a runner no more.
        self.no_chat_is_to_run(Vec::new());
    }

    fn opens_each_that_may(&self, homes: &dyn crate::Homes) {
        let kept = match homes.kept() {
            Ok(kept) => kept,
            Err(why) => {
                crate::say(&format!(
                    "the projects this host is the home of could not be read, so it opens none: \
                     {why}"
                ));
                return;
            }
        };
        // Counted before it is asked, so a stop that comes between the two is one of them.
        let stops = self.inner.stops_thrown.load(Ordering::SeqCst);
        let stopped = self.is_stopped_now();
        for one in kept {
            match &one.stands {
                HomeStands::Open => match self.hold_at_home(&one) {
                    Ok(()) if stopped => {}
                    Ok(()) => self.brings_its_chats_back(
                        HeldAt {
                            project: one.project.clone(),
                            path: PathBuf::from(&one.path),
                        },
                        stops,
                    ),
                    Err(why) => crate::say(&format!(
                        "project {} at {} is not opened: {why}",
                        one.project, one.path
                    )),
                },
                HomeStands::Asks { .. } => crate::say(&format!(
                    "project {} at {} is not opened: it must be approved first",
                    one.project, one.path
                )),
                HomeStands::Closed { why } => crate::say(&format!(
                    "project {} at {} is not opened: {why}",
                    one.project, one.path
                )),
            }
        }
        // A stop from before this host: what ran until then is not started once agents may run again.
        if stopped {
            self.no_chat_is_to_run(Vec::new());
        }
    }

    /// **Starts the chats that were open at `at` again** (#10618), as this host starts or becomes the
    /// home, a few at a time in their order: each under its id and number, decided as any start of
    /// this home's own is. One that does not start is said, and holds up no other. A window that
    /// holds the project puts its chats back itself, so from then on this starts no more. Nor does it
    /// from a stop of every agent on, also once they may run again: `stops` is how many there were.
    fn brings_its_chats_back(&self, at: HeldAt, stops: u64) {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let host = Arc::downgrade(&self.inner);
        let links_came = links_that_came(&self.state(), &at);
        runtime.spawn(async move {
            let path = at.path.clone();
            let Some(inner) = host.upgrade() else {
                return;
            };
            let runs = Hosting { inner }.state().programs.keys().cloned().collect();
            let asks = move || homes.come_back(&path, &runs);
            let back = match tokio::task::spawn_blocking(asks).await {
                Ok(Ok(back)) => back,
                Ok(Err(why)) => {
                    return crate::say(&format!(
                        "no chat of project {} is started again: {why}",
                        at.project
                    ));
                }
                Err(_) => return,
            };
            let mut starting = tokio::task::JoinSet::new();
            for chat in back {
                if starting.len() >= BACK_AT_ONCE {
                    starting.join_next().await;
                }
                // It ends with its host.
                let Some(inner) = host.upgrade() else {
                    return;
                };
                let hosting = Hosting { inner };
                if hosting.inner.stops_thrown.load(Ordering::SeqCst) != stops {
                    break;
                }
                // A window that came knows the chats better than what was read before it, also where it
                // has gone again.
                if !no_window_came(&hosting.state(), &at, links_came) {
                    break;
                }
                if !hosting.may_bring_back(&at, &chat) {
                    continue;
                }
                let project = at.project.clone();
                starting.spawn(async move {
                    let number = chat.number;
                    if let Err(why) = hosting.start_again(project, chat, links_came).await {
                        crate::say(&format!("chat {number} is not started again: {}", why.why));
                    }
                });
            }
            starting.join_all().await;
        });
    }

    /// Whether `chat`, this home's to start again at `at`, does not run already.
    fn may_bring_back(&self, at: &HeldAt, chat: &crate::ComesBack) -> bool {
        let state = self.state();
        !state.programs.contains_key(&chat.id) && !is_taken(&state, at, chat.number)
    }

    /// Holds `one`, which may open, as its home, or says why it stays closed, which is kept for
    /// whoever asks ([`Self::home_projects`]). It blocks.
    fn hold_at_home(&self, one: &AtHome) -> Result<(), String> {
        let at = HeldAt {
            project: one.project.clone(),
            path: PathBuf::from(&one.path),
        };
        let held = self.held_at_home(&at, one);
        let mut state = self.state();
        match &held {
            Ok(()) => state.not_at_home.remove(&at),
            Err(why) => state.not_at_home.insert(at, why.clone()),
        };
        drop(state);
        self.inner.changed.notify_one();
        held
    }

    fn held_at_home(&self, at: &HeldAt, one: &AtHome) -> Result<(), String> {
        self.settles_who_was_there(at)?;
        let mut state = self.state();
        let heard = state.projects.get(at).and_then(|held| held.channel.clone());
        let channel = match heard {
            Some(channel) => Some(channel),
            None => {
                if let Some(homes) = self.inner.homes.get() {
                    homes.still_there(one)?;
                }
                // Opened under the hold, as a window's is: no place has two channels.
                self.opened_channel(at)
                    .map_err(|why| format!("its chats' hooks could not be heard: {why}"))?
            }
        };
        let links_came = state.a_hold();
        let held = state.projects.entry(at.clone()).or_insert_with(|| Held {
            links: HashMap::new(),
            links_came,
            home: false,
            channel: None,
        });
        // One left and opened again is another hold, also where a chat kept it here meanwhile.
        if !held.home {
            held.links_came = links_came;
        }
        held.home = true;
        held.channel = channel;
        state.unheld_since.remove(at);
        drop(state);
        self.keeps_what_runs_there(at);
        Ok(())
    }

    /// Keeps each chat that runs at `at`, whose home this host is now, as running: a window's that was
    /// started before. One taken back from the last host stays as it was kept: what is not kept of it may
    /// be a stop that host did not live to finish. It blocks.
    fn keeps_what_runs_there(&self, at: &HeldAt) {
        let Some(homes) = self.inner.homes.get() else {
            return;
        };
        let there: Vec<(String, Option<String>)> = self
            .state()
            .programs
            .iter()
            .filter(|(_, hosted)| hosted.at == *at && !hosted.ended && hosted.number > 0)
            .filter(|(_, hosted)| !hosted.taken_back)
            .map(|(id, hosted)| (id.clone(), hosted.run.clone()))
            .collect();
        for (id, run) in there {
            if let Err(why) = self.keeps_as_running(homes.as_ref(), at, &id, run.as_deref()) {
                crate::say(&format!(
                    "chat {id} runs, and that is not kept, so it is not started again with no \
                     window: {why}"
                ));
            }
        }
    }

    /// Keeps run `run` of chat `id` at `at` as running, where it is what this host has listed there now
    /// and nothing is stopping it. One step with that look, and so with every stop: a start heard of late
    /// says nothing of a later run, nor undoes its own stop. It blocks.
    fn keeps_as_running(
        &self,
        homes: &dyn crate::Homes,
        at: &HeldAt,
        id: &str,
        run: Option<&str>,
    ) -> Result<(), String> {
        let its = self.keeping_what_runs(&at.path);
        let _one_step = held(&its);
        let runs = {
            let state = self.state();
            is_home_at(&state, at)
                && state.programs.get(id).is_some_and(|hosted| {
                    hosted.at == *at && hosted.run.as_deref() == run && !is_stopping(hosted)
                })
        };
        if runs {
            homes.start_went(&at.path, id, run, true)
        } else {
            Ok(())
        }
    }

    /// What is held while what runs in the project at `path` is written.
    fn keeping_what_runs(&self, path: &Path) -> Arc<Mutex<()>> {
        let mut each = held(&self.inner.keeping_what_runs);
        Arc::clone(each.entry(path.to_owned()).or_default())
    }

    /// Lets go of any other project held in the folder of `at`: its folder has another id now, and
    /// two channels on one socket would leave the first one's chats unheard. One with a chat in
    /// it, or that a window holds, stays, and the one that is there now is not opened.
    fn settles_who_was_there(&self, at: &HeldAt) -> Result<(), String> {
        let gone = {
            let mut state = self.state();
            let others: Vec<HeldAt> = state
                .projects
                .keys()
                .filter(|held| held.path == at.path && held.project != at.project)
                .cloned()
                .collect();
            let used = others
                .iter()
                .any(|other| !state.projects[other].links.is_empty() || is_in_use(&state, other));
            if used {
                return Err(
                    "another project was opened in its folder, and a chat or a window still has \
                     that one open: close it, then open this one again"
                        .to_owned(),
                );
            }
            self.held_at_home_no_more(&mut state, &others)
        };
        // Its channel's socket is let go of before the next one binds it.
        drop(gone);
        Ok(())
    }

    /// Ends this host's hold, as its home, on each project of `ends`. What is let go of is
    /// answered, to be dropped with nothing of the host locked: a hook channel stops, and a saver
    /// blocks.
    fn held_at_home_no_more(
        &self,
        state: &mut State,
        ends: &[HeldAt],
    ) -> (Vec<Held>, Vec<Box<dyn Saving>>) {
        let mut gone: Vec<Held> = Vec::new();
        let mut saving: Vec<Box<dyn Saving>> = Vec::new();
        for at in ends {
            let in_it = is_in_use(state, at);
            let Some(held) = state.projects.get_mut(at) else {
                continue;
            };
            held.home = false;
            if !held.links.is_empty() {
                continue;
            }
            if in_it {
                state
                    .unheld_since
                    .entry(at.clone())
                    .or_insert(Instant::now());
            } else {
                gone.extend(state.projects.remove(at));
                // Nobody holds it now: it is saved no more, as after a let go.
                saving.extend(state.saving.remove(at));
                self.home_asks_let_go(state, [at]);
            }
        }
        (gone, saving)
    }

    /// Opens the project at `path` with this host as its home, where it may open; else answers
    /// what the person is asked.
    pub(super) async fn open_at_home(
        &self,
        path: String,
        approving: Option<String>,
    ) -> Result<Answer, Refusal> {
        let _turn = self.inner.homes_turn.lock().await;
        let mut one = self
            .asks_its_homes(path, move |homes, path| {
                homes.open(path, approving.as_deref())
            })
            .await?;
        if one.stands == HomeStands::Open {
            // Opening a channel binds a socket and reads what the project kept.
            let (hosting, opened) = (self.clone(), one.clone());
            if let Err(why) = off_the_runtime(move || Ok(hosting.hold_at_home(&opened))).await? {
                one.stands = HomeStands::Closed { why };
            }
        }
        Ok(Answer::AtHome(one))
    }

    /// This host is the home of the project at `path` no more. What is in it goes on: a window
    /// that holds it holds it still, and with none it is as one whose window went.
    pub(super) async fn leave_home(&self, path: String) -> Result<Answer, Refusal> {
        // Its folder may be gone or be a link now, so the path held is matched as it was said too.
        let said = PathBuf::from(&path);
        let _turn = self.inner.homes_turn.lock().await;
        let left = self
            .asks_its_homes(path, |homes, path| Ok(homes.leave(path)))
            .await?;
        let ended = self.is_home_no_more(&said, &left).await;
        // From here on none is kept as running there, so what is kept goes once: where it was left.
        if left.was == Ok(true) || ended {
            let (hosting, root) = (self.clone(), left.root.clone());
            let none =
                self.of_its_numbers(move |homes| hosting.writes_that_none_runs(homes, &root));
            if let Err(why) = none.await {
                crate::say(&format!(
                    "which chats ran in {} is still kept: {}",
                    left.root.display(),
                    why.why
                ));
            }
        }
        match left.was {
            Ok(was) if was || ended => Ok(Answer::Done),
            Ok(_) => Err(Refusal {
                code: session::NO_SUCH_PROJECT.into(),
                why: "this session host is not the home of a project there".into(),
                data: None,
            }),
            Err(why) if ended => Err(refused(format!(
                "{why}. The project is held here no more, but may still be on the list, and is \
                 opened again as this session host next starts if it is"
            ))),
            Err(why) => Err(refused(why)),
        }
    }

    /// Ends every hold this host has, as its home, on the project `left` names or at the path it
    /// was `said` by: whether there was one.
    async fn is_home_no_more(&self, said: &Path, left: &crate::Left) -> bool {
        let (ended, gone, saving) = {
            let mut state = self.state();
            let state = &mut *state;
            let homes_at = |path: &Path| -> Vec<HeldAt> {
                state
                    .projects
                    .iter()
                    .filter(|(at, held)| held.home && at.path == path)
                    .map(|(at, _)| at.clone())
                    .collect()
            };
            let mut ends = homes_at(said);
            // Where the path is a link now, what it leads to may be another of its projects: that
            // one is left only where it is what came off the list, or nothing is held as said.
            if left.root != said && (ends.is_empty() || left.was == Ok(true)) {
                ends.extend(homes_at(&left.root));
            }
            state
                .not_at_home
                .retain(|at, _| at.path != said && at.path != left.root);
            let (gone, saving) = self.held_at_home_no_more(state, &ends);
            (!ends.is_empty(), gone, saving)
        };
        // Its hook channel stops outside the hold, as a let go's does, and its saver off the
        // runtime.
        drop(gone);
        if !saving.is_empty() {
            let _ = tokio::task::spawn_blocking(move || drop(saving)).await;
        }
        self.inner.changed.notify_one();
        ended
    }

    /// **What was dealt before in `project`, where this host is its home** (#10618): asked of the
    /// project's own files before each number is dealt in it, as a window may have dealt some
    /// since, and counted from here on. Answers the place, or `None` where only a window holds
    /// it, which knows its numbers itself. Where they cannot be told, none is dealt.
    pub(super) async fn knows_its_numbers(
        &self,
        project: &str,
        asked: Option<&Peer>,
    ) -> Result<Option<HeldAt>, Refusal> {
        let at = {
            let state = self.state();
            let at = place_for(&state, project, asked)?;
            if !is_home_at(&state, &at) {
                return Ok(None);
            }
            at
        };
        let path = at.path.clone();
        let dealt = self.of_its_numbers(move |homes| homes.dealt(&path)).await?;
        let mut state = self.state();
        let known = state.dealt.entry(at.clone()).or_default();
        // What a link said was dealt counts only as far as a project's numbers can have gone since
        // its files were written: past that it would leave this home no number to deal.
        *known = if *known > dealt.saturating_add(MOST_AHEAD) {
            dealt
        } else {
            (*known).max(dealt)
        };
        drop(state);
        Ok(Some(at))
    }

    /// Keeps `number` as dealt at `home`, a place this host is the home of, for the chat `chat`
    /// where one is named, or refuses what it was dealt for.
    pub(super) async fn keeps_its_number(
        &self,
        home: &HeldAt,
        number: u32,
        chat: Option<&str>,
    ) -> Result<(), Refusal> {
        let (path, chat) = (home.path.clone(), chat.map(str::to_owned));
        self.of_its_numbers(move |homes| homes.deals(&path, number, chat.as_deref()))
            .await
    }

    /// Off the runtime, `ends` what is left of run `run` of the closed chat `chat`, chat `number` at
    /// `at`, and then, where this host is the home there and no chat has that number again, what
    /// the binary kept of that run goes. While one is being started under it, that waits: it goes
    /// if that start fails, and stays with the chat if it does not ([`StartingAs`]).
    pub(super) fn its_chat_is_over(
        &self,
        at: HeldAt,
        number: u32,
        chat: &str,
        run: Option<String>,
        ends: impl FnOnce() + Send + 'static,
    ) {
        let (hosting, chat) = (self.clone(), chat.to_owned());
        tokio::task::spawn_blocking(move || {
            ends();
            let over = {
                let mut state = hosting.state();
                let its = (at.clone(), number);
                if let Some(starting) = state.numbers_starting.get_mut(&its) {
                    starting.ended.push(EndedMeanwhile { chat, run });
                    return;
                }
                is_home_at(&state, &at) && !is_taken(&state, &at, number)
            };
            if over {
                let compose = &hosting.inner.compose;
                compose.is_over(&at.path, number, &chat, run.as_deref());
            }
        });
    }

    /// Whether this host is the home of the project at `at` and no desktop's runner, asked now:
    /// where that cannot be told, it is not. It blocks.
    pub(super) fn is_surely_the_home_of(&self, at: &HeldAt) -> bool {
        let held = is_home_at(&self.state(), at);
        held && self
            .inner
            .homes
            .get()
            .is_some_and(|homes| homes.is_a_runners() == Ok(false))
    }

    /// Keeps `chat` as this home's, about to start at `home`, or refuses the start. The number is
    /// `starting_as`'s until it is written, also where the ask is dropped meanwhile: what a dropped
    /// start leaves is taken off after that.
    pub(super) async fn keeps_its_chat(
        &self,
        home: &HeldAt,
        chat: crate::ChatAtHome,
        starting_as: Option<StartingAs>,
    ) -> Result<(), Refusal> {
        let path = home.path.clone();
        self.of_its_numbers(move |homes| {
            let _starting_as = starting_as;
            homes.starts(&path, &chat)
        })
        .await
    }

    /// The chat `id` kept at `home` runs now, in its run `run`, as `process`. Where that cannot be
    /// written it runs all the same, and it is written again for as long as it runs.
    pub(super) async fn its_chat_began(
        &self,
        home: &HeldAt,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) {
        let began = Began {
            path: home.path.clone(),
            chat: id.to_owned(),
            run: run.map(str::to_owned),
            process,
        };
        if let Err(why) = self.keeps_that_it_began(began.clone()).await {
            self.writes_again(began, &why.why);
        }
    }

    /// The program `id` at `at`, taken back from the last host as `process`: where its project's home
    /// keeps it, that is written, as the last host may not have come to it. It blocks.
    #[cfg(target_os = "linux")]
    pub(super) fn its_chat_goes_on(&self, at: &HeldAt, id: &str, run: Option<&str>, process: u32) {
        let Some(homes) = self.inner.homes.get() else {
            return;
        };
        if let Err(why) = homes.began(&at.path, id, run, Some(process)) {
            let began = Began {
                path: at.path.clone(),
                chat: id.to_owned(),
                run: run.map(str::to_owned),
                process: Some(process),
            };
            self.writes_again(began, &why);
        }
    }

    /// What the last host `left` running, about to be settled as ended: where its project's home keeps
    /// it with no process, the one it was noted as is written, so it is known to be over. It blocks.
    pub(super) fn keeps_what_it_ran_as(&self, left: &crate::Started) {
        if let Some(homes) = self.inner.homes.get()
            && let Err(why) = homes.was_left(left)
        {
            crate::say(&format!(
                "which process chat {} ran as is not kept: {why}",
                left.program
            ));
        }
    }

    async fn keeps_that_it_began(&self, one: Began) -> Result<(), Refusal> {
        self.of_its_numbers(move |homes| {
            homes.began(&one.path, &one.chat, one.run.as_deref(), one.process)
        })
        .await
    }

    /// Says that `one` could not be kept, for `why`, and writes it again until it is, or its program
    /// runs here no more.
    fn writes_again(&self, one: Began, why: &str) {
        crate::say(&format!(
            "chat {} runs, and that is not kept, so it is tried again: {why}",
            one.chat
        ));
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let host = Arc::downgrade(&self.inner);
        runtime.spawn(async move {
            let (mut after, longest) = WRITES_AGAIN_AFTER;
            loop {
                tokio::time::sleep(after).await;
                // It ends with its host.
                let Some(inner) = host.upgrade() else {
                    return;
                };
                let hosting = Hosting { inner };
                let runs = hosting
                    .state()
                    .programs
                    .get(&one.chat)
                    .is_some_and(|hosted| hosted.run == one.run && !hosted.ended);
                if !runs || hosting.keeps_that_it_began(one.clone()).await.is_ok() {
                    return;
                }
                after = (after * 2).min(longest);
            }
        });
    }

    /// Keeps that run `run` of the chat `id` at `at` was `stopped`, so it is not started again as this
    /// host next starts. A host's own end is no stop, and a close is over altogether
    /// ([`Self::keeps_it_no_more`]). It blocks.
    pub(super) fn keeps_that_it_was_stopped(
        &self,
        at: &HeldAt,
        id: &str,
        run: Option<String>,
        stopped: Option<Stopped>,
        runtime: Option<tokio::runtime::Handle>,
    ) {
        if stopped.is_some_and(is_an_act) {
            let over = ClosedRun {
                at: at.clone(),
                chat: id.to_owned(),
                run,
            };
            self.keeps_its_end(over, NotToRun::Stopped, runtime);
        }
    }

    /// [`Self::keeps_that_it_was_stopped`], of what the last host `left` running as every agent was
    /// stopped: that host did not live to finish the stop. It blocks.
    pub(super) fn keeps_the_stop_of_what_was_left(&self, left: &crate::Started) {
        let over = ClosedRun {
            at: HeldAt {
                project: left.project.clone(),
                path: left.project_path.clone(),
            },
            chat: left.program.clone(),
            run: left.run.clone(),
        };
        let runtime = tokio::runtime::Handle::try_current().ok();
        self.keeps_its_end(over, NotToRun::Stopped, runtime);
    }

    /// **Each of `ending` is about to be ended by an act, and is kept as running no more first**, so a
    /// host that dies between the two does not start it again. Where that takes longer than
    /// [`KEPT_WITHIN`] or cannot be written the stop goes on, which is said, and it is written all the
    /// same. It blocks.
    pub(super) fn is_no_more_to_run(&self, ending: Vec<ClosedRun>) {
        if self.inner.homes.get().is_some() {
            says_if_late(all_within(self.ends_of(ending), KEPT_WITHIN));
        }
    }

    /// [`Self::is_no_more_to_run`], and no chat at all of the projects this host is the home of, or was
    /// until this machine was paired: every agent was stopped, or they are the home's no more. It blocks.
    pub(super) fn no_chat_is_to_run(&self, ending: Vec<ClosedRun>) {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return;
        };
        let runtime = tokio::runtime::Handle::try_current().ok();
        let mut jobs = self.ends_of(ending);
        let open: HashSet<PathBuf> = {
            let state = self.state();
            let homes_of = state.projects.iter().filter(|(_, held)| held.home);
            homes_of.map(|(at, _)| at.path.clone()).collect()
        };
        for path in open.clone() {
            let (hosting, runtime) = (self.clone(), runtime.clone());
            jobs.push(Box::new(move || {
                hosting.keeps_none_running(path, runtime);
            }));
        }
        // And each it does not hold now, where no other host is their home.
        let hosting = self.clone();
        jobs.push(Box::new(move || {
            if homes.is_the_home() != Ok(true) && homes.is_a_runners() != Ok(true) {
                return;
            }
            let kept = match homes.kept() {
                Ok(kept) => kept,
                Err(why) => {
                    return crate::say(&format!(
                        "which projects are closed here could not be read, so chats of them may be \
                         started again with no window: {why}"
                    ));
                }
            };
            for one in kept {
                let path = PathBuf::from(&one.path);
                if !open.contains(&path) && homes.still_there(&one).is_ok() {
                    hosting.keeps_none_running(path, runtime.clone());
                }
            }
        }));
        says_if_late(all_within(jobs, KEPT_WITHIN));
    }

    /// What keeps each of `ending` as running no more: a job for each project, so none waits on
    /// another's disk.
    fn ends_of(&self, ending: Vec<ClosedRun>) -> Vec<Job> {
        let runtime = tokio::runtime::Handle::try_current().ok();
        let mut each: HashMap<PathBuf, Vec<ClosedRun>> = HashMap::new();
        for one in ending {
            each.entry(one.at.path.clone()).or_default().push(one);
        }
        let job = |ending: Vec<ClosedRun>| -> Job {
            let (hosting, runtime) = (self.clone(), runtime.clone());
            Box::new(move || {
                for one in ending {
                    hosting.keeps_its_end(one, NotToRun::Stopped, runtime.clone());
                }
            })
        };
        each.into_values().map(job).collect()
    }

    /// [`Self::is_no_more_to_run`], off the runtime.
    pub(super) async fn are_no_more_to_run(&self, ending: Vec<ClosedRun>) {
        let hosting = self.clone();
        let _ = tokio::task::spawn_blocking(move || hosting.is_no_more_to_run(ending)).await;
    }

    /// The chat `id`, which this host has no program of, is closed: no project whose home it is keeps it
    /// as running.
    pub(super) async fn keeps_none_of_it(&self, id: &str) {
        let homes_of: Vec<HeldAt> = self
            .state()
            .projects
            .iter()
            .filter(|(_, held)| held.home)
            .map(|(at, _)| at.clone())
            .collect();
        let ending = homes_of.into_iter().map(|at| ClosedRun {
            at,
            chat: id.to_owned(),
            run: None,
        });
        self.are_no_more_to_run(ending.collect()).await;
    }

    /// Writes that the run `over` names is not to be started again, which is `how`: where another run of
    /// that chat is listed here, it says nothing of that one. It blocks.
    fn writes_its_end(
        &self,
        homes: &dyn crate::Homes,
        over: &ClosedRun,
        how: NotToRun,
    ) -> Result<(), String> {
        let its = self.keeping_what_runs(&over.at.path);
        let _one_step = held(&its);
        if matches!(how, NotToRun::Closed) {
            homes.is_over(&over.at.path, &over.chat, over.run.as_deref())?;
        }
        let another_runs = self.state().programs.get(&over.chat).is_some_and(|hosted| {
            hosted.at == over.at && hosted.run != over.run && !is_stopping(hosted)
        });
        if another_runs {
            return Ok(());
        }
        homes.stopped(&over.at.path, &over.chat)
    }

    /// Writes that no chat of the project at `path` is to be started again, but those that run there by
    /// now with this host as its home: they were started since. It blocks.
    fn writes_that_none_runs(&self, homes: &dyn crate::Homes, path: &Path) -> Result<(), String> {
        let its = self.keeping_what_runs(path);
        let _one_step = held(&its);
        let but = {
            let state = self.state();
            let runs = state.programs.iter().filter(|(_, hosted)| {
                hosted.at.path == path
                    && !hosted.ended
                    && !is_stopping(hosted)
                    && is_home_at(&state, &hosted.at)
            });
            runs.map(|(id, _)| id.clone()).collect()
        };
        homes.none_runs(path, &but)
    }

    /// [`Self::writes_that_none_runs`]. Where that cannot be written it is said, and written again on
    /// `runtime` until it is. It blocks.
    fn keeps_none_running(&self, path: PathBuf, runtime: Option<tokio::runtime::Handle>) {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return;
        };
        let its = path.clone();
        let writes: Writes =
            Arc::new(move |hosting| hosting.writes_that_none_runs(homes.as_ref(), &its));
        if let Err(why) = writes(self) {
            crate::say(&format!(
                "the chats of {} were stopped, and that is not kept, so they may be started again \
                 with no window: {why}",
                path.display()
            ));
            self.writes_until_kept(writes, runtime);
        }
    }

    /// Keeps that the run `over` names is not to be started again. Where that cannot be written it is
    /// said, and written again on `runtime` until it is. It blocks.
    fn keeps_its_end(
        &self,
        over: ClosedRun,
        how: NotToRun,
        runtime: Option<tokio::runtime::Handle>,
    ) {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return;
        };
        let chat = over.chat.clone();
        let writes: Writes =
            Arc::new(move |hosting| hosting.writes_its_end(homes.as_ref(), &over, how));
        if let Err(why) = writes(self) {
            crate::say(&format!(
                "chat {chat} {}, and that is not kept, so it may be started again with no window: \
                 {why}",
                how.said()
            ));
            self.writes_until_kept(writes, runtime);
        }
    }

    /// What `writes` could not write is written again on `runtime`, until it is.
    fn writes_until_kept(&self, writes: Writes, runtime: Option<tokio::runtime::Handle>) {
        let Some(runtime) = runtime else {
            return;
        };
        let host = Arc::downgrade(&self.inner);
        runtime.spawn(async move {
            let (mut after, longest) = WRITES_AGAIN_AFTER;
            loop {
                tokio::time::sleep(after).await;
                // It ends with its host.
                let Some(inner) = host.upgrade() else {
                    return;
                };
                let hosting = Hosting { inner };
                let writes = Arc::clone(&writes);
                let kept = tokio::task::spawn_blocking(move || writes(&hosting));
                if matches!(kept.await, Ok(Ok(()))) {
                    return;
                }
                after = (after * 2).min(longest);
            }
        });
    }

    /// Keeps that the chat `id` at `at` `started`, or that this home's start of it again failed.
    pub(super) async fn its_start_went(
        &self,
        at: &HeldAt,
        id: &str,
        run: Option<&str>,
        started: bool,
    ) {
        let (at, its, run) = (at.clone(), id.to_owned(), run.map(str::to_owned));
        let hosting = self.clone();
        let kept = self
            .of_its_numbers(move |homes| {
                if started {
                    hosting.keeps_as_running(homes, &at, &its, run.as_deref())
                } else {
                    homes.start_went(&at.path, &its, run.as_deref(), false)
                }
            })
            .await;
        if let Err(why) = kept {
            crate::say(&format!(
                "whether chat {id} started is not kept: {}",
                why.why
            ));
        }
    }

    /// **Answers once the home of `project` has started what it was starting there**, for the window
    /// of `peer`, which holds it: that is told every chat that runs, and starts none of them twice.
    /// From its hold on, the home begins to start no other again. One that takes longer than a window
    /// waits is given up: it is not to run once that window was told of the others. Each is waited for
    /// once: another that asks does not wait for it anew. Nor is it waited longer than that in all,
    /// however late one of them began.
    pub(super) async fn its_home_has_started_its_chats(&self, project: &str, peer: &Peer) {
        let within = self.inner.home_starts_within.get().copied();
        let within = within.unwrap_or(ITS_STARTS_WITHIN);
        let ends = Instant::now() + within;
        loop {
            {
                let mut state = self.state();
                let Some(at) = held_by(&state, project, link_of(peer)).cloned() else {
                    return;
                };
                let now = Instant::now();
                let mut under_way = false;
                for ((its, _), one) in &mut state.numbers_starting {
                    if *its != at || !one.by_its_home || one.given_up {
                        continue;
                    }
                    let its_own = *one.waited_for_until.get_or_insert(now + within);
                    if now < its_own && now < ends {
                        under_way = true;
                    } else {
                        one.given_up = one.comes_back;
                    }
                }
                if !under_way {
                    return;
                }
            }
            tokio::time::sleep(LOOKS_EVERY).await;
        }
    }

    /// **What a close found is over**: its project's home keeps that run no more, also where this
    /// host is the home there no longer.
    pub(super) async fn keeps_it_no_more(&self, closed: ClosedRun) {
        let hosting = self.clone();
        let runtime = tokio::runtime::Handle::current();
        let _ = tokio::task::spawn_blocking(move || {
            hosting.keeps_its_end(closed, NotToRun::Closed, Some(runtime));
        })
        .await;
    }

    async fn of_its_numbers<T: Send + 'static>(
        &self,
        asks: impl FnOnce(&dyn crate::Homes) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Refusal> {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return Err(not_started(
                "this session host is the home of no project".into(),
            ));
        };
        off_the_runtime(move || asks(homes.as_ref()))
            .await
            .map_err(|refused| not_started(refused.why))
    }

    /// The projects this host is the home of, each as it stands: open where it is held here now.
    pub(super) async fn home_projects(&self) -> Result<Answer, Refusal> {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return Ok(Answer::HomeProjects(Vec::new()));
        };
        let mut kept = off_the_runtime(move || homes.kept()).await?;
        let state = self.state();
        for one in &mut kept {
            let held = state.projects.iter().any(|(at, held)| {
                held.home && at.project == one.project && at.path == Path::new(&one.path)
            });
            if held {
                one.stands = HomeStands::Open;
            } else if one.stands == HomeStands::Open {
                let at = HeldAt {
                    project: one.project.clone(),
                    path: PathBuf::from(&one.path),
                };
                one.stands = HomeStands::Closed {
                    why: state.not_at_home.get(&at).cloned().unwrap_or_else(|| {
                        "it could not be opened as this session host started, and can be now: \
                         open it again"
                            .into()
                    }),
                };
            }
        }
        Ok(Answer::HomeProjects(kept))
    }

    /// What this host's [`crate::Homes`] says of the project at `path`, asked off the runtime:
    /// it reads the project's folder.
    async fn asks_its_homes<T: Send + 'static>(
        &self,
        path: String,
        asks: impl FnOnce(&dyn crate::Homes, &Path) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Refusal> {
        let Some(homes) = self.inner.homes.get().map(Arc::clone) else {
            return Err(refused(
                "this session host is the home of no project".into(),
            ));
        };
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(refused(
                "a project is named to its home by its whole path on that machine".into(),
            ));
        }
        off_the_runtime(move || asks(homes.as_ref(), &path)).await
    }
}

/// Which hold of the project at `at` was made last here ([`Held::links_came`]).
fn links_that_came(state: &State, at: &HeldAt) -> u64 {
    state.projects.get(at).map_or(0, |held| held.links_came)
}

/// Whether this host is the home of the project at `at` with no window there, and none came since
/// `links_came` had.
fn no_window_came(state: &State, at: &HeldAt, links_came: u64) -> bool {
    state
        .projects
        .get(at)
        .is_some_and(|held| held.home && held.links.is_empty() && held.links_came == links_came)
}

/// Whether a program is in the project at `at`, or a chat is being started in it.
fn is_in_use(state: &State, at: &HeldAt) -> bool {
    state.programs.values().any(|hosted| hosted.at == *at)
        || state.numbers_starting.keys().any(|(its, _)| its == at)
}

/// Whether a chat has `number` at `at`, or is being started under it.
pub(super) fn is_taken(state: &State, at: &HeldAt, number: u32) -> bool {
    let listed = |hosted: &super::Hosted| hosted.at == *at && hosted.number == number;
    state.programs.values().any(listed)
        || state.numbers_starting.contains_key(&(at.clone(), number))
}

/// A chat that runs, as its project's home is to keep it: its run, and the process it runs as.
#[derive(Clone)]
struct Began {
    path: PathBuf,
    chat: String,
    run: Option<String>,
    process: Option<u32>,
}

fn held<T>(one: &Mutex<T>) -> MutexGuard<'_, T> {
    one.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Does each of `jobs` on a thread of its own, and answers whether all were over `within`. One that was
/// not goes on.
fn all_within(jobs: Vec<Job>, within: Duration) -> bool {
    let until = Instant::now() + within;
    let (working, is_done) = std::sync::mpsc::channel::<()>();
    for job in jobs {
        let working = working.clone();
        let does = move || {
            let _working = working;
            job();
        };
        let goes = std::thread::Builder::new().name("purlisd-keeping".into());
        if let Err(why) = goes.spawn(does) {
            crate::say(&format!("a stop could not be kept before it: {why}"));
        }
    }
    drop(working);
    // Nothing is sent: they are over once the last thread lets go of its end.
    let over = is_done.recv_timeout(until.saturating_duration_since(Instant::now()));
    over != Err(std::sync::mpsc::RecvTimeoutError::Timeout)
}

fn says_if_late(all_were_over: bool) {
    if !all_were_over {
        crate::say(&format!(
            "a stop is not kept after {} seconds, so it goes on: a chat it ends may be started again \
             with no window where this host ends before it is",
            KEPT_WITHIN.as_secs()
        ));
    }
}

/// Whether `stopped` is an act that ends a chat, and not its host's own end.
fn is_an_act(stopped: Stopped) -> bool {
    match stopped {
        Stopped::Hibernated
        | Stopped::Closed
        | Stopped::Operator
        | Stopped::Untold
        | Stopped::Killed => true,
        Stopped::Quit => false,
    }
}

/// Whether an act is ending `hosted`, or ended it.
fn is_stopping(hosted: &super::Hosted) -> bool {
    hosted
        .stopping
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some_and(is_an_act)
}

/// A run that a stop or a close ends.
#[derive(Clone)]
pub(super) struct ClosedRun {
    pub(super) at: HeldAt,
    pub(super) chat: String,
    pub(super) run: Option<String>,
}

impl ClosedRun {
    /// Of `hosted`, listed as `program`.
    pub(super) fn of(program: &str, hosted: &super::Hosted) -> ClosedRun {
        ClosedRun {
            at: hosted.at.clone(),
            chat: program.to_owned(),
            run: hosted.run.clone(),
        }
    }
}

impl State {
    /// A hold made now, which is no earlier one.
    pub(super) fn a_hold(&mut self) -> u64 {
        self.holds_made += 1;
        self.holds_made
    }
}

/// How a run ended that is not to be started again.
#[derive(Clone, Copy)]
enum NotToRun {
    Stopped,
    Closed,
}

impl NotToRun {
    fn said(self) -> &'static str {
        match self {
            NotToRun::Stopped => "was stopped",
            NotToRun::Closed => "was closed",
        }
    }
}

/// A chat being started, under the number it was given.
pub(super) struct Starting {
    /// The id it runs under, and the conversation it goes on with, where its start named one.
    program: String,
    talk: Option<String>,
    /// Whether its home starts it, over no link; and again, as it `comes_back`.
    by_its_home: bool,
    comes_back: bool,
    /// Until when a window that takes the project's chats back waits for it, once one does.
    waited_for_until: Option<Instant>,
    /// A window was told of the project's chats without it, so it is not to run.
    given_up: bool,
    ended: Vec<EndedMeanwhile>,
}

impl Starting {
    pub(super) fn of(
        program: &str,
        start: &StartProgram,
        asked: Option<&Peer>,
        comes_back: bool,
    ) -> Starting {
        Starting {
            program: program.to_owned(),
            talk: start.resume.clone(),
            by_its_home: asked.is_none(),
            comes_back,
            waited_for_until: None,
            given_up: false,
            ended: Vec::new(),
        }
    }
}

/// How a chat its home starts again ran before.
#[derive(Clone, Copy)]
pub(super) struct AsItRan {
    pub(super) sandboxed: bool,
    /// Which hold of its project was the last as its home read which chats to start.
    pub(super) links_came: u64,
}

impl AsItRan {
    /// Why it is not run as `sandbox` says, where that is less than it ran in. Held by its
    /// confinement's proxy alone, it is in no sandbox of this system's.
    pub(super) fn falls_short(self, sandbox: &session::RunSandbox) -> Option<&'static str> {
        let whole = matches!(sandbox, session::RunSandbox::By(word) if word != "proxy");
        (self.sandboxed && !whole).then_some(
            "it ran in the sandbox, and that could not be applied here now: a window that opens its \
             project starts it",
        )
    }
}

/// Refuses `start` where it is a second one of a chat being started at `at`, or where either it or
/// the other comes back and both go on with one conversation; and one that its home starts again,
/// `as_it_ran`, where a window holds the project, or held it since.
pub(super) fn is_nobodys_twice(
    state: &State,
    at: &HeldAt,
    start: &StartProgram,
    as_it_ran: Option<AsItRan>,
) -> Result<(), Refusal> {
    let comes_back = as_it_ran.is_some();
    if as_it_ran.is_some_and(|ran| !no_window_came(state, at, ran.links_came)) {
        return Err(not_started(A_WINDOW_HAS_IT.into()));
    }
    let same = |mine: &Option<String>, its: Option<&String>| its.is_some() && mine.as_ref() == its;
    let twice = state.numbers_starting.iter().find(|((its, _), one)| {
        same(&start.program, Some(&one.program))
            || (its == at
                && (comes_back || one.comes_back)
                && same(&start.resume, one.talk.as_ref()))
    });
    if let Some((_, one)) = twice {
        return Err(not_started(
            if one.given_up {
                GIVING_UP
            } else {
                "this chat, or another in its conversation, is being started already"
            }
            .into(),
        ));
    }
    let goes_on = |hosted: &super::Hosted| {
        hosted.at == *at && !hosted.ended && same(&start.resume, hosted.resumes.as_ref())
    };
    if comes_back && state.programs.values().any(goes_on) {
        return Err(not_started(
            "another chat is in its conversation now".into(),
        ));
    }
    Ok(())
}

/// Whether the chat being started as chat `number` at `at` is not to run ([`Starting`]).
pub(super) fn is_given_up(state: &State, at: &HeldAt, number: u32) -> bool {
    state
        .numbers_starting
        .get(&(at.clone(), number))
        .is_some_and(|starting| starting.given_up)
}

/// A closed run that ended while a chat was being started under its number.
pub(super) struct EndedMeanwhile {
    chat: String,
    run: Option<String>,
}

/// **A number, held by the one start it was given to** (#10618), from the hold it was given in
/// until its chat is listed or the start has failed. Whatever works on the start holds a copy: where
/// the serving of its link is stopped, the ask is dropped and the start may still be composed, so
/// the number is free once the last copy is gone.
#[derive(Clone)]
pub(super) struct StartingAs(Arc<Reserved>);

struct Reserved {
    hosting: Hosting,
    at: HeldAt,
    number: u32,
    /// What it was composed from at its home, until its chat is listed or the binary was told that
    /// it did not start.
    composed: Mutex<Option<StartProgram>>,
    /// Whether it goes on with an earlier run's conversation.
    resumes: bool,
    listed: AtomicBool,
    runtime: tokio::runtime::Handle,
}

impl StartingAs {
    /// `resumes` says whether the start goes on with an earlier run's conversation.
    pub(super) fn taken(
        hosting: &Hosting,
        state: &mut State,
        at: &HeldAt,
        number: u32,
        starting: Starting,
        resumes: bool,
    ) -> Self {
        state
            .numbers_starting
            .insert((at.clone(), number), starting);
        Self(Arc::new(Reserved {
            hosting: hosting.clone(),
            at: at.clone(),
            number,
            composed: Mutex::default(),
            resumes,
            listed: AtomicBool::new(false),
            runtime: tokio::runtime::Handle::current(),
        }))
    }

    /// Whether it is not to run ([`is_given_up`]).
    pub(super) fn is_given_up(&self) -> bool {
        is_given_up(&self.0.hosting.state(), &self.0.at, self.0.number)
    }

    /// `start` is about to be composed under it, at its home: the binary is told if it fails.
    pub(super) fn is_composed(&self, start: &StartProgram) {
        *self.0.composed() = Some(start.clone());
    }

    /// The start failed: answers once what the binary kept of it, as it was composed, is gone.
    pub(super) async fn did_not_start(&self) {
        let failed = self.clone();
        let _ = tokio::task::spawn_blocking(move || failed.0.did_not_start()).await;
    }

    /// Its chat is on `state`'s list from now on, under the same hold. What ended meanwhile was an
    /// earlier run's, which goes with this one.
    pub(super) fn is_listed(&self, state: &mut State) {
        self.0.listed.store(true, Ordering::SeqCst);
        state
            .numbers_starting
            .remove(&(self.0.at.clone(), self.0.number));
    }
}

/// [`StartingAs::did_not_start`], of a start that was given a number.
pub(super) async fn did_not_start(starting_as: Option<&StartingAs>) {
    if let Some(starting_as) = starting_as {
        starting_as.did_not_start().await;
    }
}

impl Reserved {
    fn composed(&self) -> MutexGuard<'_, Option<StartProgram>> {
        self.composed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// It blocks.
    fn did_not_start(&self) {
        let composed = self.composed().take();
        if let Some(start) = composed {
            nothing_is_kept_of(&self.hosting, &self.at, self.number, &start);
        }
    }
}

/// What was kept of `start`, which its home at `at` composed as chat `number` and which did not
/// start, goes. It blocks.
fn nothing_is_kept_of(hosting: &Hosting, at: &HeldAt, number: u32, start: &StartProgram) {
    let compose = &hosting.inner.compose;
    compose.did_not_start(&at.path, number, start);
    if let (Some(homes), Some(chat)) = (hosting.inner.homes.get(), &start.program)
        && start.launch.is_none()
        && let Err(why) = homes.did_not_start(&at.path, chat, start.run.as_deref())
    {
        crate::say(&format!(
            "chat {chat} did not start, and is still kept: {why}"
        ));
    }
}

/// The start that had `number` at `at` failed: the number is free, and what ended meanwhile is
/// over, unless the start `resumes`: the next try goes on with the same conversation, so what was
/// kept of the earlier runs goes with the run that comes of it. A project that start alone kept is let go of: nobody holds it, and there is nothing in it
/// to come back for.
fn is_free(hosting: &Hosting, at: HeldAt, number: u32, resumes: bool) {
    let (ended, gone) = {
        let mut state = hosting.state();
        let ended = state.numbers_starting.remove(&(at.clone(), number));
        let unheld = state.projects.get(&at).is_some_and(|held| !held.is_held());
        let gone = if unheld && !is_in_use(&state, &at) && !state.saving.contains_key(&at) {
            state.unheld_since.remove(&at);
            hosting.home_asks_let_go(&mut state, [&at]);
            state.projects.remove(&at)
        } else {
            None
        };
        (ended, gone)
    };
    // Its hook channel stops outside the hold, as a let go's does.
    drop(gone);
    let ended = ended.filter(|_| !resumes).map(|starting| starting.ended);
    for one in ended.unwrap_or_default() {
        hosting.its_chat_is_over(at.clone(), number, &one.chat, one.run, || {});
    }
}

impl Drop for Reserved {
    fn drop(&mut self) {
        if self.listed.load(Ordering::SeqCst) {
            return;
        }
        let (hosting, at, number) = (self.hosting.clone(), self.at.clone(), self.number);
        let resumes = self.resumes;
        let untold = self.composed().take();
        let Some(start) = untold else {
            let _runtime = self.runtime.enter();
            return is_free(&hosting, at, number, resumes);
        };
        // Its ask was dropped as it was composed: what was kept goes before the number is free.
        self.runtime.spawn_blocking(move || {
            nothing_is_kept_of(&hosting, &at, number, &start);
            is_free(&hosting, at, number, resumes);
        });
    }
}

pub(super) fn is_home_at(state: &State, at: &HeldAt) -> bool {
    state.projects.get(at).is_some_and(|held| held.home)
}

/// Where `project` is for a start `asked` for over a link, or, with none, for this host as its
/// home: only where it is that.
pub(super) fn place_for(
    state: &State,
    project: &str,
    asked: Option<&Peer>,
) -> Result<HeldAt, Refusal> {
    if let Some(peer) = asked {
        return held_at(state, project, link_of(peer));
    }
    let mut homes = state
        .projects
        .iter()
        .filter(|(at, held)| at.project == project && held.home);
    match (homes.next(), homes.next()) {
        (Some((at, _)), None) => Ok(at.clone()),
        // At two folders it is not guessed at, as for a link that holds neither.
        _ => Err(no_such_project(project)),
    }
}

/// How far past the highest number a project's files know a start may name one, or a link may say
/// one was dealt: a window deals a few of its own while a start of it waits on this host.
pub(super) const MOST_AHEAD: u32 = 1000;

/// Whether a start may be given the number it names. A chat its home `comes_back` with has its own;
/// for any other, whether one over a link of `scope` may, where `dealt` is the
/// highest dealt here: a window's or its relay's, which deal the numbers of what they start, and
/// one near those dealt.
pub(super) fn may_name(
    number: Option<u32>,
    dealt: u32,
    scope: Option<Scope>,
    comes_back: bool,
) -> Result<(), Refusal> {
    let Some(number) = number else {
        return Ok(());
    };
    if !comes_back && !matches!(scope, Some(Scope::LocalUi | Scope::RemoteLink)) {
        return Err(not_started(
            "only purlis's window names a chat's number: start it with none, and its project's \
             home deals it one"
                .into(),
        ));
    }
    if number > dealt.saturating_add(MOST_AHEAD) {
        return Err(not_started(format!(
            "chat {number} is far past this project's last one, chat {dealt}, so nothing was \
             started: start it with no number, and its project's home deals it one"
        )));
    }
    Ok(())
}

/// Whether the numbers at `at` may be dealt from: this host is not its home, or read what was
/// dealt there before, as `known` says. It may have become its home since it looked.
pub(super) fn still_knows_its_numbers(
    state: &State,
    at: &HeldAt,
    known: Option<&HeldAt>,
) -> Result<(), Refusal> {
    if !is_home_at(state, at) || known == Some(at) {
        return Ok(());
    }
    Err(not_started(format!(
        "this session host became the home of project {} as this was asked: ask again",
        at.project
    )))
}

fn refused(why: String) -> Refusal {
    Refusal {
        code: session::NOT_ALLOWED.into(),
        why,
        data: None,
    }
}

async fn off_the_runtime<T: Send + 'static>(
    does: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::task::spawn_blocking(does)
        .await
        .unwrap_or_else(|why| Err(format!("this session host could not do it: {why}")))
        .map_err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chats_number_is_named_by_a_window_or_its_relay_alone_and_near_the_last() {
        for scope in [Scope::LocalUi, Scope::RemoteLink] {
            may_name(Some(1007), 7, Some(scope), false).unwrap();
            may_name(Some(1008), 7, Some(scope), false).unwrap_err();
        }
        for scope in [Some(Scope::Terminal), Some(Scope::FleetMcp), None] {
            may_name(Some(8), 7, scope, false).unwrap_err();
            may_name(None, 7, scope, false).unwrap();
        }
    }

    /// What is late is said, and goes on.
    #[test]
    fn jobs_that_take_too_long_are_told_apart_from_those_that_were_over() {
        let (lets_on, waits) = std::sync::mpsc::channel::<()>();
        let (says, said) = std::sync::mpsc::channel::<()>();
        let quick: Job = Box::new(|| {});
        let slow: Job = Box::new(move || {
            let _ = waits.recv();
            let _ = says.send(());
        });
        assert!(all_within(vec![quick], Duration::from_secs(5)));
        assert!(all_within(Vec::new(), Duration::from_secs(5)));
        assert!(!all_within(vec![slow], Duration::from_millis(50)));
        lets_on.send(()).unwrap();
        said.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
