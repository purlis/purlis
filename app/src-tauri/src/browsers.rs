// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The person's browsers, as the window opens and watches them (#2012, spec #2008).
//!
//! **A browser runs in the session host, never in the window.** The window asks its host to
//! start one in a project ([`open_browser`]), and draws it in a view tab: a browser view whose
//! whole frames the window decodes on a canvas ([`watch_browser`]). Frames are images handed
//! over as bytes, never an embedded page, so the window's content policy is unchanged.
//!
//! **Who opens one.** The person, from the window: a browser is a program started as the
//! person, so these commands are the window's alone (`ui::WINDOW_ONLY`). It reaches what the
//! project's browsers reach (`crate::chatbrowsers::person_reach`, #2176), and goes to an address
//! the person types in its view tab ([`go_browser`]). A chat's browsers are its own (#2013).
//!
//! **Watching is cheap.** The view the person looks at is the focused one, sent every frame; a
//! thumbnail is sent about one a second; with no view attached, the browser makes no frames at
//! all (`purlis_host`'s browsers).
//!
//! **Stop all ends every browser** ([`stop_every_browser`]): the kill switch, from the title bar
//! or `purlis stop --all`, stops each browser the window's host runs, which ends its engine's
//! whole process group. While stopped, no browser starts.
//!
//! **The person takes a browser over from its view** (#2014): [`take_over_browser`], then their
//! own clicks and keys ([`browser_input`]), each aimed at what the frame they saw showed, and
//! [`hand_back_browser`] on Done. The lease is the session host's: a view opened again, after
//! a crash of the window too, says whether the person still drives ([`BrowserWatching`]).
//! These are the window's alone (`ui::WINDOW_ONLY`): what the person types is theirs.
//!
//! **The event log says who drives, and that someone typed, never what** (#2293). Each change
//! of a browser's driver the window makes (the person taking it over, handing it back, purlis
//! performing a login and handing it back to the agent) and the first key its driver types
//! after it are told to whoever writes the log (`WindowBrowsers::saying`), by the browser's
//! id alone.
//!
//! **A browser view drawn from a runner says it is reconnecting** while the link to that runner
//! is down (#2542, as a runner's chats do, #2496): its view rides the window's own link, so
//! the window follows what that link hears of the runner, and tells each view drawn from it
//! ([`BrowserFrame::reconnection`]). A view is reconnected once the link is back, once it draws
//! again from a snapshot, or once the window can no longer tell.

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

/// What a browser view is to the person: the view they are looking at, or a thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BrowserViewRole {
    Focused,
    Thumbnail,
}

/// A browser view the window has open: its number, the size of the page its frames are
/// painted at, in CSS pixels, and whether the person drives the browser (#2014).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct BrowserWatching {
    pub view: u32,
    pub width: u16,
    pub height: u16,
    pub person_drives: bool,
    /// **The pool whose runner the browser runs on** (#2050), or `null` on this machine: what its
    /// chip names as its device, so `localhost` on a runner is never taken for this machine's.
    pub pool: Option<String>,
}

/// One frame of a browser view, as the window is sent it (#2014): what it shows (`p1:5`, the
/// page and its document), which the person's input names back, and the JPEG in base64. An
/// empty `jpeg` says the view has ended for good.
///
/// Or, with `reconnection` and no image, where the view stands while the link to the runner it
/// is drawn from is down and back (#2542): its last frame stays, dimmed, until it is
/// reconnected.
///
/// Or, with `page` and no image, where the browser's page is (#2300): its origin alone.
///
/// Or, with `shown` and no image, what the browser's page is (#6938): its whole address, its
/// title and where its load stands.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct BrowserFrame {
    pub aim: String,
    pub jpeg: String,
    /// Where the view stands while its runner's link is down and back (#2542): said on its
    /// own, with no image; `null` on every frame.
    pub reconnection: Option<crate::reconnecting::Reconnection>,
    /// Where the browser's page is (#2300): said on its own, with no image, where it changed
    /// and before the first frame of each snapshot; `null` on every frame.
    pub page: Option<PageAt>,
    /// Why a browser's DevTools closed (#2028), said on its own with no image, as their view's
    /// last frame: one of `handed_back`, `page_gone`, `fell_behind`, `too_large`, `moved` and
    /// `ended`; `null` on every other frame.
    pub closed: Option<String>,
    /// What the browser's page is (#6938): said on its own, with no image, where it changed
    /// and before the first frame of each snapshot; `null` on every frame, and from a host
    /// before 1.90.
    pub shown: Option<ShownPage>,
}

/// **What a browser's page is** (#6938), as the core tells its view, from the engine's own
/// record of the page and never read from its content: its whole address, `null` where there
/// is none to show (no page, a page that is not on the web, or one whose address holds a value
/// purlis keeps out); its title, `null` for none; and where its load stands. Drawn by purlis
/// outside the page, so a page cannot fake it (#2024).
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct ShownPage {
    pub address: Option<String>,
    pub title: Option<String>,
    pub load: PageLoadSaid,
    /// **The browser's pages** (#6989), as `browser_pages` lists them to its chat, in the order
    /// they opened: empty from a host before 1.91, and the view then lists none.
    pub pages: Vec<PageListed>,
    /// **The browser's downloads** (#6990), as `browser_downloads` lists them to its chat, in the
    /// order they began: empty from a host before 1.91, and the view then counts none.
    pub downloads: Vec<DownloadListed>,
}

/// **One download of a browser's, as its view is told** (#6990): its id (`d1`), its name as
/// `browser_downloads` names it (which the view draws with every character a reader does not see
/// marked, #2020), how far it came, and its size in bytes, `null` where the site did not say.
/// Bytes are `f64`, so they are a `number` in TypeScript and not a `bigint`: whole up to 2⁵³.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
pub struct DownloadListed {
    pub id: String,
    pub name: String,
    pub state: DownloadStateSaid,
    pub received: f64,
    pub total: Option<f64>,
}

/// **How far a download came** (#6990): under way, done, cancelled by the page or the engine,
/// or cancelled by purlis for its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStateSaid {
    Going,
    Done,
    Cancelled,
    TooLarge,
}

/// **One of a browser's pages, as its view is told** (#6989): its id (`p2`), what the person's
/// pick of it names; its title as `browser_pages` lists it, `null` for none; the origin of its
/// address alone, `null` for none; and whether it is the page shown now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PageListed {
    pub id: String,
    pub title: Option<String>,
    pub origin: Option<String>,
    pub current: bool,
}

/// **Where a page's load stands** (#6938): loading, loaded, failed with the engine's reason
/// (`net::ERR_NAME_NOT_RESOLVED`, `null` where it gave none), or crashed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PageLoadSaid {
    Loading,
    Loaded,
    Failed { why: Option<String> },
    Crashed,
}

impl ShownPage {
    /// What the view is told of `page`, already held to what a view may draw
    /// ([`purlis_session_protocol::browsing::PageShown::held`]).
    pub(crate) fn of(page: purlis_session_protocol::browsing::PageShown) -> ShownPage {
        use purlis_session_protocol::browsing::{DownloadState, PageLoad};
        let some = |text: String| (!text.is_empty()).then_some(text);
        ShownPage {
            address: some(page.address),
            title: some(page.title),
            load: match page.load {
                PageLoad::Loading => PageLoadSaid::Loading,
                PageLoad::Loaded => PageLoadSaid::Loaded,
                PageLoad::Failed { why } => PageLoadSaid::Failed { why: some(why) },
                PageLoad::Crashed => PageLoadSaid::Crashed,
            },
            pages: page
                .pages
                .into_iter()
                .map(|listed| PageListed {
                    id: listed.id,
                    title: some(listed.title),
                    origin: some(listed.origin),
                    current: listed.current,
                })
                .collect(),
            downloads: page
                .downloads
                .into_iter()
                .map(|one| DownloadListed {
                    id: one.id,
                    name: one.name,
                    state: match one.state {
                        DownloadState::Going => DownloadStateSaid::Going,
                        DownloadState::Done => DownloadStateSaid::Done,
                        DownloadState::Cancelled => DownloadStateSaid::Cancelled,
                        DownloadState::TooLarge => DownloadStateSaid::TooLarge,
                    },
                    received: one.received as f64,
                    total: one.total.map(|total| total as f64),
                })
                .collect(),
        }
    }
}

/// **A step through a page's history the person takes** (#6938), from the strip above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BrowserStep {
    Back,
    Forward,
    Reload,
    Stop,
}

/// **Where a browser's page is** (#2300): the origin of the document it has loaded
/// (`http://localhost:5173`), from the engine's own record, or `null` for no page or a page
/// with no origin of its own (`about:blank`). Never its path, query, title or text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct PageAt {
    pub origin: Option<String>,
}

/// What the person's mouse did, in a browser they drive (#2014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum MouseAct {
    Moved,
    Pressed,
    Released,
    Wheel,
}

/// A mouse button (#2014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    None,
    Left,
    Middle,
    Right,
}

/// What the person's key did (#2014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum KeyAct {
    Down,
    Up,
}

/// One event of the person's in a browser they drive (#2014): aimed at what a frame showed
/// (its `aim`), at a point in CSS pixels of the page; `modifiers` are bits (Alt 1, Control 2,
/// Meta 4, Shift 8).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BrowserInput {
    Mouse {
        aim: String,
        action: MouseAct,
        x: i32,
        y: i32,
        button: MouseButton,
        clicks: u8,
        modifiers: u8,
        delta_x: i32,
        delta_y: i32,
    },
    Key {
        aim: String,
        action: KeyAct,
        key: String,
        physical: String,
        key_code: u32,
        modifiers: u8,
    },
    /// Back, Forward, Reload or Stop (#6938), aimed at what the frame the person saw showed.
    Navigate { aim: String, step: BrowserStep },
    /// The person watches another of the browser's pages (#6989): `page` is its id, as the view
    /// was told it.
    Watch { aim: String, page: String },
}

/// What became of one event of the person's (#2014): it reached the page; it was dropped, the
/// page having moved on from the frame it was aimed at; or it was refused, in words to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum InputOutcome {
    Taken,
    Missed,
    Refused { why: String },
}

/// **Where the person's address took their browser** (#2176): the page is at `address` now, or
/// the browser held back what it would have opened on `sites`, each new to the project, and the
/// person is asked whether their browsers may go there, with `answers`, the sites ask's own
/// (`crate::asking::browser_site_answers`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Went {
    Went {
        address: Option<String>,
    },
    Asks {
        sites: Vec<String>,
        answers: Vec<crate::asking::Offered>,
    },
}

/// What a frame shows, as the window holds it: `p1:5`, the page and its document.
pub(crate) fn aim_said(aim: &purlis_session_protocol::browsing::Aim) -> String {
    format!("{}:{}", aim.page, aim.document)
}

/// What `said` (as [`aim_said`] wrote it) names, if it reads.
#[cfg(unix)]
fn aim_read(said: &str) -> Option<purlis_session_protocol::browsing::Aim> {
    let (page, document) = said.rsplit_once(':')?;
    Some(purlis_session_protocol::browsing::Aim {
        page: page.to_owned(),
        document: document.parse().ok()?,
    })
}

#[cfg(unix)]
impl BrowserInput {
    /// The event in the session protocol's words, or `None` where its aim does not read.
    fn wire(&self) -> Option<purlis_session_protocol::browsing::Input> {
        use purlis_session_protocol::browsing::{self as wire, Input};
        Some(match self {
            BrowserInput::Mouse {
                aim,
                action,
                x,
                y,
                button,
                clicks,
                modifiers,
                delta_x,
                delta_y,
            } => Input::Mouse {
                aim: aim_read(aim)?,
                action: match action {
                    MouseAct::Moved => wire::MouseAction::Moved,
                    MouseAct::Pressed => wire::MouseAction::Pressed,
                    MouseAct::Released => wire::MouseAction::Released,
                    MouseAct::Wheel => wire::MouseAction::Wheel,
                },
                x: *x,
                y: *y,
                button: match button {
                    MouseButton::None => wire::Button::None,
                    MouseButton::Left => wire::Button::Left,
                    MouseButton::Middle => wire::Button::Middle,
                    MouseButton::Right => wire::Button::Right,
                },
                clicks: *clicks,
                modifiers: *modifiers,
                delta_x: *delta_x,
                delta_y: *delta_y,
            },
            BrowserInput::Key {
                aim,
                action,
                key,
                physical,
                key_code,
                modifiers,
            } => Input::Key {
                aim: aim_read(aim)?,
                action: match action {
                    KeyAct::Down => wire::KeyAction::Down,
                    KeyAct::Up => wire::KeyAction::Up,
                },
                key: key.clone(),
                physical: physical.clone(),
                key_code: *key_code,
                modifiers: *modifiers,
            },
            BrowserInput::Navigate { aim, step } => Input::Navigate {
                aim: aim_read(aim)?,
                step: match step {
                    BrowserStep::Back => wire::Step::Back,
                    BrowserStep::Forward => wire::Step::Forward,
                    BrowserStep::Reload => wire::Step::Reload,
                    BrowserStep::Stop => wire::Step::Stop,
                },
            },
            BrowserInput::Watch { aim, page } => Input::Watch {
                aim: aim_read(aim)?,
                page: page.clone(),
            },
        })
    }
}

#[cfg(unix)]
pub(crate) use hosted::WindowBrowsers;

/// **What the person is told of `left` browsers a forgotten pool's machine did not answer for**
/// (#7187 item 6): they keep running there until the container is removed.
pub(crate) fn left_on_the_machine(left: usize) -> Option<String> {
    match left {
        0 => None,
        1 => Some(
            "1 browser could not be stopped on the pool's machine and keeps running there until \
             its runner is removed."
                .to_owned(),
        ),
        many => Some(format!(
            "{many} browsers could not be stopped on the pool's machine and keep running there \
             until its runner is removed."
        )),
    }
}

#[cfg(unix)]
mod hosted {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use purlis_core::eventlog::browsing::{Closer, Driver as Drives, Said, Typist};
    use purlis_session_protocol::browsing::{Act, Browsed, BrowserReach, Driver, LinkFrames};
    use purlis_session_protocol::session::{
        self, Answer, Command, ProgramKind, StartProgram, ViewKind, ViewRole,
    };

    use super::{BrowserInput, BrowserViewRole, BrowserWatching, InputOutcome, KeyAct, Went};
    use crate::chatbrowsers::NotStarted;
    use crate::hostedsessions::{Connection, FrameSink, HostLink, OriginSink, Reconnect};
    use crate::reconnecting::Reconnection;

    /// **One gate per engine, or for this machine's own host** (#7187 item 8), not per pool and
    /// not per link: a link is replaced as it reconnects, and a new gate for the new link would
    /// let a start run past the budget the old one was counting; two pools on one engine are one
    /// machine's budget. A start counts the host's browsers against its budget before the next
    /// on that engine does, and a start on another engine waits for none. A gate goes when the
    /// last pool on its engine is removed or forgotten ([`Self::forget`]) and no start is
    /// holding it: while one does, a pool added again on that engine finds the same gate, so
    /// nothing is counted twice.
    ///
    /// **The budgets are independent on purpose.** This machine's own host ([`GateOf::ThisMachine`])
    /// and a Docker pool on this machine's engine ([`GateOf::Engine`]) are two engines that
    /// each run their own browsers, so each has its own gate and its own budget: a start on one
    /// never waits for the other's, and the two are not summed.
    #[derive(Default)]
    pub(crate) struct StartGates(Mutex<Gates>);

    /// What a gate is for: this machine's own host, or the engine a pool's runner is on.
    #[derive(Clone, PartialEq, Eq, Hash)]
    enum GateOf {
        ThisMachine,
        Engine(String),
    }

    #[derive(Default)]
    struct Gates {
        by_engine: HashMap<GateOf, Arc<Gate>>,
        /// The engine each pool was last seen on.
        pools: HashMap<String, GateOf>,
    }

    impl Gates {
        /// Drops the gates no pool is on any more and no start holds.
        fn sweep(&mut self) {
            let pools = &self.pools;
            self.by_engine.retain(|of, gate| {
                *of == GateOf::ThisMachine
                    || pools.values().any(|on| on == of)
                    || Arc::strong_count(gate) > 1
                    || gate.starting.load(std::sync::atomic::Ordering::SeqCst) > 0
            });
        }
    }

    /// **What the engine of pool `pool` is called, for its gate**: the machine and engine as
    /// pinned for a pool on another machine, this machine's Docker for a local one, and the
    /// cluster and context for a cluster pool. A pool its records do not name is its own.
    pub(crate) fn engine_of(config: Option<&Path>, pool: &str) -> String {
        let Some(config) = config else {
            return format!("pool {pool}");
        };
        if let Some(kept) = purlis_core::runners::pools(config)
            .ok()
            .and_then(|pools| pools.into_iter().find(|one| one.name() == pool))
        {
            return kept.remote_engine().map_or_else(
                || "this machine's Docker".to_owned(),
                |remote| format!("remote {}", remote.pinned_said()),
            );
        }
        if let Some(cluster) = purlis_core::runners::cluster_pools(config)
            .ok()
            .and_then(|pools| pools.into_iter().find(|one| one.name() == pool))
        {
            return match cluster.pin() {
                Ok(pin) => format!("cluster {} context {}", pin.cluster, cluster.context()),
                Err(_) => format!("cluster context {}", cluster.context()),
            };
        }
        if let Ok(Some((host, _))) = purlis_core::runners::host_runner_for(config, pool) {
            return format!(
                "machine {} key {}",
                host.route().spelled(),
                host.host_key().fingerprint()
            );
        }
        format!("pool {pool}")
    }

    /// **One host's turn at counting its browsers, and the starts counted but not yet running.**
    /// The turn is held for the count alone, never across the start itself, which may download
    /// the engine for minutes; what that start will add is held as a [`Slot`] meanwhile.
    #[derive(Default)]
    pub(crate) struct Gate {
        turn: Mutex<()>,
        /// Starts that have counted themselves in and have not answered yet.
        starting: std::sync::atomic::AtomicUsize,
    }

    /// A start's place in its host's budget, until its start has answered.
    pub(crate) struct Slot(Arc<Gate>);

    impl Drop for Slot {
        fn drop(&mut self) {
            self.0
                .starting
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl Gate {
        /// The turn at counting: `waiting` is called once if another start has it, which the
        /// window shows, and it is waited for.
        pub(crate) fn turn(&self, waiting: impl FnOnce()) -> std::sync::MutexGuard<'_, ()> {
            match self.turn.try_lock() {
                Ok(turn) => turn,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    waiting();
                    self.turn.lock().unwrap_or_else(PoisonError::into_inner)
                }
            }
        }

        /// **A place for one more start**, where `running` browsers and the starts that are
        /// counted already leave room in `budget`: the caller holds [`Self::turn`].
        pub(crate) fn room_for_one_more(
            self: &Arc<Self>,
            running: usize,
            budget: usize,
        ) -> Option<Slot> {
            use std::sync::atomic::Ordering::SeqCst;
            (running + self.starting.load(SeqCst) < budget).then(|| {
                self.starting.fetch_add(1, SeqCst);
                Slot(Arc::clone(self))
            })
        }
    }

    impl StartGates {
        /// The gate of the engine `pool`'s runner is on (`engine` names it), or this machine's own
        /// where none: the same one each time, none shared with another engine.
        pub(crate) fn of(&self, pool: Option<&str>, engine: impl FnOnce() -> String) -> Arc<Gate> {
            let of = pool.map_or(GateOf::ThisMachine, |_| GateOf::Engine(engine()));
            let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(pool) = pool {
                all.pools.insert(pool.to_owned(), of.clone());
            }
            all.sweep();
            Arc::clone(all.by_engine.entry(of).or_default())
        }

        /// Pool `pool` was removed or forgotten: its engine's gate goes with the last pool on it,
        /// once no start holds it.
        pub(crate) fn forget(&self, pool: &str) {
            let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            all.pools.remove(pool);
            all.sweep();
        }
    }

    /// **What forgetting a pool did to the window's browsers on it** (#7187 item 6).
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct Forgotten {
        /// Stopped on the pool's machine.
        pub stopped: usize,
        /// Not stopped: the machine did not answer, so each runs on there.
        pub left: usize,
    }

    /// **The window's line for the end of browser `program`** (#2745): how the session host said
    /// it ended. The host's own line, in the same log, says who ended it and why.
    pub(crate) fn ended_said(program: &str, ending: &crate::hostedsessions::Ending) -> String {
        use crate::hostedsessions::Ending;
        use purlis_session_protocol::session::Exit;
        let how = match ending {
            Ending::Exited(Exit::Code(code)) => format!("its engine's exit code {code}"),
            Ending::Exited(Exit::Signal(signal)) => format!("its engine's signal {signal}"),
            Ending::WithTheHost => "with its session host, whose link ended".to_owned(),
        };
        format!("purlis: browser {program} ended, {how}")
    }

    /// What the person is told of a browser that has gone when they send it an address.
    const GONE: &str = "This browser has ended: open a new one from the palette.";

    /// How long a browser command waits for the window's link to its host.
    const LINK_WITHIN: Duration = Duration::from_secs(30);

    /// How long a chat's act waits for its browser (#2013): a wait for text of a minute, and
    /// the page settling after it.
    const AN_ACT_TAKES_AT_MOST: Duration = Duration::from_secs(85);

    /// How long a login purlis performs waits for its browser (#2016): its page, its form
    /// showing, and its password field going, each within its own limit.
    const A_LOGIN_TAKES_AT_MOST: Duration = Duration::from_secs(150);

    /// **Whether a fill goes to a host of `version`** ([`session::KNOWS_FILLS_KEPT_OUT`]): neither
    /// a fill nor a read of a field for one is sent to a host before.
    fn fills_secrets(version: purlis_session_protocol::version::Version) -> Result<(), String> {
        if version < session::KNOWS_FILLS_KEPT_OUT {
            return Err(TOO_OLD_TO_FILL.to_owned());
        }
        Ok(())
    }

    /// **Whether a host of `version` says whether a page asks to sign in** (#5121).
    fn says_asks_to_sign_in(version: purlis_session_protocol::version::Version) -> bool {
        version >= session::KNOWS_ASKS_TO_SIGN_IN
    }

    /// **Whether a host of `version` starts every login clean on its own site** (#5272).
    fn starts_logins_clean(version: purlis_session_protocol::version::Version) -> bool {
        version >= session::KNOWS_CLEAN_LOGINS
    }

    /// Why a host before 1.73 isn't asked (#5121): never told to a chat, whose login goes on.
    const TOO_OLD_TO_SAY: &str = "the purlis that runs this browser is too old to say whether a \
                                  page asks to sign in";

    /// What a chat is told where the purlis that runs its browser fills no secret (#5115).
    const TOO_OLD_TO_FILL: &str = "the purlis that runs this browser is too old to fill a \
                                   secret, so nothing was filled. Update purlis where the \
                                   browser runs, then call browser_fill_secret again";

    /// **Why a browser's start was refused**, from the host's refusal: the device's budget,
    /// `budget` here, where the host said `device_full` (1.32, #2611); the engine's sandbox
    /// where it said `no_engine_sandbox` (1.36, #2899), or its words for it from any host (one
    /// before 1.36, or a relaying host that passed the words on without the code); else in the
    /// host's words, as for any code this window does not know.
    pub(super) fn not_started(refused: session::Refusal, budget: usize) -> NotStarted {
        if refused.code == session::DEVICE_FULL {
            NotStarted::Full { most: budget }
        } else if refused.code == session::NO_ENGINE_SANDBOX
            || crate::enginesandbox::is_no_sandbox(&refused.why)
        {
            NotStarted::NoSandbox
        } else if refused.why.contains(purlis_host::ENGINE_DOWNLOAD_CANCELLED) {
            NotStarted::Cancelled
        } else {
            NotStarted::Failed(refused.why)
        }
    }

    /// A chat's browsers run here (#2013): the window's session host.
    impl crate::chatbrowsers::Driver for WindowBrowsers {
        fn start(
            &self,
            root: &Path,
            pool: Option<&str>,
            reach: BrowserReach,
            kept: Option<purlis_session_protocol::browsing::KeptLogin>,
        ) -> Result<String, crate::chatbrowsers::NotStarted> {
            self.open_on(root, pool, Some(reach), kept)
        }

        fn act(
            &self,
            program: &str,
            call_id: &str,
            act: Act,
            reach: BrowserReach,
        ) -> Result<Browsed, crate::chatbrowsers::Refused> {
            use crate::chatbrowsers::Refused;
            let link = self.link_for(program).map_err(Refused::Said)?;
            // No field is read for a fill on a host too old to be sent one.
            if matches!(act, Act::DescribeField { .. }) {
                fills_secrets(link.version()).map_err(Refused::Said)?;
            }
            // A host before 1.73 can't say whether a page asks to sign in (#5121).
            if matches!(act, Act::AsksToSignIn) && !says_asks_to_sign_in(link.version()) {
                return Err(Refused::Said(TOO_OLD_TO_SAY.to_owned()));
            }
            let command = Command::Browse {
                program: program.to_owned(),
                call_id: call_id.to_owned(),
                act,
                reach: Some(reach),
            };
            match link.call_refused_within(command, AN_ACT_TAKES_AT_MOST) {
                Ok(Answer::Browsed(browsed)) => Ok(*browsed),
                Ok(other) => Err(Refused::Said(format!(
                    "the session host answered a browser's act with {other:?}"
                ))),
                Err(refusal)
                    if refusal.code == session::NO_SUCH_CHAT
                        || refusal.code == session::BROWSER_ENDED =>
                {
                    Err(Refused::Gone)
                }
                Err(refusal) => Err(Refused::Said(refusal.why)),
            }
        }

        fn runner_of(&self, program: &str) -> Option<String> {
            self.link_for(program)
                .ok()?
                .reached_runner()
                .map(str::to_owned)
        }

        fn log_in(
            &self,
            program: &str,
            login: purlis_session_protocol::browsing::LogIn,
        ) -> Result<Browsed, crate::chatbrowsers::Refused> {
            use crate::chatbrowsers::Refused;
            // No login is filled on a runner a chat ran on without the sandbox (D-2050-27).
            if let Some(why) = self.pool_of(program).and_then(|pool| self.untrusted(&pool)) {
                return Err(Refused::Said(why));
            }
            let link = self.link_for(program).map_err(Refused::Said)?;
            // Again once its link is had, as a browser's start is checked (#3702).
            if let Some(why) = self.pool_of(program).and_then(|pool| self.untrusted(&pool)) {
                return Err(Refused::Said(why));
            }
            // A host before 1.75 doesn't start every login clean, and clears less (#5272).
            if !starts_logins_clean(link.version()) {
                return Err(Refused::Said(
                    "the purlis that runs this browser is too old to start this login clean on \
                     its site, so nothing was filled. Update purlis where the browser runs, then \
                     call browser_login again"
                        .to_owned(),
                ));
            }
            // A host before 1.70 drops a login's form and would fill it on its page's origin
            // (#4995): such a login is never sent to one.
            if let Some(form) = &login.form
                && link.version() < session::KNOWS_LOGIN_FORMS
            {
                return Err(Refused::Said(format!(
                    "this login's password goes only to {form}, and the purlis that runs this \
                     browser is too old to hold it there, so nothing was filled. Update purlis \
                     where the browser runs, then call browser_login again"
                )));
            }
            // A host before 1.86 would drop where the chat named the sign-in's start and open
            // the login's page (#6291).
            if login.start.is_some() && link.version() < session::KNOWS_LOGIN_START {
                return Err(Refused::Said(
                    "the purlis that runs this browser is too old to start a login where you \
                     named it, so nothing was filled. Update purlis where the browser runs, or \
                     call browser_login without `start`"
                        .to_owned(),
                ));
            }
            let command = Command::LogIn {
                program: program.to_owned(),
                login: Box::new(login),
            };
            // purlis drives it while it logs in (#2293), unless the person does: the host
            // refuses the login then. Who drives it is the host's word where this window has
            // none yet: a window started again may log in before it watches the browser.
            self.seed_from_the_host(&link, program);
            let purlis_drives = self.driver_said(program) != Drives::Person;
            if purlis_drives {
                self.drove(program, Drives::Purlis);
            }
            let answered = match link.call_refused_within(command, A_LOGIN_TAKES_AT_MOST) {
                Ok(Answer::Browsed(browsed)) => Ok(*browsed),
                Ok(_) => Err(Refused::Said(
                    "the session host answered a login with something else".into(),
                )),
                Err(refusal)
                    if refusal.code == session::NO_SUCH_CHAT
                        || refusal.code == session::BROWSER_ENDED =>
                {
                    Err(Refused::Gone)
                }
                Err(refusal) if refusal.code == session::NO_LOGIN_FORM_ON_CLEAN_LOAD => {
                    Err(Refused::NoFormOnCleanLoad(refusal.why))
                }
                // Refused before it began (#5251): nothing in the browser moved.
                Err(refusal) if refusal.code == session::LOGIN_NOT_RUN => {
                    Err(Refused::LoginNotRun(refusal.why))
                }
                Err(refusal) => Err(Refused::Said(refusal.why)),
            };
            // Back with the agent once it answers, unless the person took it over meanwhile;
            // a login that went through typed what it filled.
            if purlis_drives && self.driver_said(program) == Drives::Purlis {
                if let Ok(browsed) = &answered {
                    let on = browsed.page.as_ref().and_then(|page| {
                        purlis_session_protocol::browsing::origin_of(&page.address)
                    });
                    self.typed(program, Typist::Purlis, on);
                }
                self.drove(program, Drives::Agent);
            }
            answered
        }

        fn fill_secret(
            &self,
            program: &str,
            fill: purlis_session_protocol::browsing::FillSecret,
        ) -> Result<Browsed, crate::chatbrowsers::Refused> {
            use crate::chatbrowsers::Refused;
            // No secret goes to a runner a chat ran on without the sandbox, as no login does
            // (D-2050-27, #5122).
            if let Some(why) = self.pool_of(program).and_then(|pool| self.untrusted(&pool)) {
                return Err(Refused::Said(why));
            }
            let link = self.link_for(program).map_err(Refused::Said)?;
            // Again once its link is had, as a login's is (#3702).
            if let Some(why) = self.pool_of(program).and_then(|pool| self.untrusted(&pool)) {
                return Err(Refused::Said(why));
            }
            fills_secrets(link.version()).map_err(Refused::Said)?;
            let command = Command::FillSecret {
                program: program.to_owned(),
                fill: Box::new(fill),
            };
            match link.call_refused_within(command, AN_ACT_TAKES_AT_MOST) {
                Ok(Answer::Browsed(browsed)) => Ok(*browsed),
                Ok(_) => Err(Refused::Said(
                    "the session host answered a secret fill with something else".into(),
                )),
                Err(refusal)
                    if refusal.code == session::NO_SUCH_CHAT
                        || refusal.code == session::BROWSER_ENDED =>
                {
                    Err(Refused::Gone)
                }
                Err(refusal) => Err(Refused::Said(refusal.why)),
            }
        }

        fn close(&self, program: &str) -> Result<(), String> {
            WindowBrowsers::close(self, program)
        }

        fn stop(&self, program: &str) -> Result<(), String> {
            self.ending_here(program);
            match self.link_for(program)?.call_refused_within(
                Command::Stop {
                    chat: program.to_owned(),
                },
                LINK_WITHIN,
            ) {
                Err(refusal) if refusal.code != session::NO_SUCH_CHAT => Err(refusal.why),
                _ => Ok(()),
            }
        }

        fn note(&self, root: &Path, program: &str, note: &crate::chatbrowsers::Note) {
            WindowBrowsers::note(self, root, program, note);
        }

        fn taken_back(&self, root: &Path, pool: Option<&str>, runner: Option<&str>, program: &str) {
            WindowBrowsers::taken_back(self, root, pool, runner, program);
        }

        fn end_left(&self, root: &Path, pool: Option<&str>, runner: Option<&str>, program: &str) {
            WindowBrowsers::end_left(self, root, pool, runner, program);
        }

        fn driven(&self) -> Result<Vec<String>, String> {
            let mut driven = Vec::new();
            let mut links = vec![self.link()?];
            links.extend(self.pool_links());
            for link in links {
                match link.call(Command::List)? {
                    Answer::Chats(listed) => driven.extend(
                        listed
                            .into_iter()
                            .filter(|one| {
                                one.kind == Some(ProgramKind::Browser) && one.driver.is_some()
                            })
                            .map(|one| one.chat),
                    ),
                    other => {
                        return Err(format!("the session host answered a list with {other:?}"));
                    }
                }
            }
            Ok(driven)
        }
    }

    /// The window's browsers, in its session host: the link they go over, and each project the
    /// window has held for them, by its root, with the browsers it started there. A project is
    /// held on its root's own link, which its chats share (#2178).
    pub(crate) struct WindowBrowsers {
        connection: Arc<Connection>,
        projects: Mutex<HashMap<At, Held>>,
        ended: Ended,
        /// The most browsers the device runs at once (#2023), read at each start, and the lock
        /// one start holds from its count to its start, so two never both take the last.
        budget: Arc<dyn Fn() -> usize + Send + Sync>,
        starting: StartGates,
        /// How many acts of the person's this window sent (#2176): part of each one's id.
        acts: std::sync::atomic::AtomicU64,
        /// Each view the window watches, and whether it is dimmed while its runner's link is
        /// down (#2542).
        dimming: Arc<Mutex<Dimming>>,
        /// Told what the window says of a browser in the event log (#2293).
        says: Says,
        /// Who drives each browser, as the window last said it, by program (#2293).
        logged: Arc<Mutex<HashMap<String, Logged>>>,
        /// Where each browser's note goes to be kept in the host, in the order given (#2025):
        /// one thread sends them, started with the first.
        notes: Mutex<Option<std::sync::mpsc::Sender<Noted>>>,
        /// The browsers this window is ending, by program (#2842): an end it asked for is no
        /// crash.
        closing: Arc<Mutex<std::collections::HashSet<String>>>,
        /// The origin of each browser's page, as its views were last told it, by program
        /// (#2842): what typing into it is said on.
        origins: Arc<Mutex<HashMap<String, Option<String>>>>,
        /// What the window holds each runner browser's frames to, by program (#3297).
        held_to: Arc<Mutex<HashMap<String, LinkFrames>>>,
    }

    /// **What the window holds a runner browser's frames to**, where its pool's are `frames`
    /// (#3297): the more of each of those and the defaults. A runner before 1.49 holds its views
    /// to the defaults, and one since to the pool's, and the window does not know which it
    /// links to, so it draws either and nothing past both.
    fn window_holds(frames: LinkFrames) -> LinkFrames {
        LinkFrames {
            frames: frames.frames.max(LinkFrames::DEFAULT.frames),
            width: frames.width.max(LinkFrames::DEFAULT.width),
        }
    }

    /// **Told what the window says of a browser in the event log** (#2293): the project the
    /// window started it in, where it did, and what it says. Whoever is told writes it; nothing
    /// in it is a key, a value, an address or a page's text.
    pub(crate) type Says = Arc<dyn Fn(Option<&Path>, Said) + Send + Sync + 'static>;

    /// Who drives a browser, as the window last said it in the event log, and whether its
    /// driver typed since (#2293): each change of driver is said once, and the first typing
    /// after it.
    #[derive(Debug, Clone, Copy)]
    struct Logged {
        driver: Drives,
        typed: bool,
    }

    /// What every browser starts as: the agent's, nothing typed.
    const STARTS: Logged = Logged {
        driver: Drives::Agent,
        typed: false,
    };

    /// Told where a browser view stands while the link to the runner it is drawn from comes and
    /// goes (#2542).
    pub(crate) type LinkSaid = Arc<dyn Fn(Reconnection) + Send + Sync + 'static>;

    /// The views the window watches, by the link each rides and its number there, and the links
    /// heard already.
    #[derive(Default)]
    struct Dimming {
        views: HashMap<(u64, u32), Followed>,
        heard: std::collections::HashSet<u64>,
    }

    /// One view: who is told where it stands, and whether it is dimmed now.
    struct Followed {
        tell: LinkSaid,
        dimmed: bool,
    }

    /// A window note on its way to the host: where it goes, the browser, the note.
    type Noted = (
        NotedOn,
        String,
        purlis_session_protocol::session::ProgramNote,
    );

    /// Where a window note goes (#3380): the link of the project at its root on this machine's
    /// host, or the link a runner's browser was started over, which its host relays.
    enum NotedOn {
        Root(PathBuf),
        Relayed(Arc<HostLink>),
    }

    /// Told the program of each browser the window started whose engine ended (#2385), on the
    /// link's own thread: whoever is told does its work elsewhere.
    pub(crate) type Ended = Arc<dyn Fn(String) + Send + Sync + 'static>;

    /// A project the window holds for its browsers: its id, and the browsers started in it.
    struct Held {
        project: String,
        browsers: Vec<String>,
        /// The link the project is held on now.
        link: u64,
        /// The link each browser was started over: a project's link moves on from a draining
        /// runner, and a browser stays where it runs (#4248).
        on: HashMap<String, u64>,
    }

    /// **Where the window holds a project for its browsers** (#2050): its root, on this
    /// machine's session host, or on the runner of the pool its chats run on.
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct At {
        root: PathBuf,
        pool: Option<String>,
        /// The pool's draining runner it is held on, as `<pool>/<runner>` (#8484): a browser a
        /// window before this one left there, reached by that runner's own name. None on the
        /// pool's runner now, and on this machine's host.
        runner: Option<String>,
    }

    impl At {
        /// The name the window reaches the runner by: the draining runner's own, else the
        /// pool's. None on this machine's host.
        fn reached_as(&self) -> Option<&str> {
            self.runner.as_deref().or(self.pool.as_deref())
        }
    }

    impl WindowBrowsers {
        pub(crate) fn new(connection: Arc<Connection>) -> Self {
            WindowBrowsers {
                connection,
                projects: Mutex::new(HashMap::new()),
                ended: Arc::new(|_| {}),
                budget: Arc::new(|| purlis_core::browserlimits::budget_for(None)),
                starting: StartGates::default(),
                dimming: Arc::default(),
                acts: std::sync::atomic::AtomicU64::new(0),
                says: Arc::new(|_, _| {}),
                logged: Arc::default(),
                notes: Mutex::new(None),
                closing: Arc::default(),
                origins: Arc::default(),
                held_to: Arc::default(),
            }
        }

        /// **Keeps `note` as this window's note of browser `program`, of the project at `root`,
        /// in its host** (#2025), on that project's own link: sent after every note given before
        /// it, never waited on. A host before 1.39 keeps none, and is sent none.
        pub(crate) fn note(&self, root: &Path, program: &str, note: &crate::chatbrowsers::Note) {
            let Some(note) = note.kept() else {
                return;
            };
            // A runner's browser's note is kept by this machine's host, which relays it (#3380),
            // on the link it was started over: one that is gone keeps none.
            let on = match self.at_of(program) {
                Some(at) if at.pool.is_some() => match self.link_it_started_over(&at, program) {
                    Some(link) => NotedOn::Relayed(link),
                    None => return,
                },
                _ => NotedOn::Root(root.to_path_buf()),
            };
            let mut notes = lock(&self.notes);
            let sender = notes.get_or_insert_with(|| {
                let (sender, noted) = std::sync::mpsc::channel::<Noted>();
                let connection = Arc::clone(&self.connection);
                let spawned = std::thread::Builder::new()
                    .name("purlis-browser-notes".into())
                    .spawn(move || {
                        for (on, program, note) in noted {
                            // A host before 1.39 keeps no note, and one before 1.102 none of a
                            // browser it relays.
                            let (link, keeps) = match on {
                                NotedOn::Root(root) => (
                                    connection.of_project(&root, LINK_WITHIN),
                                    session::KNOWS_BROWSERS_TAKEN_BACK,
                                ),
                                NotedOn::Relayed(link) => (Ok(link), session::KNOWS_RELAYED_NOTES),
                            };
                            let sent = link.and_then(|link| {
                                if link.version() < keeps {
                                    return Ok(());
                                }
                                link.call(Command::NoteProgram {
                                    program: program.clone(),
                                    note,
                                })
                                .map(|_| ())
                            });
                            if let Err(why) = sent {
                                tracing::warn!(
                                    "purlis: the session host kept no note of browser {program}: \
                                     {why}"
                                );
                            }
                        }
                    });
                if let Err(why) = spawned {
                    tracing::warn!("purlis: browsers' notes cannot be kept in the host: {why}");
                }
                sender
            });
            let _ = sender.send((on, program.to_owned(), note));
        }

        /// **Browser `program`, left in the host by a window before this one, is this window's
        /// again** in the project at `root` (#2025), on the runner of `pool` where one is named
        /// (#3380), or on its draining `runner` where it runs on one (#8484): listed among the
        /// browsers started there, and its end told as for one it started.
        pub(crate) fn taken_back(
            &self,
            root: &Path,
            pool: Option<&str>,
            runner: Option<&str>,
            program: &str,
        ) {
            let at = At {
                root: root.to_path_buf(),
                pool: pool.map(str::to_owned),
                runner: runner.filter(|_| pool.is_some()).map(str::to_owned),
            };
            let link = match self.held(&at) {
                Ok((link, _)) => link,
                Err(why) => {
                    tracing::warn!("purlis: browser {program} could not be taken back: {why}");
                    return;
                }
            };
            self.follow_its_end(&link, root, program);
            if let Some(held) = self.projects().get_mut(&at)
                && !held.browsers.iter().any(|one| one == program)
            {
                held.browsers.push(program.to_owned());
                held.on.insert(program.to_owned(), link.id());
            }
            // Who drives it, as the host holds the lease: kept, not said again.
            self.seed_from_the_host(&link, program);
        }

        /// Its end, as the host says it, told to whoever is told (#2385).
        /// An end this window did not ask for is said as a crash (#2842), in the project at
        /// `root`.
        fn follow_its_end(&self, link: &HostLink, root: &Path, program: &str) {
            let ended = Arc::clone(&self.ended);
            let logged = Arc::clone(&self.logged);
            let closing = Arc::clone(&self.closing);
            let origins = Arc::clone(&self.origins);
            let held_to = Arc::clone(&self.held_to);
            let says = Arc::clone(&self.says);
            let started_in = root.to_path_buf();
            let named = program.to_owned();
            link.when_it_ends(
                program,
                Box::new(move |ending| {
                    lock(&logged).remove(&named);
                    lock(&origins).remove(&named);
                    lock(&held_to).remove(&named);
                    // Who ended it and why is in the session host's own line (#2745).
                    tracing::info!("{}", ended_said(&named, &ending));
                    // An end this window did not ask for is a crash (#2842): said off the
                    // link's thread, before its chat lets go of it.
                    if !lock(&closing).remove(&named) {
                        let crashed = Said::Crashed {
                            browser: named.clone(),
                        };
                        let said = std::thread::Builder::new()
                            .name("purlis-browser-crashed".into())
                            .spawn(move || says(Some(&started_in), crashed));
                        if let Err(why) = said {
                            tracing::warn!(
                                "purlis: a browser's crash was not written to the event log \
                                 ({why})"
                            );
                        }
                    }
                    ended(named);
                }),
            );
        }

        /// **`says` is told who drives each browser and that someone typed, never what**
        /// (#2293), for the event log: the person taking a browser over and handing it back,
        /// purlis performing a login, and the first key the person or purlis types while
        /// driving.
        pub(crate) fn saying(self, says: Says) -> Self {
            WindowBrowsers { says, ..self }
        }

        /// The project the window started `program` in, where it did.
        fn root_of(&self, program: &str) -> Option<PathBuf> {
            self.at_of(program).map(|at| at.root)
        }

        /// Where the window started `program`, where it did.
        fn at_of(&self, program: &str) -> Option<At> {
            self.projects()
                .iter()
                .find(|(_, held)| held.browsers.iter().any(|one| one == program))
                .map(|(at, _)| at.clone())
        }

        /// **Why pool `pool`'s runners are trusted with no browser and no login** (D-2050-27): a
        /// chat ran, or may have run, on one of them without the sandbox, as this machine keeps
        /// it or this window holds it. None where none did.
        fn untrusted(&self, pool: &str) -> Option<String> {
            let config = self.connection.runners_config();
            let kept = config
                .as_ref()
                .is_some_and(|config| purlis_core::runnertaint::pool_ran_unsandboxed(config, pool));
            (kept || self.connection.untrusts(pool))
                .then(|| purlis_core::runnertaint::refused_on(config.as_deref(), pool))
        }

        /// **Ends every browser the window started on pool `pool`** (D-2050-28), once a chat ran,
        /// or may have run, there without the sandbox: the runner's host clears each one's data
        /// folder as it ends. Answers how many it ended.
        pub(crate) fn end_on(&self, pool: &str) -> usize {
            self.end_each_on(pool, None).stopped
        }

        /// **Ends every browser the window started on pool `pool`, which the person forgot**
        /// (#7187 item 6): each is stopped on its machine where that answers, and said closed by
        /// the person, never crashed; one the machine did not answer for stays running there,
        /// and is counted as `left`. Done before the pool's links end.
        pub(crate) fn end_on_forgotten(&self, pool: &str) -> Forgotten {
            self.pool_gone(pool);
            self.end_each_on(pool, Some(Closer::Person))
        }

        /// **Pool `pool` is removed or forgotten here**: its engine's start gate goes with the
        /// last pool on it. Only a pool that goes keeps no gate: one that goes on keeps it, so a
        /// start in progress and the next are counted together.
        pub(crate) fn pool_gone(&self, pool: &str) {
            self.starting.forget(pool);
        }

        fn end_each_on(&self, pool: &str, closer: Option<Closer>) -> Forgotten {
            let programs: Vec<String> = self
                .projects()
                .iter()
                .filter(|(at, _)| at.pool.as_deref() == Some(pool))
                .flat_map(|(_, held)| held.browsers.clone())
                .collect();
            let mut ended = Forgotten::default();
            for program in &programs {
                match self.closing_then_saying(program, closer, |window| window.close(program)) {
                    Ok(()) => ended.stopped += 1,
                    Err(why) => {
                        tracing::warn!(
                            "purlis: a browser on pool {pool}'s runner was not ended: {why}"
                        );
                        ended.left += 1;
                    }
                }
            }
            ended
        }

        /// **The pool whose runner `program` runs on** (#2050), where the window started it on
        /// one: what its view's chip names as its device.
        pub(crate) fn pool_of(&self, program: &str) -> Option<String> {
            self.at_of(program).and_then(|at| at.pool)
        }

        /// **The link every command about `program` goes over** (#2050): the window's own, or,
        /// for a browser the window started on a pool's runner, the link its project is held on
        /// there, which the window's host relays to the runner.
        fn link_for(&self, program: &str) -> Result<Arc<HostLink>, String> {
            match self.at_of(program) {
                Some(at) if at.pool.is_some() => match self.link_it_started_over(&at, program) {
                    Some(link) => Ok(link),
                    None => self.link_at(&at, LINK_WITHIN),
                },
                _ => self.link(),
            }
        }

        /// The link browser `program` of the project at `at` on a pool was started over, while it
        /// is open (#4248).
        fn link_it_started_over(&self, at: &At, program: &str) -> Option<Arc<HostLink>> {
            let on = *self.projects().get(at)?.on.get(program)?;
            self.links_reaching(at)
                .into_iter()
                .find(|link| link.id() == on)
        }

        /// Every link open now for the project at `at` on a pool: those under the name the window
        /// reaches its runner by, and, on a draining runner, each under the pool's own name that
        /// reached it (#8506). A host routing moved off a runner that began to drain during the
        /// put back keeps its link to that runner under the pool's name, and a link under the
        /// runner's own would be refused it (#4271).
        fn links_reaching(&self, at: &At) -> Vec<Arc<HostLink>> {
            let Some(reached_as) = at.reached_as() else {
                return Vec::new();
            };
            let mut links = self.connection.to_a_pool(reached_as).links_open(&at.root);
            // A chat's fresh runner never drains, and is reached by its own name alone (#4569).
            if let (Some(pool), Some((_, runner))) = (
                at.pool.as_deref(),
                at.runner
                    .as_deref()
                    .and_then(|named| named.split_once('/'))
                    .filter(|(_, runner)| !runner.starts_with("fresh-")),
            ) {
                links.extend(
                    self.connection
                        .to_a_pool(pool)
                        .links_open(&at.root)
                        .into_iter()
                        .filter(|link| link.reached_runner() == Some(runner)),
                );
            }
            links
        }

        /// The link the project at `at` is held on, waiting at most `within`: its root's own on
        /// this machine's host, or the one its host relays to the pool's runner (#2050). On a
        /// draining runner, one open to it already, under either name, before one is dialled
        /// (#8506).
        fn link_at(&self, at: &At, within: Duration) -> Result<Arc<HostLink>, String> {
            let Some(reached_as) = at.reached_as() else {
                return self.connection.of_project(&at.root, within);
            };
            if at.runner.is_some()
                && let Some(link) = self.links_reaching(at).into_iter().next()
            {
                return Ok(link);
            }
            self.connection
                .to_a_pool(reached_as)
                .of_project(&at.root, within)
        }

        /// The link of each pool the window started a browser on that is open now: a runner
        /// not reached now has nothing this window can list there.
        fn pool_links(&self) -> Vec<Arc<HostLink>> {
            let pools: Vec<At> = self
                .projects()
                .iter()
                .filter(|(at, held)| at.pool.is_some() && !held.browsers.is_empty())
                .map(|(at, _)| at.clone())
                .collect();
            pools
                .iter()
                .flat_map(|at| self.links_reaching(at))
                // A link left on a draining runner under the pool's name reaches it for both.
                .fold(Vec::new(), |mut links: Vec<Arc<HostLink>>, link| {
                    if !links.iter().any(|one| one.id() == link.id()) {
                        links.push(link);
                    }
                    links
                })
        }

        /// **Who drives `program`, as the host lists it**, kept where this window has not said
        /// it yet: the person's take-over a window before this one said. Kept, not said again.
        fn seed_from_the_host(&self, link: &HostLink, program: &str) {
            if lock(&self.logged).contains_key(program) {
                return;
            }
            let person = matches!(
                link.call(Command::List),
                Ok(Answer::Chats(listed)) if listed.iter().any(|one| {
                    one.chat == program && one.driver == Some(Driver::Person)
                })
            );
            if person {
                lock(&self.logged)
                    .entry(program.to_owned())
                    .or_insert(Logged {
                        driver: Drives::Person,
                        typed: false,
                    });
            }
        }

        /// Who drives `program`, as the window last said it.
        fn driver_said(&self, program: &str) -> Drives {
            lock(&self.logged)
                .get(program)
                .map_or(Drives::Agent, |logged| logged.driver)
        }

        /// **`driver` drives `program` now** (#2293): said where the window did not say so last.
        fn drove(&self, program: &str, driver: Drives) {
            {
                let mut logged = lock(&self.logged);
                let now = logged.entry(program.to_owned()).or_insert(STARTS);
                if now.driver == driver {
                    return;
                }
                *now = Logged {
                    driver,
                    typed: false,
                };
            }
            self.say(Said::DriverChanged {
                browser: program.to_owned(),
                driver,
            });
        }

        /// **`by` typed into `program`, which it drives** (#2293): said once for each stretch it
        /// drives, never what; on the origin of its page (#2842), where it is known: `on`, or
        /// what its views were last told.
        fn typed(&self, program: &str, by: Typist, on: Option<String>) {
            {
                let mut logged = lock(&self.logged);
                let now = logged.entry(program.to_owned()).or_insert(STARTS);
                if now.typed {
                    return;
                }
                now.typed = true;
            }
            let origin = on.or_else(|| lock(&self.origins).get(program).cloned().flatten());
            self.say(Said::Typed {
                browser: program.to_owned(),
                by,
                origin,
            });
        }

        /// **This window ends `program`** (#2842): its end, when the host tells it, is no crash.
        /// Whether it was not marked so before. The one place a program is marked.
        fn ending_here(&self, program: &str) -> bool {
            lock(&self.closing).insert(program.to_owned())
        }

        /// **`by` closes `program`** (#2842): said once, and its end is no crash.
        pub(crate) fn closed_by(&self, program: &str, by: Closer) {
            if !self.ending_here(program) {
                return;
            }
            self.say(Said::Closed {
                browser: program.to_owned(),
                by,
            });
        }

        fn say(&self, said: Said) {
            let root = self.root_of(said.browser());
            (self.says)(root.as_deref(), said);
        }

        /// **Runs `close` of `program`, and says `closer` closed it only once it has**
        /// (#7187 item 6): a close the machine did not answer for says nothing, and leaves the
        /// browser unmarked, so what later ends it is told as it is. Its project is read before
        /// `close`, which lets go of the window's hold on it.
        pub(crate) fn closing_then_saying(
            &self,
            program: &str,
            closer: Option<Closer>,
            close: impl FnOnce(&Self) -> Result<(), String>,
        ) -> Result<(), String> {
            let root = self.root_of(program);
            let first = !lock(&self.closing).contains(program);
            let closed = close(self);
            match (&closed, closer) {
                (Ok(()), Some(by)) if first => (self.says)(
                    root.as_deref(),
                    Said::Closed {
                        browser: program.to_owned(),
                        by,
                    },
                ),
                (Err(_), _) if first => {
                    lock(&self.closing).remove(program);
                }
                _ => {}
            }
            closed
        }

        /// **At most `budget` browsers run on this device at once** (#2023): every browser the
        /// session host runs counts, whoever started it.
        #[cfg(test)]
        pub(crate) fn budgeted(self, budget: usize) -> Self {
            self.budgeted_by(Arc::new(move || budget))
        }

        /// **At most what `budget` reads at each start** (#2023): the person's setting over the
        /// budget this device's memory gives.
        pub(crate) fn budgeted_by(self, budget: Arc<dyn Fn() -> usize + Send + Sync>) -> Self {
            WindowBrowsers { budget, ..self }
        }

        /// **`ended` is told each browser this window starts whose engine ends** (#2385): a
        /// crash, the host stopping it, the host itself ending. The host's word of a program's
        /// end tells it, so nothing waits for the browser's next act.
        pub(crate) fn telling_ended(self, ended: Ended) -> Self {
            WindowBrowsers { ended, ..self }
        }

        pub(crate) fn link(&self) -> Result<Arc<HostLink>, String> {
            self.connection.wait(LINK_WITHIN)
        }

        /// The project at `at`'s own link, with the project held on it, and the project's id.
        /// On a pool's runner it is the link the project's chats there are held on, and the
        /// runner holds it where it keeps its projects (#2050).
        fn held(&self, at: &At) -> Result<(Arc<HostLink>, String), String> {
            let link = self.link_at(at, LINK_WITHIN)?;
            let mut projects = self.projects();
            // A project on a pool is held again on the link it moved on to (#4248).
            if let Some(held) = projects.get(at)
                && (at.pool.is_none() || held.link == link.id())
            {
                return Ok((link, held.project.clone()));
            }
            let project =
                purlis_core::scaffold::planefile::id_to_hold_by(&at.root).map_err(|why| {
                    format!("this project has no id the session host can name it by: {why}")
                })?;
            link.call(Command::HoldProject {
                project: project.clone(),
                project_path: match &at.pool {
                    Some(_) => String::new(),
                    None => at.root.display().to_string(),
                },
            })?;
            let held = projects.entry(at.clone()).or_insert_with(|| Held {
                project: project.clone(),
                browsers: Vec::new(),
                link: link.id(),
                on: HashMap::new(),
            });
            held.link = link.id();
            Ok((link, project))
        }

        /// Starts a browser in the project at `root` reaching nothing listed, and answers its
        /// id: what a test of the window's browsers starts.
        #[cfg(test)]
        pub(crate) fn open(&self, root: &Path) -> Result<String, String> {
            self.open_for_the_person(root, None)
        }

        /// **Starts a browser the person opens** in the project at `root`, reaching `reach`
        /// (#2176), and answers its id, or why it did not start in the person's words.
        pub(crate) fn open_for_the_person(
            &self,
            root: &Path,
            reach: Option<BrowserReach>,
        ) -> Result<String, String> {
            self.open_reaching(root, reach, None)
                // The person's own browser opened (#2842): a chat's says so as its chat takes it.
                .inspect(|program| {
                    self.say(Said::Opened {
                        browser: program.clone(),
                    })
                })
                .map_err(|not| match not {
                    NotStarted::Full { most } => purlis_core::browserlimits::device_full_told(most),
                    NotStarted::NoSandbox => {
                        crate::enginesandbox::refused_on(None);
                        crate::enginesandbox::NOT_STARTED_FOR_THE_PERSON.to_owned()
                    }
                    NotStarted::Cancelled => {
                        crate::enginedownload::CANCELLED_FOR_THE_PERSON.to_owned()
                    }
                    NotStarted::Failed(why) => why,
                })
        }

        /// Starts a browser in the project at `root` reaching `reach` (#2013), or with none,
        /// nothing listed and every site new to the project refused; opened from the kept login
        /// `kept` where one is named (#2021); answers its id. Refused where the device runs its
        /// budget of browsers already (#2023): the session host holds every client to it and
        /// refuses a start past it `device_full` (1.32, #2611); this window's own count first
        /// keeps its starts within it on a host before 1.32.
        pub(crate) fn open_reaching(
            &self,
            root: &Path,
            reach: Option<BrowserReach>,
            kept: Option<purlis_session_protocol::browsing::KeptLogin>,
        ) -> Result<String, NotStarted> {
            self.open_on(root, None, reach, kept)
        }

        /// [`Self::open_reaching`], on the runner of `pool` where one is named (#2050): a runner
        /// chat's browser runs on its runner, beside it. It is never opened from a kept login
        /// there, which stays on this device.
        pub(crate) fn open_on(
            &self,
            root: &Path,
            pool: Option<&str>,
            reach: Option<BrowserReach>,
            kept: Option<purlis_session_protocol::browsing::KeptLogin>,
        ) -> Result<String, NotStarted> {
            let at = At {
                root: root.to_path_buf(),
                pool: pool.map(str::to_owned),
                runner: None,
            };
            let kept = kept.filter(|_| at.pool.is_none());
            // No browser starts on a runner a chat ran on without the sandbox (D-2050-27).
            if let Some(why) = at.pool.as_deref().and_then(|pool| self.untrusted(pool)) {
                return Err(NotStarted::Failed(why));
            }
            let (link, project) = self.held(&at).map_err(NotStarted::Failed)?;
            // Again once held: the hold takes back what the runner still runs, which may leave
            // it untrusted (#3702).
            if let Some(why) = at.pool.as_deref().and_then(|pool| self.untrusted(pool)) {
                return Err(NotStarted::Failed(why));
            }
            // Named here: it is what a start waiting for its turn is shown by, and what its
            // engine download is told of (#2207).
            let named = purlis_core::browsers::a_browsers_id();
            // One count at a time on this runner's host, whose budget it is; starts on other
            // runners go on at once (#7187 item 8). Held for the count alone: what this start
            // adds is held as a slot until it has answered, so a long engine download keeps the
            // next start waiting for nothing.
            let gate = self.starting.of(at.pool.as_deref(), || {
                engine_of(
                    self.connection.runners_config().as_deref(),
                    at.pool.as_deref().unwrap_or_default(),
                )
            });
            let (budget, _slot) = {
                let _counting = gate.turn(|| crate::enginedownload::here().queued(&named));
                // Whether it was cancelled as it waited, which it learns as it has the turn.
                if crate::enginedownload::here().dequeued(&named) {
                    return Err(NotStarted::Cancelled);
                }
                let running = match link.call(Command::List).map_err(NotStarted::Failed)? {
                    Answer::Chats(listed) => listed
                        .iter()
                        .filter(|one| {
                            one.kind == Some(ProgramKind::Browser) && one.state != "ended"
                        })
                        .count(),
                    other => {
                        return Err(NotStarted::Failed(format!(
                            "the session host answered a list with {other:?}"
                        )));
                    }
                };
                let budget = (self.budget)();
                let Some(slot) = gate.room_for_one_more(running, budget) else {
                    return Err(NotStarted::Full { most: budget });
                };
                (budget, slot)
            };
            // So the engine download this window is told of is known to be this start's, and
            // waited for as long as the download may take (#2207).
            // Waited on before it is asked for, so no word of its download comes too early.
            crate::enginedownload::here().started(&named);
            // On a pool's runner, its views over the link are held to the pool's own frames
            // (#3297).
            let link_frames = at.pool.as_deref().map(purlis_core::runners::link_frames_of);
            let start = Command::StartProgram(Box::new(StartProgram {
                program: Some(named.clone()),
                reach,
                kept,
                link_frames,
                ..StartProgram::of(project, ProgramKind::Browser)
            }));
            // The host's first start downloads the engine inside it: waited for as long as that
            // may take, not the 30 seconds any other answer gets.
            let answered =
                link.call_refused_within(start, purlis_core::browsers::A_START_TAKES_AT_MOST);
            crate::enginedownload::here().finished(&named);
            match answered.map_err(|refused| not_started(refused, budget))? {
                Answer::ProgramStarted { program, .. } => {
                    if let Some(frames) = link_frames {
                        lock(&self.held_to).insert(program.clone(), window_holds(frames));
                    }
                    self.follow_its_end(&link, root, &program);
                    if let Some(held) = self.projects().get_mut(&at) {
                        held.browsers.push(program.clone());
                        held.on.insert(program.clone(), link.id());
                    }
                    Ok(program)
                }
                other => Err(NotStarted::Failed(format!(
                    "the session host answered a browser's start with {other:?}"
                ))),
            }
        }

        /// Attaches a view of `program` as `role`, its whole frames handed to `frames`, its
        /// page's origin to `origins` (#2300), what its page is to `pages` (#6938), and
        /// `link_said` told where it stands while the link to the runner it is drawn from is
        /// down and back (#2542).
        pub(crate) fn watch(
            &self,
            program: &str,
            role: BrowserViewRole,
            frames: FrameSink,
            origins: OriginSink,
            pages: crate::hostedsessions::PageSink,
            link_said: LinkSaid,
        ) -> Result<BrowserWatching, String> {
            let link = self.link_for(program)?;
            let role = match role {
                BrowserViewRole::Focused => ViewRole::Focused,
                BrowserViewRole::Thumbnail => ViewRole::Thumbnail,
            };
            let attached = match link.call(Command::AttachView {
                program: program.to_owned(),
                kind: ViewKind::Browser,
                role: Some(role),
                rate: None,
                history: None,
            })? {
                Answer::Attached(attached) => attached,
                other => {
                    return Err(format!(
                        "the session host answered a browser view with {other:?}"
                    ));
                }
            };
            // Followed before it draws, so its first frame finds it.
            self.follow(&link, attached.view, link_said);
            // A runner's browser is held to the link's frames by the window too (#2050, #3297).
            // A browser this window did not start (one taken back, #3380) is held to its pool's
            // limits as this machine keeps them now.
            let held = self.pool_of(program).map(|pool| {
                lock(&self.held_to)
                    .get(program)
                    .copied()
                    .unwrap_or_else(|| window_holds(purlis_core::runners::link_frames_of(&pool)))
            });
            // Where its page is, kept for what typing into it is said on (#2842).
            let kept = Arc::clone(&self.origins);
            let of = program.to_owned();
            let mut origins = origins;
            let origins: crate::hostedsessions::OriginSink = Box::new(move |origin| {
                lock(&kept).insert(of.clone(), origin.clone());
                origins(origin);
            });
            link.draw_frames(attached.view, program, frames, origins, Some(pages), held);
            // The lease is the host's: a view opened again says whether the person still drives.
            let person_drives = matches!(
                link.call(Command::List),
                Ok(Answer::Chats(listed)) if listed.iter().any(|one| {
                    one.chat == program && one.driver == Some(Driver::Person)
                })
            );
            // The person still drives it, as a window before this one said: kept, not said
            // again.
            if person_drives && self.driver_said(program) != Drives::Person {
                lock(&self.logged).insert(
                    program.to_owned(),
                    Logged {
                        driver: Drives::Person,
                        typed: false,
                    },
                );
            }
            Ok(BrowserWatching {
                view: attached.view,
                width: attached.cols,
                height: attached.rows,
                person_drives,
                pool: self.pool_of(program),
            })
        }

        /// **The person cancels the engine's download for `program`'s start** (#2207): nothing
        /// of it is kept, and the start is refused in words that say so.
        pub(crate) fn cancel_download(&self, program: &str) -> Result<(), String> {
            // A start still waiting for its runner's turn has no download to cancel: it is
            // refused as it gets its turn.
            if crate::enginedownload::here().cancel_queued(program) {
                return Ok(());
            }
            self.link_for(program)?
                .call(Command::CancelEngineDownload {
                    program: program.to_owned(),
                })
                .map(|_| ())
        }

        /// The person takes `program` over (#2014): the chat's acts are refused until they
        /// hand it back, and one in flight is cut.
        pub(crate) fn take_over(&self, program: &str) -> Result<(), String> {
            self.link_for(program)?.call(Command::TakeOver {
                program: program.to_owned(),
            })?;
            self.drove(program, Drives::Person);
            Ok(())
        }

        /// The person hands `program` back to its chat (#2014).
        pub(crate) fn hand_back(&self, program: &str) -> Result<(), String> {
            self.link_for(program)?.call(Command::HandBack {
                program: program.to_owned(),
            })?;
            self.drove(program, Drives::Agent);
            Ok(())
        }

        /// One event of the person's in `program`, which they drive (#2014).
        pub(crate) fn input(
            &self,
            program: &str,
            input: BrowserInput,
        ) -> Result<InputOutcome, String> {
            // A key pressed is typing, whatever it was: only that is said (#2293).
            let keyed = matches!(
                &input,
                BrowserInput::Key {
                    action: KeyAct::Down,
                    ..
                }
            );
            let Some(input) = input.wire() else {
                return Ok(InputOutcome::Missed);
            };
            let link = self.link_for(program)?;
            // A host before 1.90 takes no step through a page's history (#6938), and one before
            // 1.91 no pick of a page to watch (#6989).
            if matches!(
                input,
                purlis_session_protocol::browsing::Input::Navigate { .. }
            ) && link.version() < session::KNOWS_PAGES_SHOWN
            {
                return Ok(InputOutcome::Refused {
                    why: crate::browsers::OLD_HOST_NO_STEPS.to_owned(),
                });
            }
            if matches!(
                input,
                purlis_session_protocol::browsing::Input::Watch { .. }
            ) && link.version() < session::KNOWS_PAGES_LISTED
            {
                return Ok(InputOutcome::Refused {
                    why: crate::browsers::OLD_HOST_NO_WATCH.to_owned(),
                });
            }
            let sent = link.call_refused_within(
                Command::BrowserInput {
                    program: program.to_owned(),
                    input,
                },
                LINK_WITHIN,
            );
            Ok(match sent {
                Ok(_) => {
                    if keyed {
                        self.typed(program, Typist::Person, None);
                    }
                    InputOutcome::Taken
                }
                Err(refusal) if refusal.code == session::INPUT_MISSED => InputOutcome::Missed,
                Err(refusal) => InputOutcome::Refused { why: refusal.why },
            })
        }

        /// **The person sends `program` to `address`** (#2176), an http or https address read
        /// before ([`purlis_core::browsers::typed`]), the browser reaching `reach` from then on.
        /// It is judged as an address the agent writes is: a site new to the project is held
        /// back, and the answer names it. A browser the person drives is handed back first,
        /// since a browser takes an address only from its driver's lane; their next click takes
        /// it over again. The current page goes there, or a new one where it has none.
        pub(crate) fn go(
            &self,
            program: &str,
            address: &str,
            reach: &BrowserReach,
        ) -> Result<Went, String> {
            let link = self.link_for(program)?;
            match link.call_refused_within(
                Command::HandBack {
                    program: program.to_owned(),
                },
                LINK_WITHIN,
            ) {
                Err(refusal) if refusal.code == session::NO_SUCH_CHAT => {
                    return Err(GONE.to_owned());
                }
                Ok(_) => self.drove(program, Drives::Agent),
                // Not driven by the person: nothing to hand back.
                Err(_) => {}
            }
            let act = |act: Act| -> Result<Browsed, String> {
                let command = Command::Browse {
                    program: program.to_owned(),
                    call_id: self.call_id(),
                    act,
                    reach: Some(reach.clone()),
                };
                match link.call_refused_within(command, AN_ACT_TAKES_AT_MOST) {
                    Ok(Answer::Browsed(browsed)) => Ok(*browsed),
                    Ok(other) => Err(format!(
                        "the session host answered a browser's act with {other:?}"
                    )),
                    Err(refusal)
                        if refusal.code == session::NO_SUCH_CHAT
                            || refusal.code == session::BROWSER_ENDED =>
                    {
                        Err(GONE.to_owned())
                    }
                    Err(refusal) => Err(refusal.why),
                }
            };
            let current = act(Act::Pages)?
                .pages
                .into_iter()
                .find(|page| page.current)
                .map(|page| page.page);
            let address = address.to_owned();
            let browsed = match current {
                Some(page) => act(Act::Navigate {
                    page: Some(page),
                    address,
                })?,
                None => act(Act::Open { address })?,
            };
            Ok(if browsed.asked.is_empty() {
                Went::Went {
                    address: browsed
                        .page
                        .map(|page| page.address)
                        .or_else(|| browsed.opened.last().map(|page| page.address.clone())),
                }
            } else {
                Went::Asks {
                    sites: browsed.asked,
                    answers: Vec::new(),
                }
            })
        }

        /// An id for one of the person's acts no other act of this window's has, nor one of
        /// an earlier window's on a browser it reattached: the host answers a repeated id as a
        /// retry, doing nothing again.
        fn call_id(&self) -> String {
            let n = self.acts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            format!("person-{since}-{n}")
        }

        /// **The person opens `program`'s DevTools** (#2028), their front end `width` by
        /// `height`, or sizes them where they are open: while they drive it, and only for a
        /// browser on this device. A runner's browser has no DevTools here.
        pub(crate) fn inspect(&self, program: &str, width: u16, height: u16) -> Result<(), String> {
            if self.pool_of(program).is_some() {
                return Err(crate::browsers::NOT_ON_A_RUNNER.to_owned());
            }
            self.link_for(program)?
                .call(Command::Inspect {
                    program: program.to_owned(),
                    width,
                    height,
                })
                .map(|_| ())
        }

        /// Attaches a view of `program`'s open DevTools (#2028), its whole frames handed to
        /// `frames`: the size they are drawn at, and the view's number.
        pub(crate) fn watch_inspector(
            &self,
            program: &str,
            frames: FrameSink,
            closed: crate::hostedsessions::ClosedSink,
        ) -> Result<BrowserWatching, String> {
            if self.pool_of(program).is_some() {
                return Err(crate::browsers::NOT_ON_A_RUNNER.to_owned());
            }
            let link = self.link_for(program)?;
            let attached = match link.call(Command::AttachView {
                program: program.to_owned(),
                kind: ViewKind::Inspector,
                role: Some(ViewRole::Focused),
                rate: None,
                history: None,
            })? {
                Answer::Attached(attached) => attached,
                other => {
                    return Err(format!(
                        "the session host answered a DevTools view with {other:?}"
                    ));
                }
            };
            link.draw_devtools_frames(attached.view, frames, closed);
            Ok(BrowserWatching {
                view: attached.view,
                width: attached.cols,
                height: attached.rows,
                person_drives: true,
                pool: None,
            })
        }

        /// One event of the person's into `program`'s open DevTools (#2028). What they type
        /// there is the person's typing: said as typing, never what it was.
        pub(crate) fn inspector_input(
            &self,
            program: &str,
            input: BrowserInput,
        ) -> Result<InputOutcome, String> {
            let keyed = matches!(
                &input,
                BrowserInput::Key {
                    action: KeyAct::Down,
                    ..
                }
            );
            let Some(input) = input.wire() else {
                return Ok(InputOutcome::Missed);
            };
            let sent = self.link_for(program)?.call_refused_within(
                Command::InspectorInput {
                    program: program.to_owned(),
                    input,
                },
                LINK_WITHIN,
            );
            Ok(match sent {
                Ok(_) => {
                    if keyed {
                        self.typed(program, Typist::Person, None);
                    }
                    InputOutcome::Taken
                }
                Err(refusal) if refusal.code == session::INPUT_MISSED => InputOutcome::Missed,
                Err(refusal) => InputOutcome::Refused { why: refusal.why },
            })
        }

        /// The person sets `program`'s pages to `width` by `height` CSS pixels (#2014).
        pub(crate) fn size(&self, program: &str, width: u16, height: u16) -> Result<(), String> {
            self.link_for(program)?
                .call(Command::SizeBrowser {
                    program: program.to_owned(),
                    width,
                    height,
                })
                .map(|_| ())
        }

        /// Closes view `view` of `program`: its frames stop with the last view.
        pub(crate) fn unwatch(&self, program: &str, view: u32) -> Result<(), String> {
            let link = self.link_for(program)?;
            lock(&self.dimming).views.remove(&(link.id(), view));
            link.undraw(view);
            link.call(Command::DetachView {
                program: program.to_owned(),
                view,
            })
            .map(|_| ())
        }

        /// View `view` on `link` is told where it stands as `link` hears of its runner, from
        /// now on (#2542).
        fn follow(&self, link: &HostLink, view: u32, tell: LinkSaid) {
            let id = link.id();
            let first = {
                let mut dimming = lock(&self.dimming);
                // A view on a link the window's has replaced ended with that link.
                dimming.views.retain(|(on, _), _| *on == id);
                dimming.views.insert(
                    (id, view),
                    Followed {
                        tell,
                        dimmed: false,
                    },
                );
                dimming.heard.insert(id)
            };
            if first {
                let dimming = Arc::clone(&self.dimming);
                link.when_reconnecting(Arc::new(move |heard| hear(&dimming, id, heard)));
            }
        }

        /// What link `link` heard of the runner its views are drawn from (#2542).
        #[cfg(test)]
        pub(crate) fn heard(&self, link: u64, heard: Reconnect) {
            hear(&self.dimming, link, heard);
        }

        fn projects(&self) -> std::sync::MutexGuard<'_, HashMap<At, Held>> {
            self.projects.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Whether `program` is a browser this window started in the project at `root` (#2022).
        pub(crate) fn started_in(&self, root: &Path, program: &str) -> bool {
            self.at_of(program).is_some_and(|at| at.root == root)
        }

        /// Ends `program` and forgets it.
        pub(crate) fn close(&self, program: &str) -> Result<(), String> {
            // Its end, when the host tells it, is no crash (#2842).
            self.ending_here(program);
            // Forgotten only once the host has ended it: one it could not be told of stays
            // listed, so letting go of its project and Stop all still end it.
            let closed = self.link_for(program)?.call_refused_within(
                Command::Close {
                    program: program.to_owned(),
                },
                LINK_WITHIN,
            );
            match closed {
                // Gone already: there is nothing left to end.
                Err(refusal) if refusal.code == session::NO_SUCH_CHAT => {}
                Err(refusal) => return Err(refusal.why),
                Ok(_) => {}
            }
            for held in self.projects().values_mut() {
                held.browsers.retain(|one| one != program);
            }
            lock(&self.logged).remove(program);
            Ok(())
        }

        /// **Ends browser `program`, left in the host by a window before this one and taken back
        /// by nothing** (#2025), in the project at `root`, on the runner of `pool` where one is
        /// named (#3380, #4434), or on its draining `runner` (#8484): closed over the link the
        /// project is held on there, or stopped by its id where a close did not end it. Its end
        /// is never followed: it was never listed.
        pub(crate) fn end_left(
            &self,
            root: &Path,
            pool: Option<&str>,
            runner: Option<&str>,
            program: &str,
        ) {
            let Some(pool) = pool else {
                if self.close(program).is_err() {
                    let _ = crate::chatbrowsers::Driver::stop(self, program);
                }
                return;
            };
            let at = At {
                root: root.to_path_buf(),
                pool: Some(pool.to_owned()),
                runner: runner.map(str::to_owned),
            };
            let ended = self.link_at(&at, LINK_WITHIN).and_then(|link| {
                let end = |command| match link.call_refused_within(command, LINK_WITHIN) {
                    Err(refusal) if refusal.code != session::NO_SUCH_CHAT => Err(refusal.why),
                    _ => Ok(()),
                };
                end(Command::Close {
                    program: program.to_owned(),
                })
                .or_else(|_| {
                    end(Command::Stop {
                        chat: program.to_owned(),
                    })
                })
            });
            if let Err(why) = ended {
                tracing::warn!(
                    "purlis: browser {program}, left on {}, could not be ended: {why}",
                    runner.map_or_else(
                        || format!("pool {pool}'s runner"),
                        |runner| format!("pool {pool}'s draining runner {runner}")
                    )
                );
            }
        }

        /// The project at `root` is let go of (#2012): every browser the window started in it is
        /// ended, and the window's hold on it let go of. Answers how many browsers it ended.
        pub(crate) fn let_go(&self, root: &Path) -> usize {
            let held: Vec<(At, Held)> = {
                let mut projects = self.projects();
                let ats: Vec<At> = projects
                    .keys()
                    .filter(|at| at.root == root)
                    .cloned()
                    .collect();
                ats.into_iter()
                    .filter_map(|at| projects.remove(&at).map(|held| (at, held)))
                    .collect()
            };
            let mut ended = 0;
            for (at, held) in held {
                let links = self.links_reaching(&at);
                let Some(link) = self
                    .link_at(&at, Duration::ZERO)
                    .ok()
                    .or_else(|| links.first().cloned())
                else {
                    continue;
                };
                ended += held
                    .browsers
                    .into_iter()
                    .filter(|program| {
                        // The person let go of the project it was in (#2842).
                        self.closed_by(program, Closer::Person);
                        let over = held
                            .on
                            .get(program)
                            .and_then(|on| links.iter().find(|one| one.id() == *on))
                            .unwrap_or(&link);
                        over.call(Command::Close {
                            program: program.clone(),
                        })
                        .is_ok()
                    })
                    .count();
                for left in links.iter().filter(|one| one.id() != link.id()) {
                    left.send(Command::LetGoOfProject {
                        project: held.project.clone(),
                    });
                }
                if let Err(why) = link.call(Command::LetGoOfProject {
                    project: held.project,
                }) {
                    tracing::warn!(
                        "purlis: the session host kept a project its browsers left: {why}"
                    );
                }
            }
            ended
        }

        /// Stops every browser the host runs, and answers how many: the kill switch's part.
        pub(crate) fn stop_every_browser(&self) -> usize {
            let Ok(link) = self.connection.wait(Duration::ZERO) else {
                return 0;
            };
            let mut stopped = 0;
            // This machine's host's, and every one the window started on a pool's runner it
            // reaches now (#2050).
            let mut links = vec![link];
            links.extend(self.pool_links());
            for link in links {
                let Ok(Answer::Chats(programs)) = link.call(Command::List) else {
                    continue;
                };
                stopped += programs
                    .into_iter()
                    .filter(|program| program.kind == Some(ProgramKind::Browser))
                    .filter(|browser| {
                        // Every browser the kill switch stops is said so, a chat's too
                        // (#2842); one that ended already is not stopped by it.
                        if browser.state != "ended" {
                            self.closed_by(&browser.chat, Closer::KillSwitch);
                        }
                        link.call(Command::Stop {
                            chat: browser.chat.clone(),
                        })
                        .is_ok()
                    })
                    .count();
            }
            stopped
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// **Each view drawn from `link` follows what it heard of its runner** (#2542): every one is
    /// dimmed while the link is down, every dimmed one is reconnected once it is back or the
    /// window cannot tell, and one alone once it draws again from a snapshot. Each is told once
    /// for each change, outside the hold.
    fn hear(dimming: &Mutex<Dimming>, link: u64, heard: Reconnect) {
        let (dim, now) = match heard {
            Reconnect::Started(_)
            | Reconnect::KeyChanged
            | Reconnect::Gone
            | Reconnect::Refused
            | Reconnect::HostKeyChanged
            | Reconnect::PoolForgotten => (true, Reconnection::Reconnecting),
            Reconnect::Over | Reconnect::Drawn(_) => (false, Reconnection::Reconnected),
        };
        let told: Vec<LinkSaid> = lock(dimming)
            .views
            .iter_mut()
            .filter(|((on, view), followed)| {
                *on == link
                    && followed.dimmed != dim
                    && !matches!(heard, Reconnect::Drawn(drawn) if drawn != *view)
            })
            .map(|(_, followed)| {
                followed.dimmed = dim;
                Arc::clone(&followed.tell)
            })
            .collect();
        for tell in told {
            tell(now);
        }
    }

    #[cfg(test)]
    mod tests;
}

/// The window's browsers, from the app's state.
#[cfg(unix)]
pub(crate) fn browsers(app: &tauri::AppHandle) -> Result<std::sync::Arc<WindowBrowsers>, String> {
    use tauri::Manager;
    app.try_state::<std::sync::Arc<WindowBrowsers>>()
        .map(|state| std::sync::Arc::clone(&state))
        .ok_or_else(|| "this window has no session host to run a browser in".to_owned())
}

/// [`open_browser`], once the window's browsers are in hand: apart from its command, which
/// needs a window, so that a test drives it.
#[cfg(unix)]
pub(crate) fn opened_for_the_person(
    held: &crate::planes::Held,
    browsers: &WindowBrowsers,
) -> Result<String, String> {
    // It reaches what the project's browsers reach, and asks of a new site (#2176).
    let reach = crate::chatbrowsers::person_reach(held);
    let program = browsers.open_for_the_person(held.root(), Some(reach))?;
    // The person's own, noted so (#2025).
    let listing = held.browsers().listing();
    held.browsers().opened_by_the_person(&program);
    held.browsers_listed_since(listing);
    if std::env::var_os("CUT").is_none_or(|v| v != "open") {
        held.person_browsed(&program);
    }
    Ok(program)
}

/// Starts a browser in project `plane`, and answers its id. Refused while Stop all holds.
#[tauri::command]
#[specta::specta]
pub async fn open_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<String, String> {
    if planes.is_stopped() {
        return Err(crate::sessions::STOPPED.to_owned());
    }
    let held = planes.held(&plane)?;
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("open_browser", "starting a browser", move || {
            opened_for_the_person(&held, &browsers)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, held);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// [`go_browser`], once the window's browsers are in hand and `program` is found to be one the
/// person may send: `handed` is the chat that handed it to them, if one did, and `projects` every
/// project the window holds.
#[cfg(unix)]
pub(crate) fn sent_for_the_person(
    held: &crate::planes::Held,
    browsers: &WindowBrowsers,
    program: String,
    address: &str,
    handed: Option<u32>,
    projects: &[std::sync::Arc<crate::planes::Held>],
) -> Result<Went, String> {
    let address = purlis_core::browsers::typed::address_of(address)?;
    let reach = match handed {
        Some(session) => {
            held.browsers()
                .reach_for_the_person(session, &program, held.root(), || {
                    crate::chatbrowsers::reach_of(held, session)
                })?
        }
        None => crate::chatbrowsers::person_reach(held),
    };
    if let Some(why) = purlis_core::browsers::typed::refused_by(&reach, &address) {
        return Err(why);
    }
    let went = browsers.go(&program, &address, &reach);
    if matches!(went, Ok(Went::Went { .. })) {
        if std::env::var_os("CUT").is_none_or(|v| v != "go") {
            held.person_browsed(&program);
        }
    }
    let Some(session) = handed else {
        // What it held back waits on the person, and only what the ask names whole,
        // with the answers the scopes policy leaves open offer (#2176).
        return Ok(match went? {
            Went::Asks { sites, .. } => {
                let (named, answers) = crate::chatbrowsers::theirs_asked(held, &program, &sites);
                Went::Asks {
                    sites: named,
                    answers,
                }
            }
            went @ Went::Went { .. } => {
                held.browsers().theirs_asked(&program, &[]);
                went
            }
        });
    };
    // `go` took an address on the agent's lane: the person drives it again at once,
    // whatever became of it, and their Ask waits on.
    let again = browsers.take_over(&program);
    crate::browserneedsyou::taken_over(projects, &program);
    crate::chatbrowsers::person_drove(projects, &program, true);
    again?;
    let went = went?;
    if let Went::Asks { sites, .. } = &went {
        // Asked about as the chat's own act's would be (#2018), on the chat's pane and in
        // the Inbox, with its answers.
        held.browsers()
            .person_held_back(session, sites, crate::sandboxing::now_secs());
        held.chats().asks_may_have_moved();
        return Ok(Went::Asks {
            sites: sites.clone(),
            answers: Vec::new(),
        });
    }
    Ok(went)
}

/// **The person sends browser `program` of project `plane` to the address they typed** (#2176),
/// from its view tab: http and https only, any other scheme refused in words, and an address
/// the browser's reach refuses outright said so before it loads. A site new to the project is
/// held back as an address the agent writes is, and the answer names it to ask about. The
/// window's alone (`ui::WINDOW_ONLY`).
///
/// **A chat's browser goes where its chat sends it**, except one the chat handed the person
/// through `ask_operator` (#6290): while that Ask waits, the chat's own acts on it are refused,
/// so the person may send it on. It is judged by the chat's reach, exactly as the chat's next
/// `browser_navigate` would be (`ChatBrowsers::reach_for_the_person`); a site new to the project
/// is held back and waits as the chat's own sites ask; and the browser stays the person's, the
/// Ask waiting on their Done.
#[tauri::command]
#[specta::specta]
pub async fn go_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    program: String,
    address: String,
) -> Result<Went, String> {
    let held = planes.held(&plane)?;
    // The chat of this project that handed it to the person, if one did.
    let handed = held.needs_you().handed_to_the_person(&program);
    // Otherwise never a chat's browser, in this project or any other the window holds.
    let projects = planes.every_held();
    if handed.is_none()
        && projects
            .iter()
            .any(|one| one.browsers().is_in_use(&program))
    {
        return Err(A_CHATS_BROWSER.to_owned());
    }
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        // Only one the window started in this project goes with this project's reach.
        if !browsers.started_in(held.root(), &program) {
            return Err(NOT_THIS_PROJECTS.to_owned());
        }
        crate::answer("go_browser", "sending a browser to an address", move || {
            sent_for_the_person(&held, &browsers, program, &address, handed, &projects)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, held, program, address, handed, projects);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// What the person's Back, Forward, Reload or Stop is refused with on a browser whose host is
/// older than 1.90 (#6938).
pub const OLD_HOST_NO_STEPS: &str = "This browser's host is older than this window and cannot go \
                                     back, forward, reload or stop. Update purlis where it runs.";

/// What the person's pick of another page to watch is refused with on a browser whose host is
/// older than 1.91 (#6989).
pub const OLD_HOST_NO_WATCH: &str = "This browser's host is older than this window and cannot \
                                     show another of its pages. Update purlis where it runs.";

/// What sending a browser the window did not start in this project to an address is refused
/// with (#2176).
pub const NOT_THIS_PROJECTS: &str = "This browser was not opened in this project from this \
                                     window: open one here from the palette to go somewhere.";

/// What sending a chat's browser to an address from the window is refused with (#2176).
pub const A_CHATS_BROWSER: &str = "This browser is a chat's, and goes where its chat sends it: \
                                   open a browser of your own from the palette to go somewhere.";

/// Attaches a browser view of `program` as `role`: each whole frame, a JPEG, is sent on
/// `frames` in base64 with what it shows (#2014); an empty one says the view has ended.
#[tauri::command]
#[specta::specta]
pub async fn watch_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    program: String,
    role: BrowserViewRole,
    frames: Channel<BrowserFrame>,
) -> Result<BrowserWatching, String> {
    let projects = planes.every_held();
    #[cfg(unix)]
    {
        use base64::Engine as _;
        let browsers = browsers(&app)?;
        let said = frames.clone();
        let paged = frames.clone();
        let told = frames.clone();
        crate::answer("watch_browser", "opening a browser view", move || {
            browsers
                .watch(
                    &program,
                    role,
                    Box::new(move |aim, image| {
                        // A window that has gone drops what it cannot take; the browser runs on.
                        let _ = frames.send(BrowserFrame {
                            aim: aim.unwrap_or_default(),
                            jpeg: base64::engine::general_purpose::STANDARD.encode(&image),
                            reconnection: None,
                            page: None,
                            closed: None,
                            shown: None,
                        });
                    }),
                    // Where its page is (#2300).
                    Box::new(move |origin| {
                        let _ = paged.send(BrowserFrame {
                            aim: String::new(),
                            jpeg: String::new(),
                            reconnection: None,
                            page: Some(PageAt { origin }),
                            closed: None,
                            shown: None,
                        });
                    }),
                    // What its page is (#6938).
                    Box::new(move |shown| {
                        let _ = told.send(BrowserFrame {
                            aim: String::new(),
                            jpeg: String::new(),
                            reconnection: None,
                            page: None,
                            closed: None,
                            shown: Some(ShownPage::of(shown)),
                        });
                    }),
                    // Where it stands while its runner's link is down and back (#2542).
                    std::sync::Arc::new(move |reconnection| {
                        let _ = said.send(BrowserFrame {
                            aim: String::new(),
                            jpeg: String::new(),
                            reconnection: Some(reconnection),
                            page: None,
                            closed: None,
                            shown: None,
                        });
                    }),
                )
                .inspect(|watching| {
                    // The host's word that the person still drives it, after a crash of the window
                    // too: its rows say so (#2300).
                    if watching.person_drives {
                        crate::chatbrowsers::person_drove(&projects, &program, true);
                    }
                })
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, role, frames, projects);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// Closes a browser view the window had open. The browser runs on.
#[tauri::command]
#[specta::specta]
pub async fn unwatch_browser(
    app: tauri::AppHandle,
    program: String,
    view: u32,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("unwatch_browser", "closing a browser view", move || {
            browsers.unwatch(&program, view)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, view);
        Ok(())
    }
}

/// The person takes browser `program` over (#2014): its chat's browser tools are refused in
/// words until [`hand_back_browser`], and a call in flight is cut.
#[tauri::command]
#[specta::specta]
pub async fn take_over_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    program: String,
) -> Result<(), String> {
    // An Ask that asked the person to take it over says from now on that they drive it (#2015).
    let projects = planes.every_held();
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("take_over_browser", "taking a browser over", move || {
            crate::chatbrowsers::person_will_drive(&projects, &program);
            browsers.take_over(&program)?;
            crate::browserneedsyou::taken_over(&projects, &program);
            crate::chatbrowsers::person_drove(&projects, &program, true);
            crate::chatbrowsers::person_took_over(&projects, &program);
            Ok(())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, projects);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// The person hands browser `program` back to its chat (#2014): Done. An Ask that asked them
/// to take it over ends, and its chat is told they finished, never what they did (#2015).
#[tauri::command]
#[specta::specta]
pub async fn hand_back_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    program: String,
) -> Result<(), String> {
    // The Ask that asked the person to take it over ends, and its chat is woken (#2015).
    let projects = planes.every_held();
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("hand_back_browser", "handing a browser back", move || {
            browsers.hand_back(&program)?;
            crate::chatbrowsers::person_drove(&projects, &program, false);
            crate::browserneedsyou::handed_back(&projects, &program);
            Ok(())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, projects);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// One click, move, wheel or key of the person's in browser `program`, which they drive (#2014).
#[tauri::command]
#[specta::specta]
pub async fn browser_input(
    app: tauri::AppHandle,
    program: String,
    input: BrowserInput,
) -> Result<InputOutcome, String> {
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("browser_input", "sending input to a browser", move || {
            browsers.input(&program, input)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, input);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// The person sets browser `program`'s pages to `width` by `height` CSS pixels (#2014).
#[tauri::command]
#[specta::specta]
pub async fn size_browser(
    app: tauri::AppHandle,
    program: String,
    width: u16,
    height: u16,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("size_browser", "sizing a browser", move || {
            browsers.size(&program, width, height)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, width, height);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// What opening DevTools of a browser on a pool's runner is refused with (#2028).
pub const NOT_ON_A_RUNNER: &str =
    "DevTools open only for a browser on this Mac. This one runs on a pool's runner.";

/// **The person opens browser `program`'s DevTools** (#2028), `width` by `height` CSS pixels,
/// while they drive it; sent again while open, it sizes them. They close as the person hands
/// the browser back.
#[tauri::command]
#[specta::specta]
pub async fn inspect_browser(
    app: tauri::AppHandle,
    program: String,
    width: u16,
    height: u16,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("inspect_browser", "opening DevTools", move || {
            browsers.inspect(&program, width, height)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, width, height);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// Attaches a view of browser `program`'s open DevTools (#2028): each whole frame is sent on
/// `frames` as a browser view's are; an empty one says DevTools have closed.
#[tauri::command]
#[specta::specta]
pub async fn watch_inspector(
    app: tauri::AppHandle,
    program: String,
    frames: Channel<BrowserFrame>,
) -> Result<BrowserWatching, String> {
    #[cfg(unix)]
    {
        use base64::Engine as _;
        let browsers = browsers(&app)?;
        let said = frames.clone();
        crate::answer("watch_inspector", "opening a DevTools view", move || {
            browsers.watch_inspector(
                &program,
                Box::new(move |aim, image| {
                    let _ = frames.send(BrowserFrame {
                        aim: aim.unwrap_or_default(),
                        jpeg: base64::engine::general_purpose::STANDARD.encode(&image),
                        reconnection: None,
                        page: None,
                        closed: None,
                        shown: None,
                    });
                }),
                // Why they closed, before the view's end (#2028).
                Box::new(move |why| {
                    let _ = said.send(BrowserFrame {
                        aim: String::new(),
                        jpeg: String::new(),
                        reconnection: None,
                        page: None,
                        closed: Some(why.to_owned()),
                        shown: None,
                    });
                }),
            )
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, frames);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// One click, move, wheel or key of the person's in browser `program`'s open DevTools (#2028).
#[tauri::command]
#[specta::specta]
pub async fn inspector_input(
    app: tauri::AppHandle,
    program: String,
    input: BrowserInput,
) -> Result<InputOutcome, String> {
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("inspector_input", "sending input to DevTools", move || {
            browsers.inspector_input(&program, input)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, input);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// Ends browser `program`: its engine and everything it started. Never a browser a chat uses,
/// which ends with its chat (#2024).
#[tauri::command]
#[specta::specta]
pub async fn close_browser(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    program: String,
) -> Result<(), String> {
    let held = planes.every_held();
    if let Some(why) =
        crate::chatbrowsers::closing_refused(held.iter().map(|one| one.browsers()), &program)
    {
        return Err(why);
    }
    // What it asked about waits no more (#2176).
    for one in &held {
        one.browsers().theirs_asked(&program, &[]);
    }
    #[cfg(unix)]
    {
        let browsers = browsers(&app)?;
        crate::answer("close_browser", "ending a browser", move || {
            browsers.closed_by(&program, purlis_core::eventlog::browsing::Closer::Person);
            browsers.close(&program)?;
            // A pinned one whose chat closed leaves its rows (#2022).
            for one in &held {
                let listing = one.browsers().listing();
                one.browsers().stopped_by_the_person(&program);
                one.browsers_listed_since(listing);
            }
            Ok(())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, program, held);
        Ok(())
    }
}

/// **The person hands browser `program` to chat `session` of project `plane`** (#2022): one
/// pinned there whose chat closed, or one they opened there that no chat uses. Its chat's browser
/// tools use it from their next call; answers what the chat calls it. The window's alone
/// (`ui::WINDOW_ONLY`): only the person gives a chat a browser.
#[tauri::command]
#[specta::specta]
pub async fn hand_browser_to_chat(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    program: String,
    session: u32,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    #[cfg(unix)]
    {
        let opened_here = browsers(&app)
            .map(|browsers| browsers.started_in(held.root(), &program))
            .unwrap_or(false);
        crate::answer(
            "hand_browser_to_chat",
            "handing a browser to a chat",
            move || crate::chatbrowsers::handed(&held, &program, session, opened_here),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, held, program, session);
        Err("browsers run on macOS and Linux only".to_owned())
    }
}

/// The project at `root` is let go of: every browser the window started in it ends, and the
/// window's hold on it in the session host is let go of (#2012).
pub fn let_go_of(app: &tauri::AppHandle, root: &std::path::Path) {
    #[cfg(unix)]
    if let Ok(browsers) = browsers(app) {
        browsers.let_go(root);
    }
    #[cfg(not(unix))]
    let _ = (app, root);
}

/// Stop all's part for browsers: every browser the window's host runs is stopped. Answers how
/// many.
pub fn stop_every_browser(app: &tauri::AppHandle) -> usize {
    #[cfg(unix)]
    {
        use tauri::Manager;
        let stopped = browsers(app).map_or(0, |browsers| browsers.stop_every_browser());
        // The chats' browsers leave their rows and tabs (#2024), and every Ask about one ends
        // with it, each with an Update (#2015).
        if let Some(planes) = app.try_state::<crate::planes::Planes>() {
            planes.chat_browsers_stopped();
            crate::browserneedsyou::all_ended(&planes.every_held());
        }
        stopped
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        0
    }
}

// A chat's browser end to end on a real engine (#2243).
#[cfg(all(test, unix))]
mod tests;
