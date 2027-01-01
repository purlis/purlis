// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's terminal screen, shown to the paired phone that watches it** (#9918, ADR 0139 §2),
//! on the window's side: only the window knows the vault values it read, so only it can mask them.
//!
//! The window opens a view of the chat's terminal, as a pane does, and draws it into an emulator
//! of its own. It takes that emulator's cells when the output pauses ([`QUIET_FOR`]) or has gone on
//! for [`AT_THE_LATEST`], masks them as a whole (`purlis_core::secrets::forphone::screen`), and
//! sends the rows only where they moved, at most once in [`BETWEEN_SCREENS`]. What the program
//! wrote never leaves here, and nor does a difference between two screens: each one sent is whole.
//!
//! **It only shows.** The view is read and never typed into: nothing here writes to the terminal,
//! resizes it, or hands on what the emulator would answer the program.
//!
//! **A row that cannot be masked for sure is hidden whole**, and a screen whose doubt has no rows to
//! be kept to is sent as none, in place of the one before it. A
//! value this process learns while a phone watches is masked at once, whatever the pace, and each
//! screen says how many it learned, so the phone lets go of the earlier lines it read before.
//!
//! **A terminal where nothing moves still asks whether it is watched** ([`ASKS_AGAIN`]): the word
//! that nobody watches any more can be lost where a link is behind. The host takes a window that
//! says nothing for longer as gone, so a watch that ends on this side says so ([`shows`]).
//!
//! Which chats: every one a phone may read (`forphone::may_read`), never a shell tab, in the run the
//! phone saw, asked again at each look. A resize ends the view and opens another, as a view is told
//! of none: a screen drawn for one width is never read at another.
//!
//! **Its history is a read** ([`history`]): the newest rows and the screen are masked together,
//! and only then cut into pages.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use purlis_core::engine::{AlacrittyEngine, Engine as _, Grid, Size};
use purlis_core::secrets::forphone::screen::{self, MOST_TEXT_BYTES, Screen};
use purlis_core::secrets::seen;
use purlis_session_protocol::phones::{
    PhoneCursor, PhonePage, PhoneRead, PhoneScreen, WatchForAPhone,
};

use crate::host::{Sink, Watching, Whole};
use crate::planes::Held;

/// How long the output has paused when a screen is taken: a redraw is most likely whole then.
const QUIET_FOR: Duration = Duration::from_millis(100);

/// How long output that never pauses goes on before a screen is taken all the same.
const AT_THE_LATEST: Duration = Duration::from_millis(500);

/// The least time between two screens sent: at most two a second.
const BETWEEN_SCREENS: Duration = Duration::from_millis(500);

/// How many times as long as a screen took to mask the next one waits at least: so a program that
/// goes on writing over a screen that is slow to mask takes a fifth of one processor at most.
const RESTS_FOR: u32 = 4;

/// The most time one screen is masked in: one that takes longer is opened on the computer.
const MASKED_WITHIN: Duration = Duration::from_secs(5);

/// How often the chat, its run and its size are looked at again while nothing is written.
const LOOKS_AGAIN: Duration = Duration::from_millis(250);

/// How long nothing is sent before the host is asked whether the phone still watches.
const ASKS_AGAIN: Duration = Duration::from_secs(5);

/// How many times a screen or a page of history is masked before it is not shown: each time but
/// the first because this process learned a value meanwhile.
const MASKED_AT_MOST: usize = 5;

/// How long a view's snapshot takes to come whole before the phone is told to open the screen on
/// the computer.
const WHOLE_WITHIN: Duration = Duration::from_secs(5);

/// How many rows of history are read above what is shown: a line the terminal wrapped that goes on
/// into the first row shown is masked from its start.
const ROWS_ABOVE: usize = 50;

/// The most rows of history a phone reads, the newest, and how many of them are a page.
const MOST_HISTORY: usize = 200;
const PAGE: usize = 50;

/// The terminal of a chat a phone watches, or reads the history of.
pub(crate) trait Terminal {
    /// Why nothing of it is shown now: none where it may be. Final, but for a chat from before what the
    /// masks know, which the person may let phones be shown while one watches.
    fn why_not(&self) -> Option<PhoneScreen>;
    /// The size it was last given.
    fn size(&self) -> Size;
    /// Opens a view of it, with at most `history` rows above the screen.
    fn opens(&self, sink: Sink, history: u32, whole: Whole) -> Result<Watching, String>;
    /// Closes the view `view`.
    fn closes(&self, view: u32);
}

/// The terminal of the chat `chat` of a project, as the phone saw it. The project is let go of
/// between looks, so a watch never keeps one open.
pub(crate) struct OfAChat<'a> {
    pub held: Weak<Held>,
    pub chat: u32,
    pub program: &'a str,
    pub run: &'a str,
}

impl Terminal for OfAChat<'_> {
    fn why_not(&self) -> Option<PhoneScreen> {
        let Some(held) = self.held.upgrade() else {
            return Some(PhoneScreen::Gone {});
        };
        if !held.is_the_chat_a_phone_saw(self.chat, self.program) {
            return Some(PhoneScreen::Gone {});
        }
        match crate::phonereads::not_read(held.chats(), self.chat, self.run) {
            Some(PhoneRead::Gone {}) => Some(PhoneScreen::Gone {}),
            Some(PhoneRead::OpenOnYourComputer { from_before, waits }) => {
                Some(PhoneScreen::OpenOnYourComputer { from_before, waits })
            }
            Some(_) => Some(PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false,
            }),
            // A screen holds what was drawn before purlis started too.
            None => crate::phonereads::held_back(held.chats(), self.chat).map(|from_before| {
                PhoneScreen::OpenOnYourComputer {
                    from_before,
                    waits: false,
                }
            }),
        }
    }

    fn size(&self) -> Size {
        self.held.upgrade().map_or(
            Size {
                columns: 80,
                rows: 24,
            },
            |held| held.chats().last_size(self.chat),
        )
    }

    fn opens(&self, sink: Sink, history: u32, whole: Whole) -> Result<Watching, String> {
        let held = self.held.upgrade().ok_or("the project is let go of")?;
        held.chats()
            .sessions()
            .watch_whole(self.chat, sink, history, whole)
    }

    fn closes(&self, view: u32) {
        if let Some(held) = self.held.upgrade() {
            // A chat that ended closed its views itself.
            let _ = held.chats().sessions().unwatch(self.chat, view);
        }
    }
}

/// What a view draws, and what wakes whoever looks at it.
#[derive(Default)]
struct Drawn {
    /// Which view draws: what an earlier one still writes is left out.
    view: u64,
    /// The emulator, once its size is known, and what came before it was.
    engine: Option<AlacrittyEngine>,
    early: Vec<u8>,
    /// Whether the view's snapshot has all come.
    whole: bool,
    /// When the first bytes no look has taken came, and the last ones.
    moved: Option<(Instant, Instant)>,
    /// This process learned a value since the last look.
    learned: bool,
    /// How many it has learned since the watch began, whichever view drew then.
    times_learned: u64,
    stopped: bool,
}

/// Draws `bytes` into `engine`. What it would answer the program is let go of: the program is
/// answered by its own terminal, and nobody reads the answers of this one.
fn draws(engine: &mut AlacrittyEngine, bytes: &[u8]) {
    engine.advance(bytes);
    drop(engine.take_replies());
}

impl Drawn {
    fn takes(&mut self, bytes: &[u8]) {
        match &mut self.engine {
            Some(engine) => draws(engine, bytes),
            None => self.early.extend_from_slice(bytes),
        }
        let now = Instant::now();
        let first = self.moved.map_or(now, |(first, _)| first);
        self.moved = Some((first, now));
    }

    /// When the screen is looked at, where it is `now` and it is looked at no sooner than
    /// `not_before`: none while there is nothing new in it.
    fn due(&self, now: Instant, not_before: Option<Instant>) -> Option<Instant> {
        if !self.whole || self.engine.is_none() {
            return None;
        }
        // What a value learned may hide is not waited for to stop moving.
        if self.learned {
            return Some(not_before.map_or(now, |not_before| now.max(not_before)));
        }
        let (first, last) = self.moved?;
        let due = (last + QUIET_FOR).min(first + AT_THE_LATEST);
        Some(not_before.map_or(due, |not_before| due.max(not_before)))
    }

    /// The cells as they are now, with `history` rows above them, and how many values this process
    /// had learned by then.
    fn grid(&mut self, history: usize) -> Option<(Grid, u64)> {
        let engine = self.engine.as_mut()?;
        let grid = engine.grid_within(history);
        // An update whose time was up is drawn only now, and may ask something too.
        drop(engine.take_replies());
        self.learned = false;
        // An update the program has not ended is not in them: they are looked at again.
        self.moved = engine
            .open_update()
            .map(|_| (Instant::now(), Instant::now()));
        Some((grid, self.times_learned))
    }
}

/// What a wait for the next look came to.
enum Woke {
    Stopped,
    /// Nothing new: the chat, its run and its size are looked at again.
    Nothing,
    /// The cells, and how many values this process had learned as they were taken.
    Grid(Grid, u64),
}

/// **One watch, or one read, at work**: stopped from any thread.
#[derive(Default)]
pub(crate) struct Following {
    drawn: Mutex<Drawn>,
    woken: Condvar,
}

impl Following {
    fn drawn(&self) -> MutexGuard<'_, Drawn> {
        self.drawn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn learned(&self) {
        {
            let mut drawn = self.drawn();
            drawn.learned = true;
            drawn.times_learned += 1;
        }
        self.woken.notify_all();
    }

    /// Opens a view of `terminal`, in place of the one before.
    fn opens(self: &Arc<Self>, terminal: &dyn Terminal, history: usize) -> Option<View> {
        let sized = terminal.size();
        let number = {
            let mut drawn = self.drawn();
            *drawn = Drawn {
                view: drawn.view + 1,
                stopped: drawn.stopped,
                times_learned: drawn.times_learned,
                ..Drawn::default()
            };
            drawn.view
        };
        let on_this_view = |then: fn(&mut Drawn, &[u8])| {
            let following = Arc::clone(self);
            move |bytes: &[u8]| {
                let mut drawn = following.drawn();
                if drawn.view == number {
                    then(&mut drawn, bytes);
                    drop(drawn);
                    following.woken.notify_all();
                }
            }
        };
        let takes = on_this_view(Drawn::takes);
        let whole = on_this_view(|drawn, _| {
            drawn.whole = true;
            // A blank terminal is a screen too.
            let now = Instant::now();
            drawn.moved.get_or_insert((now, now));
        });
        let watching = terminal
            .opens(
                Box::new(move |bytes: Vec<u8>| takes(&bytes)),
                u32::try_from(history).unwrap_or(u32::MAX),
                Box::new(move || whole(&[])),
            )
            .ok()?;
        let mut drawn = self.drawn();
        let mut engine = AlacrittyEngine::new(watching.size, history);
        draws(&mut engine, &std::mem::take(&mut drawn.early));
        drawn.engine = Some(engine);
        Some(View {
            view: watching.view,
            sized,
            opened: Instant::now(),
        })
    }

    /// Waits until there is something new to look at, no sooner than `not_before`, and takes it with
    /// `history` rows above it.
    fn waits(&self, not_before: Option<Instant>, history: usize) -> Woke {
        let until = Instant::now() + LOOKS_AGAIN;
        let mut drawn = self.drawn();
        loop {
            if drawn.stopped {
                return Woke::Stopped;
            }
            let now = Instant::now();
            let due = drawn.due(now, not_before);
            if due.is_some_and(|due| due <= now) {
                return drawn
                    .grid(history)
                    .map_or(Woke::Nothing, |(grid, learned)| Woke::Grid(grid, learned));
            }
            if now >= until {
                return Woke::Nothing;
            }
            let wait = due.map_or(until, |due| due.min(until)) - now;
            drawn = self
                .woken
                .wait_timeout(drawn, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Waits until the chat is looked at again, and says whether the watch was stopped meanwhile.
    fn rests(&self) -> bool {
        self.woken
            .wait_timeout_while(self.drawn(), LOOKS_AGAIN, |drawn| !drawn.stopped)
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .stopped
    }

    fn is_whole(&self) -> bool {
        self.drawn().whole
    }
}

/// A view that is open: its number, and the size the terminal had as it was opened.
struct View {
    view: u32,
    sized: Size,
    opened: Instant,
}

/// A view of `terminal`, closed as this is dropped, however its watch ends.
struct Open<'a> {
    terminal: &'a dyn Terminal,
    view: View,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.terminal.closes(self.view.view);
    }
}

/// What the host made of a screen it was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Took {
    /// It has it, and the phone still watches.
    Watched,
    /// Nobody watches any more.
    NotWatched,
    /// It did not answer, or could not take it.
    Failed,
}

/// **Runs one watch, `show`, and says so where it breaks off**: a panic in it, or a screen the host
/// did not take, ends it, and the host is told in one more word that the screen is on the computer.
/// A shipped build ends the process on a panic (`purlis_core::panicend`), and the host then sees
/// the window's link go.
pub(crate) fn shows(
    send: &mut dyn FnMut(PhoneScreen) -> Took,
    show: impl FnOnce(&mut dyn FnMut(PhoneScreen) -> bool),
) {
    let mut failed = false;
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        show(&mut |screen| {
            let took = send(screen);
            failed = took == Took::Failed;
            took == Took::Watched
        });
    }));
    if failed || ended.is_err() {
        send(PhoneScreen::OpenOnYourComputer {
            from_before: false,
            waits: false,
        });
    }
}

/// What `masks` made, once this process learned no value as it did: made again where it learned
/// one, which the masks may have looked past, and none after [`MASKED_AT_MOST`] times.
fn settled<T>(mut masks: impl FnMut() -> T) -> Option<T> {
    (0..MASKED_AT_MOST).find_map(|_| {
        let knew = seen::generation();
        let made = masks();
        (seen::generation() == knew).then_some(made)
    })
}

/// **Shows `terminal` to the phone that watches it, until it is stopped**, or `send` says nobody
/// watches: each screen whole and masked, and only where it moved.
pub(crate) fn follow(
    terminal: &dyn Terminal,
    following: &Arc<Following>,
    send: &mut dyn FnMut(PhoneScreen) -> bool,
) {
    follow_masked_by(terminal, following, send, &mut masked);
}

/// [`follow`], each screen masked by `mask`.
fn follow_masked_by(
    terminal: &dyn Terminal,
    following: &Arc<Following>,
    send: &mut dyn FnMut(PhoneScreen) -> bool,
    mask: &mut dyn FnMut(Grid, u64) -> PhoneScreen,
) {
    let told: seen::Remembered = {
        let following = Arc::downgrade(following);
        Arc::new(move || {
            if let Some(following) = following.upgrade() {
                following.learned();
            }
        })
    };
    seen::when_remembered(&told);
    let mut view: Option<Open<'_>> = None;
    let mut shown: Option<PhoneScreen> = None;
    let mut not_before: Option<Instant> = None;
    let mut asked = Instant::now();
    loop {
        let why_not = terminal.why_not();
        let may_come = matches!(
            why_not,
            Some(
                PhoneScreen::OpenOnYourComputer {
                    from_before: true,
                    ..
                } | PhoneScreen::OpenOnYourComputer { waits: true, .. }
            )
        );
        if let Some(why) = why_not {
            if shown.as_ref() != Some(&why) {
                if !send(why.clone()) {
                    break;
                }
                asked = Instant::now();
                shown = Some(why);
            }
            if !may_come {
                break;
            }
        }
        if asked.elapsed() >= ASKS_AGAIN {
            if !send(PhoneScreen::Unchanged {}) {
                break;
            }
            asked = Instant::now();
        }
        // The home may be heard, or the person let phones be shown the chat, at any moment: the watch goes on.
        if may_come {
            drop(view.take());
            if following.rests() {
                break;
            }
            continue;
        }
        // A view is told of no resize: another is opened, drawn for the size it has now.
        if view
            .as_ref()
            .is_none_or(|open| open.view.sized != terminal.size())
        {
            drop(view.take());
            view = following
                .opens(terminal, ROWS_ABOVE)
                .map(|view| Open { terminal, view });
        }
        let Some(Open { view: open, .. }) = &view else {
            send(PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false,
            });
            break;
        };
        let screen = match following.waits(not_before, ROWS_ABOVE) {
            Woke::Stopped => break,
            // Drawn for a size it no longer has, or a chat no longer the one it was.
            Woke::Grid(..) if open.sized != terminal.size() || terminal.why_not().is_some() => {
                continue;
            }
            Woke::Grid(grid, learned) => {
                let began = Instant::now();
                let screen = settled(|| mask(grid.clone(), learned)).unwrap_or(
                    PhoneScreen::OpenOnYourComputer {
                        from_before: false,
                        waits: false,
                    },
                );
                not_before = Some(Instant::now() + began.elapsed() * RESTS_FOR);
                screen
            }
            Woke::Nothing if !following.is_whole() && open.opened.elapsed() > WHOLE_WITHIN => {
                PhoneScreen::OpenOnYourComputer {
                    from_before: false,
                    waits: false,
                }
            }
            Woke::Nothing => continue,
        };
        if shown.as_ref() == Some(&screen) {
            continue;
        }
        if !send(screen.clone()) {
            break;
        }
        asked = Instant::now();
        not_before = not_before.max(Some(asked + BETWEEN_SCREENS));
        shown = Some(screen);
    }
}

/// `grid`'s screen as a phone is shown it, once this process had learned `learned` values. The rows
/// above it are masked with it only where one wraps into it, or where a private key goes on from
/// them into it, whose rows on the screen are then hidden: what else scrolled off is not on the
/// screen, and hides nothing of it.
fn masked(mut grid: Grid, learned: u64) -> PhoneScreen {
    let above = if screen::goes_on_with_a_key(&grid) {
        grid.history
    } else {
        grid.rows[..grid.history]
            .iter()
            .rev()
            .take_while(|row| row.wraps)
            .count()
    };
    grid.rows.drain(..grid.history - above);
    grid.history = above;
    match screen::masked_by(&grid, Instant::now() + MASKED_WITHIN) {
        Screen::Shown(shown) => PhoneScreen::Shown {
            rows: shown.rows,
            columns: shown.columns,
            cursor: shown
                .cursor
                .map(|(row, column)| PhoneCursor { row, column }),
            learned,
        },
        Screen::Withheld => PhoneScreen::OpenOnYourComputer {
            from_before: false,
            waits: false,
        },
        Screen::TooLarge => PhoneScreen::TooLarge {},
    }
}

/// **The page `page` of `terminal`'s history**, masked together with the screen: none where it
/// cannot be shown to a phone, or is not masked by `until`. Whether it may be read at all is the
/// caller's to have asked.
pub(crate) fn history(
    terminal: &dyn Terminal,
    page: Option<PhonePage>,
    until: Instant,
) -> Option<PhoneRead> {
    history_masked_by(terminal, page, &mut |grid| screen::masked_by(grid, until))
}

/// [`history`], masked by `mask`: again where this process learned a value meanwhile, which the
/// masks may have looked past.
fn history_masked_by(
    terminal: &dyn Terminal,
    page: Option<PhonePage>,
    mask: &mut dyn FnMut(&Grid) -> Screen,
) -> Option<PhoneRead> {
    let newer = match page {
        None => 0,
        Some(PhonePage::Before(newer)) => usize::try_from(newer).unwrap_or(usize::MAX),
        // Only back from the screen.
        Some(PhonePage::After(_)) => return None,
    };
    let rows = MOST_HISTORY + ROWS_ABOVE;
    let following = Arc::new(Following::default());
    let view = following.opens(terminal, rows)?;
    let grid = loop {
        match following.waits(None, rows) {
            Woke::Grid(grid, _) => break Some(grid),
            Woke::Nothing if view.opened.elapsed() <= WHOLE_WITHIN => {}
            Woke::Nothing | Woke::Stopped => break None,
        }
    };
    terminal.closes(view.view);
    let grid = grid?;
    match settled(|| mask(&grid))? {
        Screen::Shown(shown) => Some(page_of(shown.history, newer)),
        Screen::Withheld => None,
        Screen::TooLarge => Some(PhoneRead::TooLarge {}),
    }
}

/// The page of the newest [`MOST_HISTORY`] of `rows`, masked already, that has `newer` of them
/// below it.
fn page_of(mut rows: Vec<String>, newer: usize) -> PhoneRead {
    rows.drain(..rows.len().saturating_sub(MOST_HISTORY));
    let count = rows.len();
    rows.truncate(count.saturating_sub(newer));
    let rows = rows.split_off(rows.len().saturating_sub(PAGE));
    if rows.iter().map(|row| row.len() + 1).sum::<usize>() > MOST_TEXT_BYTES {
        return PhoneRead::TooLarge {};
    }
    let upto = newer.saturating_add(rows.len());
    PhoneRead::History {
        earlier: (upto < count).then_some(upto as u64),
        rows,
    }
}

/// What is at work for a phone, and is stopped from any thread.
pub(crate) trait Stops {
    fn stop(&self);
}

impl Stops for Following {
    /// Nobody watches any more.
    fn stop(&self) {
        self.drawn().stopped = true;
        self.woken.notify_all();
    }
}

/// **What a link's host has this window show phones**, the screens they watch or the conversations
/// they follow (`phonefollows`), each by its number. All end with the link.
pub(crate) struct AtWork<F: Stops>(HashMap<u64, Arc<F>>);

impl<F: Stops> Default for AtWork<F> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<F: Stops + Default> AtWork<F> {
    /// The one numbered `number` begins.
    pub(crate) fn adds(&mut self, number: u64) -> Arc<F> {
        // One whose work is over is let go of, whether or not its host said so.
        self.0
            .retain(|_, following| Arc::strong_count(following) > 1);
        let following = Arc::new(F::default());
        self.0.insert(number, Arc::clone(&following));
        following
    }
}

impl<F: Stops> AtWork<F> {
    /// Nobody is there for `number` any more.
    pub(crate) fn ends(&mut self, number: u64) {
        if let Some(following) = self.0.remove(&number) {
            following.stop();
        }
    }
}

impl AtWork<Following> {
    /// The watch `watch` begins.
    pub(crate) fn begins(&mut self, watch: &WatchForAPhone) -> Arc<Following> {
        self.adds(watch.watch)
    }
}

impl<F: Stops> Drop for AtWork<F> {
    fn drop(&mut self) {
        for following in self.0.values() {
            following.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// A terminal a test writes to, that keeps what it wrote for the next view of it.
    #[derive(Default)]
    struct Fake(Mutex<Wrote>);

    #[derive(Default)]
    struct Wrote {
        bytes: Vec<u8>,
        size: Option<Size>,
        views: Vec<(u32, Sink)>,
        opened: u32,
        /// Whether a view's snapshot never comes whole.
        never_whole: bool,
        why_not: Option<PhoneScreen>,
    }

    impl Fake {
        fn wrote(&self) -> MutexGuard<'_, Wrote> {
            self.0.lock().unwrap()
        }

        fn writes(&self, bytes: &str) {
            let mut wrote = self.wrote();
            wrote.bytes.extend_from_slice(bytes.as_bytes());
            for (_, sink) in &mut wrote.views {
                sink(bytes.as_bytes().to_vec());
            }
        }
    }

    impl Terminal for Fake {
        fn why_not(&self) -> Option<PhoneScreen> {
            self.wrote().why_not.clone()
        }

        fn size(&self) -> Size {
            self.wrote().size.unwrap_or(Size {
                columns: 40,
                rows: 4,
            })
        }

        fn opens(&self, mut sink: Sink, _: u32, whole: Whole) -> Result<Watching, String> {
            let size = self.size();
            let mut wrote = self.wrote();
            sink(wrote.bytes.clone());
            if !wrote.never_whole {
                whole();
            }
            wrote.opened += 1;
            let view = wrote.opened;
            wrote.views.push((view, sink));
            Ok(Watching {
                view,
                size,
                older: 0,
            })
        }

        fn closes(&self, view: u32) {
            self.wrote().views.retain(|(one, _)| *one != view);
        }
    }

    /// A phone that watches a [`Fake`], until it is dropped.
    struct Phone {
        terminal: Arc<Fake>,
        following: Arc<Following>,
        /// Whether the host says it still watches, where it is asked.
        watched: Arc<AtomicBool>,
        /// The most values a screen said were learned. It is taken off each screen in
        /// [`Self::sent`], and one that moved nothing else is left out there: a value another test
        /// learns brings one to every phone.
        learned: Arc<AtomicU64>,
        sent: mpsc::Receiver<(Instant, PhoneScreen)>,
        watching: Option<std::thread::JoinHandle<()>>,
    }

    impl Phone {
        fn watches(terminal: Fake) -> Self {
            let terminal = Arc::new(terminal);
            let following = Arc::new(Following::default());
            let watched = Arc::new(AtomicBool::new(true));
            let learned = Arc::new(AtomicU64::new(0));
            let (send, sent) = mpsc::channel();
            let watching = {
                let (terminal, following) = (Arc::clone(&terminal), Arc::clone(&following));
                let (watched, times) = (Arc::clone(&watched), Arc::clone(&learned));
                let mut before = None;
                std::thread::spawn(move || {
                    follow(&*terminal, &following, &mut |mut screen| {
                        if screen == (PhoneScreen::Unchanged {}) {
                            return watched.load(Ordering::SeqCst);
                        }
                        if let PhoneScreen::Shown { learned, .. } = &mut screen {
                            times.fetch_max(std::mem::take(learned), Ordering::SeqCst);
                        }
                        if before.as_ref() == Some(&screen) {
                            return true;
                        }
                        before = Some(screen.clone());
                        send.send((Instant::now(), screen)).is_ok()
                    });
                })
            };
            Self {
                terminal,
                following,
                watched,
                learned,
                sent,
                watching: Some(watching),
            }
        }

        fn next(&self) -> PhoneScreen {
            self.sent.recv_timeout(PATIENCE).expect("a screen").1
        }

        /// The rows of the next screen, those that are not blank.
        fn rows(&self) -> Vec<String> {
            match self.next() {
                PhoneScreen::Shown { rows, .. } => {
                    rows.into_iter().filter(|row| !row.is_empty()).collect()
                }
                other => panic!("not shown: {other:?}"),
            }
        }

        fn ended(&mut self) {
            self.watching.take().unwrap().join().unwrap();
        }
    }

    impl Drop for Phone {
        fn drop(&mut self) {
            self.following.stop();
            if let Some(watching) = self.watching.take() {
                let _ = watching.join();
            }
        }
    }

    /// A made-up value with no shape of its own. What this process remembers is every test's, so
    /// no eight bytes of one test's value stand in another's.
    fn a_value(of: &str) -> String {
        let back: String = of.chars().rev().collect();
        format!("{of}7{back}q{of}")
    }

    #[test]
    fn a_screen_is_sent_whole_and_again_only_where_it_moved() {
        let terminal = Fake::default();
        terminal.writes("one\r\n");
        let phone = Phone::watches(terminal);
        assert_eq!(phone.rows(), ["one"]);

        // A colour set and a character written over itself move nothing.
        phone.terminal.writes("\x1b[31m\x1b[1;1Ho\x1b[2;1H");
        assert!(
            phone
                .sent
                .recv_timeout(Duration::from_millis(1200))
                .is_err()
        );
        phone.terminal.writes("two");

        assert_eq!(phone.rows(), ["one", "two"]);
    }

    #[test]
    fn output_that_never_pauses_is_shown_at_most_twice_a_second() {
        let phone = Phone::watches(Fake::default());
        phone.next();

        let began = Instant::now();
        let mut line = 0;
        while began.elapsed() < Duration::from_millis(2600) {
            line += 1;
            phone.terminal.writes(&format!("line {line}\r\n"));
            std::thread::sleep(Duration::from_millis(20));
        }

        let times: Vec<Instant> = phone.sent.try_iter().map(|(at, _)| at).collect();
        assert!(times.len() >= 2, "it was shown while it wrote: {times:?}");
        at_most_twice_a_second(&times);
    }

    fn at_most_twice_a_second(times: &[Instant]) {
        for two in times.windows(2) {
            // The time is noted just after the look it is measured from.
            assert!(two[1] - two[0] > Duration::from_millis(450), "{times:?}");
        }
    }

    /// Each pause is long enough for a look, so only the least time between two screens holds
    /// them apart.
    #[test]
    fn output_in_bursts_is_shown_at_most_twice_a_second() {
        let pause = Duration::from_millis(160);
        assert!(QUIET_FOR < pause && pause < BETWEEN_SCREENS);
        let phone = Phone::watches(Fake::default());
        phone.next();

        for line in 0..16 {
            phone.terminal.writes(&format!("line {line}\r\n"));
            std::thread::sleep(pause);
        }

        let times: Vec<Instant> = phone.sent.try_iter().map(|(at, _)| at).collect();
        assert!(times.len() >= 2, "it was shown while it wrote: {times:?}");
        at_most_twice_a_second(&times);
    }

    #[test]
    fn a_screen_that_is_slow_to_mask_is_looked_at_less_often() {
        let took = Duration::from_millis(300);
        let terminal = Arc::new(Fake::default());
        let following = Arc::new(Following::default());
        let looked = Arc::new(Mutex::new(Vec::new()));
        let watching = {
            let (terminal, following) = (Arc::clone(&terminal), Arc::clone(&following));
            let looked = Arc::clone(&looked);
            std::thread::spawn(move || {
                follow_masked_by(&*terminal, &following, &mut |_| true, &mut |grid, _| {
                    // A screen is masked again at once where another test learns a value as it is.
                    let knew = seen::generation();
                    looked.lock().unwrap().push((Instant::now(), knew));
                    std::thread::sleep(took);
                    masked(grid, 0)
                });
            })
        };

        // Each write is seen by a look of its own, and none of them moves the screen.
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(5) {
            terminal.writes("\ra line");
            std::thread::sleep(Duration::from_millis(150));
        }
        following.stop();
        watching.join().unwrap();

        let looked = looked.lock().unwrap();
        let pairs: Vec<_> = looked
            .windows(2)
            .filter(|two| two[0].1 == two[1].1)
            .collect();
        assert!(
            !pairs.is_empty(),
            "it was looked at as it wrote: {looked:?}"
        );
        for two in pairs {
            assert!(two[1].0 - two[0].0 >= took * RESTS_FOR, "{looked:?}");
        }
    }

    #[test]
    fn a_screen_is_looked_at_no_sooner_for_a_value_learned_than_for_what_is_written() {
        let size = Size {
            columns: 80,
            rows: 24,
        };
        let now = Instant::now();
        let drawn = |learned| Drawn {
            engine: Some(AlacrittyEngine::new(size, 0)),
            whole: true,
            moved: Some((now, now)),
            learned,
            ..Drawn::default()
        };
        let later = now + Duration::from_secs(60);
        assert_eq!(drawn(false).due(now, Some(later)), Some(later));
        assert_eq!(drawn(true).due(now, Some(later)), Some(later));
        // With nothing to wait for, one is masked without waiting for the screen to be still.
        assert_eq!(drawn(true).due(now, None), Some(now));
        assert_eq!(drawn(false).due(now, None), Some(now + QUIET_FOR));
    }

    #[test]
    fn a_history_not_masked_by_its_time_is_not_shown() {
        let read = |until| history(&after_rows(10, "last"), None, until);
        assert_eq!(read(Instant::now()), None);
        assert!(read(Instant::now() + Duration::from_secs(600)).is_some());
    }

    #[test]
    fn a_row_in_doubt_is_hidden_and_the_rows_around_it_are_shown() {
        let value = a_value("withheld");
        seen::remember(&value);
        let phone = Phone::watches(Fake::default());
        phone.next();
        phone.terminal.writes("a line\r\n");
        assert_eq!(phone.rows(), ["a line"]);

        // Part of the value, as a redraw cut short leaves it: no whole value to mask.
        let part = &value[..12];
        phone.terminal.writes(part);

        assert_eq!(phone.rows(), ["a line", "***"]);
        // And once it is gone, its row is shown again.
        phone.terminal.writes("\r\x1b[K");
        assert_eq!(phone.rows(), ["a line"]);
    }

    #[test]
    fn a_value_learned_while_watched_is_masked_at_once() {
        let value = a_value("learned");
        let terminal = Fake::default();
        terminal.writes(&format!("token {value}"));
        let phone = Phone::watches(terminal);
        // Nobody knew it for a secret yet: that is what the next screen has to undo.
        assert_eq!(phone.rows(), [format!("token {value}")]);

        seen::remember(&value);

        // Nothing more was written.
        assert_eq!(phone.rows(), ["token ***"]);
    }

    /// The masks had looked, and the screen was not sent yet.
    #[test]
    fn a_value_learned_as_a_screen_is_masked_is_never_sent() {
        let value = a_value("between");
        let terminal = Fake::default();
        terminal.writes(&format!("token {value}"));
        let (mut looked, mut sent) = (0, None);

        follow_masked_by(
            &terminal,
            &Arc::new(Following::default()),
            &mut |screen| {
                if screen == (PhoneScreen::Unchanged {}) {
                    return true;
                }
                sent = Some(screen);
                false
            },
            &mut |grid, learned| {
                looked += 1;
                let screen = masked(grid, learned);
                if looked == 1 {
                    let PhoneScreen::Shown { rows, .. } = &screen else {
                        panic!("not shown: {screen:?}");
                    };
                    assert_eq!(rows[0], format!("token {value}"));
                    seen::remember(&value);
                }
                screen
            },
        );

        let Some(PhoneScreen::Shown { rows, .. }) = sent else {
            panic!("not shown: {sent:?}");
        };
        assert_eq!(rows[0], "token ***");
        assert!(terminal.wrote().views.is_empty(), "its view is closed");
    }

    #[test]
    fn nothing_is_shown_while_values_keep_being_learned() {
        let terminal = Fake::default();
        terminal.writes("a line");
        let (mut looked, mut sent) = (0, None);
        follow_masked_by(
            &terminal,
            &Arc::new(Following::default()),
            &mut |screen| {
                sent = Some(screen);
                false
            },
            &mut |grid, learned| {
                looked += 1;
                seen::remember(&a_value(&format!("keeps{looked}")));
                masked(grid, learned)
            },
        );
        assert_eq!(
            sent,
            Some(PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false
            })
        );
        assert_eq!(looked, MASKED_AT_MOST);
    }

    /// Every screen a watch sent, where the host answers each with `took`.
    fn sent_by(
        took: Took,
        show: impl FnOnce(&mut dyn FnMut(PhoneScreen) -> bool),
    ) -> Vec<PhoneScreen> {
        let mut sent = Vec::new();
        shows(
            &mut |screen| {
                sent.push(screen);
                took
            },
            show,
        );
        sent
    }

    #[test]
    fn a_watch_that_breaks_off_says_so_to_the_host() {
        let terminal = Fake::default();
        let following = Arc::new(Following::default());
        // The host did not take a screen: it is sent no other, and one last word.
        let sent = sent_by(Took::Failed, |send| follow(&terminal, &following, send));
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(matches!(sent[0], PhoneScreen::Shown { .. }));
        assert_eq!(
            sent[1],
            PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        );

        let sent = sent_by(Took::Watched, |send| {
            follow_masked_by(
                &terminal,
                &Arc::new(Following::default()),
                send,
                &mut |_, _| panic!("made up by a test"),
            );
        });
        assert_eq!(
            sent,
            [PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false
            }]
        );
        assert!(terminal.wrote().views.is_empty(), "no view is left open");
    }

    #[test]
    fn a_watch_nobody_watches_any_more_ends_with_no_other_word() {
        let terminal = Fake::default();
        let following = Arc::new(Following::default());
        let sent = sent_by(Took::NotWatched, |send| follow(&terminal, &following, send));
        assert_eq!(sent.len(), 1, "{sent:?}");
    }

    /// The earlier lines a phone read before then were masked without it.
    #[test]
    fn a_screen_says_that_a_value_was_learned_even_where_none_of_it_is_on_the_screen() {
        let terminal = Fake::default();
        terminal.writes("a line");
        let phone = Phone::watches(terminal);
        assert_eq!(phone.rows(), ["a line"]);
        let before = phone.learned.load(Ordering::SeqCst);

        seen::remember(&a_value("elsewhere"));

        let began = Instant::now();
        while phone.learned.load(Ordering::SeqCst) <= before && began.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(phone.learned.load(Ordering::SeqCst) > before);
        assert!(
            phone.sent.try_recv().is_err(),
            "nothing on the screen moved"
        );
    }

    /// A key of 27 lines on a screen of 24, once its last lines are written and before they are.
    #[test]
    fn a_key_whose_first_line_scrolled_off_has_its_rows_hidden() {
        let begin = ["-----BEGIN RSA ", "PRIVATE KEY-----\r\n"].concat();
        let end = begin.replace("BEGIN", "END");
        let body = format!("{}\r\n", "MIIEpAIBAAKCAQEA".repeat(4)).repeat(25);
        for written in [format!("{begin}{body}"), format!("{begin}{body}{end}$ ")] {
            let mut engine = AlacrittyEngine::new(
                Size {
                    columns: 80,
                    rows: 24,
                },
                ROWS_ABOVE,
            );
            engine.advance(written.as_bytes());
            assert!(
                engine
                    .screen()
                    .lines
                    .iter()
                    .all(|row| !row.contains("BEGIN")),
                "its first line scrolled off"
            );
            let PhoneScreen::Shown { rows, .. } = masked(engine.grid_within(ROWS_ABOVE), 0) else {
                panic!("the screen is shown");
            };
            assert!(
                rows.iter()
                    .all(|row| row.is_empty() || row == "***" || row == "$"),
                "every row of the key is hidden: {rows:?}"
            );
            // And once the key itself has scrolled off, the screen is shown.
            engine.advance(format!("{end}{}", "done\r\n".repeat(24)).as_bytes());
            assert!(matches!(
                masked(engine.grid_within(ROWS_ABOVE), 0),
                PhoneScreen::Shown { .. }
            ));
        }
    }

    #[test]
    fn what_the_program_asks_its_terminal_is_not_kept_while_a_phone_watches() {
        let asks = "\x1b[6n".repeat(100);
        let mut answers = AlacrittyEngine::new(Fake::default().size(), 0);
        answers.advance(asks.as_bytes());
        assert!(!answers.take_replies().is_empty(), "a terminal answers it");

        let terminal = Fake::default();
        terminal.writes(&asks);
        let phone = Phone::watches(terminal);
        phone.next();
        phone.terminal.writes(&format!("{asks}asked"));
        assert_eq!(phone.rows(), ["asked"]);

        let mut drawn = phone.following.drawn();
        let kept = drawn.engine.as_mut().unwrap().take_replies();
        drop(drawn);
        assert_eq!(kept, b"");
    }

    /// The word that nobody watches was lost, and the terminal writes nothing.
    #[test]
    fn a_watch_of_a_quiet_terminal_ends_once_the_host_says_nobody_watches() {
        let phone = Phone::watches(Fake::default());
        phone.next();

        phone.watched.store(false, Ordering::SeqCst);

        let began = Instant::now();
        let watching = phone.watching.as_ref().unwrap();
        while !watching.is_finished() && began.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(watching.is_finished(), "it is still followed");
        assert!(phone.terminal.wrote().views.is_empty());
    }

    #[test]
    fn a_resized_terminal_is_read_at_its_new_size() {
        let phone = Phone::watches(Fake::default());
        assert!(matches!(
            phone.next(),
            PhoneScreen::Shown { columns: 40, .. }
        ));

        phone.terminal.wrote().size = Some(Size {
            columns: 60,
            rows: 5,
        });

        let PhoneScreen::Shown { rows, columns, .. } = phone.next() else {
            panic!("not shown");
        };
        assert_eq!((rows.len(), columns), (5, 60));
        assert_eq!(phone.terminal.wrote().views.len(), 1, "one view is open");
    }

    #[test]
    fn what_scrolled_off_never_withholds_the_screen_but_a_line_that_goes_on_into_it_is_masked() {
        let value = a_value("scrolled");
        seen::remember(&value);
        let terminal = Fake::default();
        // A part of the value scrolls off, then a line wraps with the value over the top edge.
        terminal.writes(&format!("{}\r\n", &value[..12]));
        terminal.writes(&format!("{}{value}\r\na\r\nb\r\nc", "x".repeat(30)));
        let phone = Phone::watches(terminal);

        assert_eq!(phone.rows(), ["a", "b", "c"]);
    }

    #[test]
    fn a_chat_no_longer_the_one_the_phone_saw_ends_the_watch_and_its_view() {
        let mut phone = Phone::watches(Fake::default());
        phone.next();

        phone.terminal.wrote().why_not = Some(PhoneScreen::Gone {});

        assert_eq!(phone.next(), PhoneScreen::Gone {});
        phone.ended();
        assert!(phone.terminal.wrote().views.is_empty());
    }

    #[test]
    fn the_screen_of_a_chat_from_before_comes_once_the_person_lets_phones_be_shown_it() {
        let from_before = PhoneScreen::OpenOnYourComputer {
            from_before: true,
            waits: false,
        };
        let terminal = Fake::default();
        terminal.writes("a line");
        terminal.wrote().why_not = Some(from_before.clone());
        let mut phone = Phone::watches(terminal);
        assert_eq!(phone.next(), from_before);
        std::thread::sleep(LOOKS_AGAIN * 3);
        assert!(phone.sent.try_recv().is_err(), "it is said once");
        assert_eq!(phone.terminal.wrote().opened, 0, "nothing of it is read");

        phone.terminal.wrote().why_not = None;

        assert_eq!(phone.rows(), ["a line"]);
        // And it is taken away again where more becomes unknown.
        phone.terminal.wrote().why_not = Some(from_before.clone());
        assert_eq!(phone.next(), from_before);
        phone.following.stop();
        phone.ended();
        assert!(phone.terminal.wrote().views.is_empty());
    }

    /// #10619: the watch goes on while the chat waits for the home, and ends as the wait becomes a refusal.
    #[test]
    fn the_screen_of_a_chat_that_waits_comes_by_itself_and_a_refusal_after_it_is_said() {
        let kept = |waits| PhoneScreen::OpenOnYourComputer {
            from_before: false,
            waits,
        };
        let terminal = Fake::default();
        terminal.writes("a line");
        terminal.wrote().why_not = Some(kept(true));
        let mut phone = Phone::watches(terminal);
        assert_eq!(phone.next(), kept(true));
        std::thread::sleep(LOOKS_AGAIN * 3);
        assert!(phone.sent.try_recv().is_err(), "it is said once");
        assert_eq!(phone.terminal.wrote().opened, 0, "nothing of it is read");

        phone.terminal.wrote().why_not = None;

        assert_eq!(phone.rows(), ["a line"]);
        phone.terminal.wrote().why_not = Some(kept(true));
        assert_eq!(phone.next(), kept(true));
        phone.terminal.wrote().why_not = Some(kept(false));
        assert_eq!(phone.next(), kept(false));
        phone.ended();
        assert!(phone.terminal.wrote().views.is_empty());
    }

    #[test]
    fn a_watch_that_is_stopped_closes_its_view() {
        let mut phone = Phone::watches(Fake::default());
        phone.next();
        assert_eq!(phone.terminal.wrote().views.len(), 1);

        phone.following.stop();

        phone.ended();
        assert!(phone.terminal.wrote().views.is_empty());
    }

    #[test]
    fn a_screen_that_does_not_come_whole_is_opened_on_the_computer() {
        let terminal = Fake::default();
        terminal.writes("half");
        terminal.wrote().never_whole = true;

        let phone = Phone::watches(terminal);

        assert_eq!(
            phone.next(),
            PhoneScreen::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        );
    }

    /// `count` rows of history over a screen of four, the last of them `last`.
    fn after_rows(count: usize, last: &str) -> Fake {
        let terminal = Fake::default();
        for row in 1..count {
            terminal.writes(&format!("row {row}\r\n"));
        }
        terminal.writes(&format!("{last}\r\n1\r\n2\r\n3\r\n4"));
        terminal
    }

    fn page(terminal: &Fake, page: Option<PhonePage>) -> (Vec<String>, Option<u64>) {
        match history(terminal, page, Instant::now() + Duration::from_secs(600)) {
            Some(PhoneRead::History { rows, earlier }) => (rows, earlier),
            other => panic!("no page: {other:?}"),
        }
    }

    #[test]
    fn history_is_read_a_page_at_a_time_and_only_its_newest_rows() {
        let terminal = after_rows(230, "last");

        let (rows, earlier) = page(&terminal, None);
        assert_eq!((rows.len(), earlier), (50, Some(50)));
        assert_eq!(rows.last().unwrap(), "last");
        let (rows, earlier) = page(&terminal, Some(PhonePage::Before(50)));
        assert_eq!((rows[49].as_str(), earlier), ("row 180", Some(100)));
        let (rows, earlier) = page(&terminal, Some(PhonePage::Before(150)));
        assert_eq!((rows[0].as_str(), earlier), ("row 31", None));
        assert_eq!(page(&terminal, Some(PhonePage::Before(200))).0.len(), 0);
        let until = Instant::now() + Duration::from_secs(600);
        assert_eq!(history(&terminal, Some(PhonePage::After(1)), until), None);
        assert!(terminal.wrote().views.is_empty(), "no view is left open");
    }

    /// The page cuts a value the terminal wrapped, and neither page shows a part of it.
    #[test]
    fn history_is_masked_before_it_is_paged() {
        let value = a_value("paged");
        seen::remember(&value);
        let terminal = Fake::default();
        // The value starts at the end of the row 51 above the screen, and goes on into the 50th.
        terminal.writes(&format!("{}{value}\r\n", "x".repeat(30)));
        for row in 1..=49 {
            terminal.writes(&format!("row {row}\r\n"));
        }
        terminal.writes("1\r\n2\r\n3\r\n4");
        let (newest, earlier) = page(&terminal, None);
        let (oldest, _) = page(&terminal, earlier.map(PhonePage::Before));

        // The cut stands where the value does.
        assert_eq!(newest[1], "row 1");
        assert_eq!(oldest, [format!("{}***", "x".repeat(30))]);
        assert_eq!(newest[0], "", "the rest of it is under the same mask");
    }

    #[test]
    fn history_read_as_a_value_is_learned_is_masked_with_it() {
        let value = a_value("midway");
        let terminal = after_rows(10, &format!("token {value}"));
        let mut looked = 0;

        let read = history_masked_by(&terminal, None, &mut |grid| {
            looked += 1;
            let screen = screen::masked(grid);
            if looked == 1 {
                let Screen::Shown(shown) = &screen else {
                    panic!("not shown: {screen:?}");
                };
                assert!(shown.history.iter().any(|row| row.contains(&value)));
                // Learned once the masks had looked.
                seen::remember(&value);
            }
            screen
        });

        let Some(PhoneRead::History { rows, .. }) = read else {
            panic!("no page: {read:?}");
        };
        assert_eq!(rows.last().unwrap(), "token ***");
    }

    #[test]
    fn history_is_not_read_while_values_keep_being_learned() {
        let mut looked = 0;
        let read = history_masked_by(&after_rows(10, "last"), None, &mut |grid| {
            looked += 1;
            seen::remember(&a_value(&format!("again{looked}")));
            screen::masked(grid)
        });
        assert_eq!((read, looked), (None, MASKED_AT_MOST));
    }

    #[test]
    fn a_row_of_history_in_doubt_is_hidden_and_the_others_are_read() {
        let value = a_value("unread");
        seen::remember(&value);
        let (rows, _) = page(&after_rows(10, &value[..12]), None);
        assert_eq!(rows[8..], ["row 9", "***"]);
    }
}
