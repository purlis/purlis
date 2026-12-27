// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a window goes on showing a paired phone, relayed**: a chat's screen (#9918, ADR 0139 §2)
//! and its conversation (#10351, ADR 0135), by one mechanism.
//!
//! The host holds none of the values a window read, so it can mask nothing itself. It asks a window
//! that holds the chat's project ([`Hosting::fed_by_a_window`]), and hands on what that window sends,
//! masked. **It keeps at most what its phone's link has not taken yet** ([`Place`]), in memory.
//! Nothing of it is written or logged here.
//!
//! **A feed only shows.** It carries from the window to the phone, and nothing the other way: no
//! command here writes to a terminal.
//!
//! **A window where nothing moves asks whether the phone is still there**: it may not have been
//! told, where its link was behind. So **a window that has said nothing for [`SILENT_FOR`] feeds no
//! more**: the feed ends, and the phone is told so.
//!
//! It ends as the phone's link drops it ([`Watching`]): left, replaced by another, or gone with its
//! link. The window is told, and sends no more. A chat that ended, or a window that went, ends it
//! from the other side, and the phone is told that.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use purlis_client_protocol::{Followed, ScreenShown};
use purlis_session_protocol::session::{ProgramKind, Pushed};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::{Hosting, Subscriber};

/// How long a window may say nothing of what it feeds: three times as long as it is quiet where
/// nothing moves.
pub(crate) const SILENT_FOR: Duration = Duration::from_secs(15);

/// What a window feeds a phone's link.
pub(crate) trait Fed: Sized + Send + 'static {
    /// How long after the chat ended its window may still send its last words. None where the chat's
    /// end is told at once.
    const LAST_WORDS: Option<Duration>;

    /// What the phone is told where its window fell silent or went.
    fn no_window() -> Self;

    /// What the phone is told where the chat, or its run, is there no more.
    fn gone() -> Self;

    /// Whether nothing follows it.
    fn is_the_last(&self) -> bool;

    /// Whether it waits for what the link has not taken yet, and does not take its place.
    fn goes_behind(&self) -> bool;

    /// The word to the window that nobody is there any more for the feed `number`.
    fn ends(number: u64) -> Pushed;

    fn feeds(all: &mut PhoneFeeds) -> &mut Feeds<Self>;
}

/// What is heard as the link takes what waited, or as something else takes its place.
pub(super) type Taken = oneshot::Receiver<Infallible>;

struct Waits<T> {
    next: Option<(T, oneshot::Sender<Infallible>)>,
    /// What is told once `next` is taken.
    behind: Option<T>,
    /// Whether the last thing was said: nothing follows it.
    over: bool,
    /// Whether what waited was let go of, and nothing whole was put in its place yet.
    lacks: bool,
}

/// The one thing a phone's link has not taken yet, and what wakes the link.
pub(super) struct Place<T> {
    waits: Mutex<Waits<T>>,
    came: tokio::sync::Notify,
}

impl<T> Default for Place<T> {
    fn default() -> Self {
        Self {
            waits: Mutex::new(Waits {
                next: None,
                behind: None,
                over: false,
                lacks: false,
            }),
            came: tokio::sync::Notify::new(),
        }
    }
}

impl<T: Fed> Place<T> {
    fn waits(&self) -> std::sync::MutexGuard<'_, Waits<T>> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `shown` in place of what waits, or behind it where it is of that kind.
    pub(super) fn put(&self, shown: T) -> Taken {
        let (tell, taken) = oneshot::channel();
        {
            let mut waits = self.waits();
            if waits.over {
                return taken;
            }
            waits.over = shown.is_the_last();
            if shown.goes_behind() {
                waits.behind = Some(shown);
            } else {
                waits.next = Some((shown, tell));
                waits.lacks = false;
            }
        }
        self.came.notify_one();
        taken
    }

    /// `shown` where nothing waits, and else nothing: it would lose what waits.
    pub(super) fn put_next(&self, shown: T) -> Option<Taken> {
        if self.waits().next.is_some() {
            return None;
        }
        Some(self.put(shown))
    }

    /// Lets go of what waits where `is_let_go` says so, and lacks it until something whole is put.
    /// What is told behind it stays.
    pub(super) fn lets_go(&self, is_let_go: impl Fn(&T) -> bool) {
        let mut waits = self.waits();
        waits.lacks = true;
        waits.next.take_if(|(shown, _)| is_let_go(shown));
    }

    /// Whether what came before was let go of, so only something whole may be put.
    pub(super) fn lacks(&self) -> bool {
        self.waits().lacks
    }

    pub(super) fn take(&self) -> Option<T> {
        let mut waits = self.waits();
        match waits.next.take() {
            Some((shown, _)) => Some(shown),
            None => waits.behind.take(),
        }
    }
}

/// One feed.
pub(super) struct Feed<T> {
    /// The window's link that feeds it, and where that link is told.
    pub(super) link: u64,
    told: tokio::sync::mpsc::Sender<Pushed>,
    /// The id this host lists the chat by.
    program: String,
    pub(super) place: Arc<Place<T>>,
    /// When the window last said anything of it, was asked for it, or saw what it sent taken: until
    /// then it waits on this host.
    pub(super) heard: Instant,
    /// When the phone is told the chat is there no more, once it ended.
    ends_at: Option<Instant>,
}

/// Everything windows feed the phones of this host.
#[derive(Default)]
pub(crate) struct PhoneFeeds {
    pub(super) screens: Feeds<ScreenShown>,
    pub(super) follows: Feeds<Followed>,
}

impl PhoneFeeds {
    /// The window's link `link` ended: what it fed is fed no more.
    pub(super) fn link_gone(&mut self, link: u64) {
        self.screens.link_gone(link);
        self.follows.link_gone(link);
    }

    /// The program `program` ended, and its run with it.
    pub(super) fn program_ended(&mut self, program: &str) {
        self.screens.program_ended(program);
        self.follows.program_ended(program);
    }
}

/// Every feed of one kind, each by its number.
pub(crate) struct Feeds<T> {
    asked: u64,
    pub(super) fed: HashMap<u64, Feed<T>>,
    /// The place of each, for as long as its phone's link holds it: what waits in it outlives its
    /// feed.
    places: Vec<Weak<Place<T>>>,
}

impl<T> Default for Feeds<T> {
    fn default() -> Self {
        Self {
            asked: 0,
            fed: HashMap::new(),
            places: Vec::new(),
        }
    }
}

impl<T: Fed> Feeds<T> {
    /// The place of every feed whose phone's link is there still, one that is over too.
    pub(super) fn places(&self) -> impl Iterator<Item = Arc<Place<T>>> {
        self.places.iter().filter_map(Weak::upgrade)
    }

    fn link_gone(&mut self, link: u64) {
        self.fed.retain(|_, one| {
            if one.link == link {
                one.place.put(if one.ends_at.is_some() {
                    T::gone()
                } else {
                    T::no_window()
                });
            }
            one.link != link
        });
    }

    fn program_ended(&mut self, program: &str) {
        self.fed.retain(|number, one| {
            if one.program != program {
                return true;
            }
            if let Some(within) = T::LAST_WORDS {
                one.ends_at = Some(Instant::now() + within);
                // The link looks again by when it ends.
                one.place.came.notify_one();
                return true;
            }
            one.place.put(T::gone());
            let _ = one.told.try_send(T::ends(*number));
            false
        });
    }
}

/// **One phone's feed**, until it is dropped.
pub(crate) struct Watching<T: Fed> {
    hosting: Hosting,
    device: String,
    /// Its number, where a window feeds it.
    number: Option<u64>,
    place: Arc<Place<T>>,
}

impl<T: Fed> Watching<T> {
    /// Whether a window was asked for it.
    pub(crate) fn is_shown(&self) -> bool {
        self.number.is_some()
    }

    /// What the link has not taken yet, once there is something: none is told of twice.
    pub(crate) async fn next(&self) -> T {
        loop {
            // Still paired as it is taken: a phone removed is sent nothing more.
            if let Some(Some(shown)) = self
                .hosting
                .while_paired(&self.device, || self.place.take())
            {
                self.window_waits_no_more();
                return shown;
            }
            let came = self.place.came.notified();
            match self.speaks_by() {
                Some(by) => {
                    if tokio::time::timeout_at(by, came).await.is_err() {
                        self.ends_if_silent();
                    }
                }
                None => came.await,
            }
        }
    }

    /// The window waited on this link until now, so its silence is counted from here.
    fn window_waits_no_more(&self) {
        let Some(number) = self.number else { return };
        if let Some(one) = T::feeds(&mut self.hosting.state().phone_feeds)
            .fed
            .get_mut(&number)
        {
            one.heard = Instant::now();
        }
    }

    /// When the window that feeds it has to have said something by. None where none feeds it.
    fn speaks_by(&self) -> Option<Instant> {
        let number = self.number?;
        let mut state = self.hosting.state();
        let one = T::feeds(&mut state.phone_feeds).fed.get(&number)?;
        let silent = one.heard + SILENT_FOR;
        Some(one.ends_at.map_or(silent, |ends| ends.min(silent)))
    }

    /// Ends the feed where its chat is over, or its window has said nothing for [`SILENT_FOR`].
    fn ends_if_silent(&self) {
        let Some(number) = self.number else { return };
        let mut state = self.hosting.state();
        let fed = &mut T::feeds(&mut state.phone_feeds).fed;
        let Some(one) = fed.get(&number) else { return };
        let ended = one.ends_at.is_some_and(|ends| ends <= Instant::now());
        if !ended && one.heard.elapsed() < SILENT_FOR {
            return;
        }
        if let Some(one) = fed.remove(&number) {
            one.place
                .put(if ended { T::gone() } else { T::no_window() });
            // One that only fell behind stops at this, or as it sends the next.
            let _ = one.told.try_send(T::ends(number));
        }
    }
}

impl<T: Fed> Drop for Watching<T> {
    fn drop(&mut self) {
        let Some(number) = self.number else { return };
        let gone = T::feeds(&mut self.hosting.state().phone_feeds)
            .fed
            .remove(&number);
        if let Some(one) = gone {
            // A window whose queue is full hears it as it sends the next one, or asks.
            let _ = one.told.try_send(T::ends(number));
        }
    }
}

/// The chat a window is asked to feed a phone from: what the host's word to it names.
pub(super) struct Asked<'a> {
    pub(super) number: u64,
    pub(super) project: &'a str,
    pub(super) chat: u32,
}

/// What the phone is told where no window can be asked, by why not.
pub(super) struct Instead<T> {
    /// Only a chat is shown: a shell tab, a browser and any other program is the computer's alone.
    pub(super) no_chat: T,
    /// No window that knows how holds the chat's project.
    pub(super) no_window: T,
}

impl Hosting {
    /// **A window that holds the project of the chat `chat` feeds the phone `device`** from its run
    /// `run`, by the word `asks` makes: the newest link that `knows` how. Only the run the phone saw.
    /// Where none can, `instead` is the first thing the phone is told.
    pub(super) fn fed_by_a_window<T: Fed>(
        &self,
        device: &str,
        chat: &str,
        run: &str,
        instead: Instead<T>,
        knows: impl Fn(&Subscriber) -> bool,
        asks: impl Fn(&Asked<'_>) -> Pushed,
    ) -> Watching<T> {
        let place = Arc::new(Place::default());
        let asked = self
            .while_paired(device, || {
                self.ask_a_window(chat, run, instead, knows, asks, &place)
            })
            .unwrap_or_else(|| Err(T::gone()));
        let number = match asked {
            Ok(number) => Some(number),
            Err(shown) => {
                place.put(shown);
                None
            }
        };
        Watching {
            hosting: self.clone(),
            device: device.to_owned(),
            number,
            place,
        }
    }

    fn ask_a_window<T: Fed>(
        &self,
        chat: &str,
        run: &str,
        instead: Instead<T>,
        knows: impl Fn(&Subscriber) -> bool,
        asks: impl Fn(&Asked<'_>) -> Pushed,
        place: &Arc<Place<T>>,
    ) -> Result<u64, T> {
        let mut state = self.state();
        let state = &mut *state;
        let hosted = state
            .programs
            .get(chat)
            .filter(|hosted| !hosted.ended && hosted.run.as_deref() == Some(run))
            .ok_or_else(T::gone)?;
        if hosted.kind != ProgramKind::Harness {
            return Err(instead.no_chat);
        }
        let (at, number_of_chat) = (hosted.at.clone(), hosted.number);
        let windows: Vec<(u64, tokio::sync::mpsc::Sender<Pushed>)> = {
            let holders = state.projects.get(&at).map(|held| &held.links);
            // The newest subscription first, as a read is handed.
            state
                .subscribers
                .iter()
                .rev()
                .filter(|one| {
                    knows(one)
                        && !one.told.is_closed()
                        && holders.is_some_and(|links| links.contains_key(&one.link))
                })
                .map(|one| (one.link, one.told.clone()))
                .collect()
        };
        for (link, told) in windows {
            let feeds = T::feeds(&mut state.phone_feeds);
            feeds.asked += 1;
            let number = feeds.asked;
            let pushed = asks(&Asked {
                number,
                project: &at.project,
                chat: number_of_chat,
            });
            if told.try_send(pushed).is_ok() {
                feeds.places.retain(|one| one.strong_count() > 0);
                feeds.places.push(Arc::downgrade(place));
                feeds.fed.insert(
                    number,
                    Feed {
                        link,
                        told,
                        program: chat.to_owned(),
                        place: Arc::clone(place),
                        heard: Instant::now(),
                        ends_at: None,
                    },
                );
                return Ok(number);
            }
        }
        Err(instead.no_window)
    }
}
