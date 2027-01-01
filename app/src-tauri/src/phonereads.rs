// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a paired phone's screens show of a project, and a phone's read of a chat** (#9913,
//! ADR 0135 §2), on the window's side: only the window knows a chat's name and words, and the
//! vault values it read, so only it can mask them.
//!
//! - **What every screen shows** ([`summary`]): the project's name, each open chat's name, each
//!   chat that finished a turn and waits for the person with the first line of what it said, and
//!   whether the person is Quiet or away. Given to the session host, which every phone reads.
//! - **What the Chats tab shows of each open chat** ([`summary`]'s `about`, #10098): its
//!   workspace, the chat that started it, whether it is a task, its persona and harness, each
//!   name masked; its Chat state and when it came into it, as the window's page worked them out
//!   and told them ([`phone_chat_states`], #10130); and, only where a phone may read the chat as
//!   its name and finished line are read, its last line and its branch.
//! - **What was seen and snoozed** ([`summary`], [`mark`]; #9757): the asks the project's seen
//!   and snooze records name, which every client reads through the host, and a phone's mark of an
//!   ask kept in those same records, so a mark made on one client reads the same on another.
//! - **A read** ([`read`]): a chat's last message, or what its branch changed, read only when a
//!   phone asks, kept nowhere, every value this process read from a vault and every
//!   credential-shaped stretch masked (`purlis_core::secrets::forphone`). A change is sent as its
//!   hunks with a few lines around each, never a file whole.
//! - **A read of a chat's conversation** ([`read`], ADR 0138, #10104): one page of the chat's turn
//!   record, by the same rule as its last message. The page is taken while the project's ledger
//!   is held and masked once it is let go of.
//! - **A read of its terminal's history** ([`read`], ADR 0139 §2, #9918), masked together with the
//!   screen and then cut into pages (`phonescreens`, which shows a phone the screen itself).
//!
//! **What is in doubt is not sent.** Every chat is read (`forphone::may_read`), and only in the run
//! the phone saw, but a shell tab, of whose words nothing is told ([`is_read`]). A line the masks
//! cannot be sure of is hidden by itself. A chat begun before the time from which purlis knows what it
//! remembered shows its conversation alone ([`may_have_drawn_what_is_not_known`]), and its asks as a
//! mask (`hostedasks`), and the phone is told that this is why. It is shown whole again once the person
//! says so of it in Settings, under Phones ([`show_chat_on_phones`], #10585). Of a chat handed a value
//! that is not masked, or that goes on from one that was, nothing it may repeat is read, whatever the
//! person said of it ([`crate::chats::Chats::may_repeat_one_not_masked`]). A text whose doubt has no
//! lines to be kept to, and a change outside a branch of the chat's own, each answer *open it on your
//! computer*. A read larger than a frame carries, or slower to make than a phone waits, answers *too
//! large*.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use purlis_core::dispatched::turns;
use purlis_core::inboxupdates::Store;
use purlis_core::secrets::forphone;
use purlis_session_protocol::asks::AskOutcome;
use purlis_session_protocol::phones::{
    AskSeen, AskSnoozed, CHAT_STATES, ChatAbout, ChatFinished, ChatNamed, MOST_READ_BYTES,
    MarkForAPhone, PhoneDiff, PhoneEntry, PhoneEntryKind, PhoneFileChanged, PhoneHunk, PhoneMark,
    PhonePage, PhoneRead, PhoneReads, PhoneSummary, PhoneTaskEnded, QuietUntil, ReadForAPhone,
};

use crate::piecefiles::{ChangeMark, FileChange, FileDiff, GitHunk};
use crate::planes::{Held, PlaneId, Planes};

/// The most files of a branch's changes a phone is sent: a branch that changed more is too large.
const MOST_FILES: usize = 200;

/// The most bytes of the two sides of one file read to make its hunks: a file past it is said as
/// too large.
const MOST_SIDE_BYTES: usize = 1 << 20;

/// How long a read of changes is made for before it is answered as too large: well inside what
/// the host waits for it.
const MOST_READ_TIME: Duration = Duration::from_secs(10);

/// The most time the lines of a project's chats a list shows are masked in, all together: one there
/// was no time for is a mask alone, until the next time the list is told.
const MOST_LIST_TIME: Duration = Duration::from_secs(5);

/// The lines of what did not change sent on each side of a hunk.
const CONTEXT: usize = 3;

/// The fewest lines of what did not change the phone's diff folds away: a stretch shorter than
/// this between the lines sent is sent too, so no line the phone draws is one it was not sent.
const FOLDED_AT_LEAST: usize = 4;

/// The most bytes of the first line of what a finished chat said.
const MOST_SAYS_BYTES: usize = 200;

/// When the window first saw each chat finished, and on what it said: a chat that finishes again
/// is new from then.
#[derive(Default)]
pub(crate) struct FirstSeen(Mutex<HashMap<u32, (String, u64)>>);

/// **One open chat's Chat state, as the window's page worked it out** (#10130): the one rule
/// for it is the page's (`shownState.ts`), so the page tells it here rather than this side
/// writing the rule again.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub struct ChatStateForAPhone {
    /// The chat, by its number.
    pub session: u32,
    /// Its Chat state, by its mark's key (`CHAT_STATES`).
    pub state: String,
    /// When the window saw it come into that state, in milliseconds since 1970: none where it
    /// did not see that.
    pub since: Option<f64>,
}

/// **Each open chat's Chat state and when it came into it**, as the window's page last told
/// them (#10130): a state only as one of the eight words, and a time only as a moment after
/// 1970. In memory only.
#[derive(Default)]
pub(crate) struct ShownByThePage(Mutex<HashMap<u32, (&'static str, Option<u64>)>>);

impl ShownByThePage {
    /// Keeps `told` in place of what was told before: a chat the page no longer tells of has
    /// none. A state that is not one of the eight is kept as none.
    pub(crate) fn told(&self, told: &[ChatStateForAPhone]) {
        let kept = told
            .iter()
            .filter_map(|one| {
                let state = CHAT_STATES
                    .iter()
                    .find(|state| **state == one.state.as_str())?;
                let since = one
                    .since
                    .filter(|ms| ms.is_finite() && *ms >= 0.0)
                    // Whole seconds: `as` saturates, and a time is never negative here.
                    .map(|ms| (ms / 1000.0) as u64);
                Some((one.session, (*state, since)))
            })
            .collect();
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = kept;
    }

    /// Chat `chat`'s state and when it came into it, as the page last told them.
    fn of(&self, chat: u32) -> Option<(&'static str, Option<u64>)> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&chat)
            .copied()
    }
}

/// **The window's page tells each open chat's Chat state of the project `plane`**, and when it
/// came into it (#10130): what a paired phone's Chats tab is told of it. Kept in memory only.
#[tauri::command]
#[specta::specta]
pub fn phone_chat_states(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    chats: Vec<ChatStateForAPhone>,
) -> Result<(), String> {
    planes.held(&plane)?.shown_for_phones().told(&chats);
    Ok(())
}

/// One open chat that waits for the person, and what it said last.
struct Waiting {
    chat: u32,
    said: String,
    /// Whether this process heard it say that.
    heard_here: bool,
}

/// **What a phone's screens show of the project `held`**, at `now`, in seconds since 1970.
pub(crate) fn summary(held: &Held, first_seen: &FirstSeen, now: u64) -> PhoneSummary {
    let chats = held.chats();
    let open = chats.open_now();
    let finished = finished(waiting_of(held, &open), first_seen, now, &|one| {
        is_in_doubt(held, one.chat, one.heard_here)
    });
    let about = told_about(held, &open);
    let (quiet, away_since) = crate::asknotify::quiet_and_away();
    let (snoozed, seen) = marks_in(Store::here().as_ref(), held.root(), now);
    PhoneSummary {
        name: held
            .root()
            .file_name()
            .and_then(|name| forphone::masked_for_a_phone(&name.to_string_lossy())),
        chats: named(
            open.iter()
                .map(|one| (one.session, chats.shown_name(one.session))),
            &|chat| chats.may_repeat_one_not_masked(chat),
        ),
        finished,
        quiet: quiet.then(QuietUntil::default),
        away_since,
        snoozed,
        seen,
        about,
    }
}

/// Those of `open` that a phone reads ([`is_read`]), said something and wait for the person with
/// nothing asked.
fn waiting_of(held: &Held, open: &[crate::chats::Open]) -> Vec<Waiting> {
    open.iter()
        .filter(|one| is_read(held.chats(), one.session))
        .filter_map(|one| {
            let glance = held.board().glance(one.session);
            if glance.in_its_turn() || glance.asking {
                return None;
            }
            let (said, heard_here) = said_last(held, one.session)?;
            Some(Waiting {
                chat: one.session,
                said,
                heard_here,
            })
        })
        .collect()
}

/// **What a phone's Chats tab is told of each of `open`** (#10098), in their order.
pub(crate) fn told_about(held: &Held, open: &[crate::chats::Open]) -> Vec<ChatAbout> {
    let chats = held.chats();
    let until = Instant::now() + MOST_LIST_TIME;
    open.iter()
        .map(|one| about(held, chats, one, until))
        .collect()
}

/// **What a phone's Chats tab shows of the open chat `one` of `held`** (#10098). What is the
/// plane's own is given for every chat, each name masked, and so are its branch and the first line
/// of what it said last, masked by `until`, for a chat a harness runs.
fn about(
    held: &Held,
    chats: &crate::chats::Chats,
    one: &crate::chats::Open,
    until: Instant,
) -> ChatAbout {
    let workspace_name = one
        .workspace
        .as_deref()
        .and_then(forphone::masked_for_a_phone);
    let shown = as_the_board_has_it(held, one.session, held.shown_for_phones().of(one.session));
    let read = is_read(chats, one.session);
    let cwd = read
        .then(|| chats.chat_at(one.session))
        .flatten()
        .and_then(|at| at.cwd);
    let said = read.then(|| said_last(held, one.session)).flatten();
    let branch = cwd
        .and_then(|cwd| purlis_core::files::turns::place_of(held.root(), &cwd))
        .and_then(|place| place.piece)
        .and_then(|piece| {
            let in_doubt = || chats.may_repeat_one_not_masked(one.session);
            masked_unless(&in_doubt, || forphone::masked_for_a_phone(&piece))
        });
    ChatAbout {
        chat: one.session,
        // Its filed name, only where masking leaves it whole: a name a phone starts a chat in.
        workspace: one
            .workspace
            .clone()
            .filter(|name| workspace_name.as_deref() == Some(name.as_str())),
        workspace_name,
        parent: one.from.as_ref().map(|from| from.chat),
        task: one
            .from
            .as_ref()
            .is_some_and(|from| from.mode == purlis_core::reopen::Mode::Task),
        // The Chat state and when the chat came into it, as the window's page worked them out
        // (`shownState.ts`, `chatClock`) and told them: one of eight words and a time, for
        // every chat, as its board's state is.
        chat_state: shown.map(|(state, _)| state.to_owned()),
        last: shown.and_then(|(_, since)| since),
        line: said.and_then(|(said, heard_here)| {
            let in_doubt = || is_in_doubt(held, one.session, heard_here);
            first_line_shown(&said, &in_doubt, until)
        }),
        persona: one
            .persona
            .as_deref()
            .and_then(forphone::masked_for_a_phone),
        harness: one.harness.map(|harness| harness.title().to_owned()),
        branch,
        // Not known without reading the branch's whole change, which no summary does, and the
        // window keeps no count of it (#10130).
        changed: None,
    }
}

/// **`shown`, what the window's page last told of chat `chat`, unless the board has moved on
/// since**: a page that is hidden or asleep tells its states late, and a phone's message is judged
/// by the board ([`crate::dispatched::from_a_phone`]). A chat told as one at rest whose turn runs
/// now, and that does not wait for the person through it, is working, from a time nobody told.
/// Which state a chat at work wears besides stays the page's to say.
fn as_the_board_has_it(
    held: &Held,
    chat: u32,
    shown: Option<(&'static str, Option<u64>)>,
) -> Option<(&'static str, Option<u64>)> {
    let (state, _) = shown?;
    if !matches!(state, "needs" | "idle" | "ended") {
        return shown;
    }
    let board = held.hooks().board();
    let runs = board.state(chat) == purlis_core::state::State::Running;
    if runs && !board.needs_you().contains(&chat) {
        Some(("working", None))
    } else {
        shown
    }
}

/// **The asks the project at `root` keeps snoozed and seen** at `now` (#9757): each ask of a
/// snoozed chat whose time has not come, and each ask the seen record names. The host shows a
/// phone only those it holds. None where this machine keeps no data home.
fn marks_in(
    store: Option<&Store>,
    root: &std::path::Path,
    now: u64,
) -> (Vec<AskSnoozed>, Vec<AskSeen>) {
    let Some(store) = store else {
        return (Vec::new(), Vec::new());
    };
    let snoozed = store
        .snoozed(root)
        .into_iter()
        .filter(|(_, one)| one.until.is_none_or(|until| now < until))
        .flat_map(|(chat, one)| {
            one.asks.into_iter().map(move |ask| AskSnoozed {
                chat,
                ask,
                until: one.until,
            })
        })
        .collect();
    let seen = store
        .seen(root)
        .into_keys()
        .filter_map(|key| {
            let (chat, ask) = key
                .strip_prefix(crate::inboxupdates::ASK)?
                .split_once(':')?;
            Some(AskSeen {
                chat: chat.parse().ok()?,
                ask: ask.to_owned(),
            })
        })
        .collect();
    (snoozed, seen)
}

/// **Keeps a paired phone's mark of an ask** in the project `held`'s records (#9757): seen, as
/// the window notes an ask seen, or snoozed with the asks its chat holds now, as Snooze does,
/// until the time the phone gave. The asks its chat holds are those the host was given and
/// those the window lists from every source ([`crate::asking::every_ask`]), which is what the
/// window judges a snooze by. The window reads its asks again after.
pub(crate) fn mark(held: &Held, mark: &MarkForAPhone, asks_of_its_chat: &[String]) -> AskOutcome {
    let holds_now: Vec<String> = match mark.mark {
        PhoneMark::Seen {} => Vec::new(),
        PhoneMark::Snoozed { .. } => crate::asking::every_ask(held)
            .asks
            .into_iter()
            .filter(|shown| shown.session == mark.chat)
            .map(|shown| shown.ask)
            .collect(),
    };
    let outcome = mark_in(
        Store::here().as_ref(),
        held.root(),
        mark,
        asks_of_its_chat,
        &holds_now,
        crate::sandboxing::now_secs(),
    );
    held.chats().asks_may_have_moved();
    outcome
}

/// [`mark`], on the records under `store`, with `holds_now`, the asks the window lists for the
/// chat.
fn mark_in(
    store: Option<&Store>,
    root: &std::path::Path,
    mark: &MarkForAPhone,
    asks_of_its_chat: &[String],
    holds_now: &[String],
    now: u64,
) -> AskOutcome {
    let Some(store) = store else {
        return AskOutcome::Refused {
            why: "this computer keeps no record of what was seen or snoozed, so it was not \
                  marked"
                .to_owned(),
        };
    };
    // What the window had snoozed of the chat before: a snooze refused below puts it back.
    let before = match mark.mark {
        PhoneMark::Seen {} => None,
        PhoneMark::Snoozed { .. } => store.snoozed(root).remove(&mark.chat),
    };
    let kept = match mark.mark {
        PhoneMark::Seen {} => store
            .see(
                root,
                &[format!(
                    "{}{}:{}",
                    crate::inboxupdates::ASK,
                    mark.chat,
                    mark.ask
                )],
                now,
            )
            .map(|_| ()),
        PhoneMark::Snoozed { until } => {
            let mut asks = asks_of_its_chat.to_vec();
            for ask in holds_now.iter().chain([&mark.ask]) {
                if !asks.contains(ask) {
                    asks.push(ask.clone());
                }
            }
            store
                .snooze(root, [(mark.chat, asks)].into_iter().collect(), Some(until))
                .map(|_| ())
        }
    };
    if let Err(err) = kept {
        return AskOutcome::Refused {
            why: format!("purlis could not keep this mark on your computer: {err}"),
        };
    }
    // What the window lists, judged as it judges it (`asking::snoozed_apart`): a snooze it would
    // let go of at once was not kept, whatever was written.
    if let PhoneMark::Snoozed { .. } = mark.mark {
        let mut lists = holds_now.to_vec();
        if !lists.contains(&mark.ask) {
            lists.push(mark.ask.clone());
        }
        let held: purlis_core::inboxupdates::Held = [(mark.chat, lists)].into_iter().collect();
        let away = store.release(root, &held, now).unwrap_or_else(|_| {
            let mut kept = store.snoozed(root);
            kept.retain(|_, one| one.until.is_none_or(|until| now < until));
            kept
        });
        if !away.contains_key(&mark.chat) {
            // The phone's snooze took the window's place, and was let go of at once with it:
            // a snooze refused leaves the window's as it was.
            if let Some(before) = before.filter(|one| one.until.is_none_or(|until| now < until)) {
                let _ = store.snooze(
                    root,
                    [(mark.chat, before.asks)].into_iter().collect(),
                    before.until,
                );
            }
            return AskOutcome::Refused {
                why: "this chat came back at once on your computer, so it was not snoozed"
                    .to_owned(),
            };
        }
    }
    AskOutcome::Done {}
}

/// **What `masked` makes of some words, or a mask alone where those are `in_doubt`.** That is asked once more
/// after they are masked: a value makes room only once each chat it reached is marked, so where the masks did
/// not know it any more, the second answer says so.
fn masked_unless(
    in_doubt: &dyn Fn() -> bool,
    masked: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let a_mask = || Some(forphone::MASK.to_owned());
    if in_doubt() {
        return a_mask();
    }
    let masked = masked();
    #[cfg(test)]
    tests::as_it_is_masked();
    if in_doubt() { a_mask() } else { masked }
}

/// Who asks in an ask of chat `chat`, as a phone is shown it: a chat that may repeat a value that is not
/// masked by its number alone.
pub(crate) fn chain(chats: &crate::chats::Chats, chat: u32) -> Vec<String> {
    let name = |chat: u32| {
        let is_shown = !chats.may_repeat_one_not_masked(chat);
        is_shown.then(|| chats.shown_name(chat)).flatten()
    };
    crate::asking::chain(chat, &name, &|chat| crate::asking::asker_in(chats, chat))
}

/// **The names a phone is shown of the chats `open`**, each given as its number and the name the
/// window shows it under: of every open chat, masked as a read is. A chat's name is the person's
/// label or purlis's own default, never the chat's words. It is a mask alone for one that is `in_doubt`, as it
/// may repeat a value that is not masked. One that cannot be masked is left out.
fn named(
    open: impl IntoIterator<Item = (u32, Option<String>)>,
    in_doubt: &dyn Fn(u32) -> bool,
) -> Vec<ChatNamed> {
    open.into_iter()
        .filter_map(|(chat, name)| {
            let masked = || forphone::masked_for_a_phone(&name?);
            Some(ChatNamed {
                chat,
                name: masked_unless(&|| in_doubt(chat), masked)?,
            })
        })
        .collect()
}

/// **The finished chats of `waiting`, newest first**: each with the first line of what it said,
/// masked, or a mask alone where it is `in_doubt`.
fn finished(
    waiting: Vec<Waiting>,
    first_seen: &FirstSeen,
    now: u64,
    in_doubt: &dyn Fn(&Waiting) -> bool,
) -> Vec<ChatFinished> {
    // Masked before anything is held.
    let until = Instant::now() + MOST_LIST_TIME;
    let waiting: Vec<(Waiting, Option<String>)> = waiting
        .into_iter()
        .map(|one| {
            let says = first_line_shown(&one.said, &|| in_doubt(&one), until);
            (one, says)
        })
        .collect();
    let mut seen = first_seen
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut still = HashMap::new();
    let mut finished: Vec<ChatFinished> = waiting
        .into_iter()
        .map(|(one, says)| {
            let at = match seen.get(&one.chat) {
                Some((was, at)) if *was == one.said => *at,
                _ => now,
            };
            still.insert(one.chat, (one.said, at));
            ChatFinished {
                chat: one.chat,
                says,
                at,
            }
        })
        .collect();
    *seen = still;
    finished.sort_by_key(|one| std::cmp::Reverse(one.at));
    finished
}

/// [`first_line_masked`], or a mask alone where it is `in_doubt` whether `said` holds a value the masks do
/// not know ([`masked_unless`]).
fn first_line_shown(said: &str, in_doubt: &dyn Fn() -> bool, until: Instant) -> Option<String> {
    if said.trim().is_empty() {
        return None;
    }
    masked_unless(in_doubt, || first_line_masked(said, until))
}

/// The first line of `said`, masked, at most [`MOST_SAYS_BYTES`]: a mask alone where that line is in
/// doubt, or all of `said` is, or `until` passes first. None where it says nothing.
fn first_line_masked(said: &str, until: Instant) -> Option<String> {
    let first = said.lines().any(|line| !line.trim().is_empty());
    let Some(masked) = forphone::masked_by_line_for_a_phone(said, Some(until)) else {
        return first.then(|| forphone::MASK.to_owned());
    };
    let line = masked.lines().find(|line| !line.trim().is_empty())?.trim();
    let mut end = line.len().min(MOST_SAYS_BYTES);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    Some(if end < line.len() {
        format!("{}…", &line[..end])
    } else {
        line.to_owned()
    })
}

/// **What the phone asked to read of a chat of `held`**, masked, or why not.
pub(crate) fn read(held: &Held, read: &ReadForAPhone) -> PhoneRead {
    if !held.is_the_chat_a_phone_saw(read.chat, &read.program) {
        return PhoneRead::Gone {};
    }
    read_of_the_chat(held, read)
}

/// [`read`], once the chat is known to be the one the phone saw.
fn read_of_the_chat(held: &Held, read: &ReadForAPhone) -> PhoneRead {
    if let Some(not_read) = not_read(held.chats(), read.chat, &read.run) {
        return not_read;
    }
    // Its conversation is what purlis heard since it started, masked by what is known now.
    if read.what != PhoneReads::Conversation
        && let Some(from_before) = held_back(held.chats(), read.chat)
    {
        return PhoneRead::OpenOnYourComputer {
            from_before,
            waits: false,
        };
    }
    let until = Instant::now() + MOST_READ_TIME;
    let shown = match read.what {
        PhoneReads::Report => report(held, read.chat, until),
        PhoneReads::Changes => changes(held, read.chat, until),
        PhoneReads::Conversation => Some(conversation(held, read.chat, &read.run, read.page)),
        PhoneReads::History => crate::phonescreens::history(
            &crate::phonescreens::OfAChat {
                held: held.weak(),
                chat: read.chat,
                program: &read.program,
                run: &read.run,
            },
            read.page,
            until,
        ),
    };
    // Asked again as it is ready, so none is answered of a chat no phone reads by then.
    if let Some(not_read) = not_read(held.chats(), read.chat, &read.run) {
        return not_read;
    }
    match shown {
        Some(shown) if fits(&shown) => shown,
        Some(_) => PhoneRead::TooLarge {},
        None => PhoneRead::OpenOnYourComputer {
            from_before: false,
            waits: false,
        },
    }
}

/// **Whether chat `chat` may have drawn a value the masks do not know** (#10390): its conversation
/// began before the time from which purlis knows what it remembered, or when it began cannot be told
/// ([`crate::chats::Chats::began_at`]); or it may repeat one it was handed that is not masked
/// ([`crate::chats::Chats::may_repeat_one_not_masked`]).
pub(crate) fn may_have_drawn_what_is_not_known(chats: &crate::chats::Chats, chat: u32) -> bool {
    chats.may_repeat_one_not_masked(chat) || is_from_before(chats, chat)
}

/// Whether chat `chat` began before the time from which purlis knows what it remembered, or may have.
fn is_from_before(chats: &crate::chats::Chats, chat: u32) -> bool {
    unknown_before().is_some_and(|unknown| chats.began_at(chat).is_none_or(|began| began < unknown))
}

/// **When chat `chat` began, where the masks know every value it may have drawn**: `None` where they may
/// not, also where the person lets phones be shown it all the same (#10585).
pub(crate) fn began_with_all_known(chats: &crate::chats::Chats, chat: u32) -> Option<u64> {
    if chats.may_repeat_one_not_masked(chat) {
        return None;
    }
    let began = chats.began_unsaid(chat)?;
    unknown_before()
        .is_none_or(|unknown| began >= unknown)
        .then_some(began)
}

/// **Whether a phone is shown the conversation of chat `chat` only**, as
/// [`may_have_drawn_what_is_not_known`] says: `None` where it is shown it whole, and else whether the
/// person's press in Settings can change that ([`as_listed`]): never of one that may repeat a value that
/// is not masked, also where that ends as this is asked.
pub(crate) fn held_back(chats: &crate::chats::Chats, chat: u32) -> Option<bool> {
    if chats.may_repeat_one_not_masked(chat) {
        return Some(false);
    }
    is_from_before(chats, chat).then(|| as_listed(chats, chat).is_some())
}

/// The id and the name by which Settings lists chat `chat`: none for one no phone reads, one that may
/// repeat a value that is not masked, which no press shows, or one that has no id to say anything of.
fn as_listed(chats: &crate::chats::Chats, chat: u32) -> Option<(String, String)> {
    if !is_read(chats, chat) || chats.may_repeat_one_not_masked(chat) {
        return None;
    }
    Some((chats.id_of(chat)?, chats.shown_name(chat)?))
}

/// **An open chat from before what purlis knows of its secrets**, as Settings lists it (#10585).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatFromBefore {
    /// The project it is in.
    pub plane: PlaneId,
    /// The chat, by its number.
    pub session: u32,
    /// Its own id, which the press names.
    pub chat: String,
    pub name: String,
    /// The project's folder, by its name.
    pub project: String,
    /// Whether phones are shown it whole, as the person said. Else they are shown its conversation only.
    pub shown: bool,
}

/// Whether phones are shown chat `chat` whole because the person said so, where it is one that is
/// listed: `None` for any other, which no press changes.
fn shown_by_the_person(chats: &crate::chats::Chats, chat: u32) -> Option<bool> {
    match held_back(chats, chat) {
        Some(can_be_shown) => can_be_shown.then_some(false),
        None => chats.shown_whole_by(chat).map(|_| true),
    }
}

/// **The open chats of `held` that may have drawn what the masks do not know**, in the strip's order:
/// those a phone is shown the conversation of only, and those the person lets phones be shown whole.
fn from_before(held: &Held) -> Vec<ChatFromBefore> {
    let chats = held.chats();
    let project = held
        .root()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let open = chats.open_now().into_iter().map(|one| one.session);
    open.filter_map(|session| {
        let shown = shown_by_the_person(chats, session)?;
        let (chat, name) = as_listed(chats, session)?;
        Some(ChatFromBefore {
            plane: held.plane_id().clone(),
            session,
            chat,
            name,
            project: project.clone(),
            shown,
        })
    })
    .collect()
}

/// **The person lets phones be shown chat `session` of `held` whole**, or no more, where it is still the
/// chat with id `chat`, as the press was drawn, and one that press is drawn for: open, read by phones,
/// and shown the other way now.
fn shown_on_phones(held: &Held, session: u32, chat: &str, whole: bool) -> Result<(), String> {
    let chats = held.chats();
    let why_not = |why: &str| Err(format!("Nothing was changed: {why}."));
    if chats.id_of(session).as_deref() != Some(chat) {
        return why_not("that chat has closed");
    }
    match shown_by_the_person(chats, session) {
        Some(shown) if shown != whole => {}
        Some(true) => return why_not("phones can already be shown that chat"),
        Some(false) => return why_not("phones are not shown all of that chat"),
        None => return why_not("that chat is not one of the older chats"),
    }
    let is_it = if whole {
        chats.show_on_phones_whole(session, chat)
    } else {
        chats.show_on_phones_whole_no_more(session, chat)
    };
    if is_it {
        Ok(())
    } else {
        why_not("that chat has closed")
    }
}

/// **The open chats from before what purlis knows of their secrets**, in every project open here
/// (#10585, ADR 0138 as amended 2026-12-28). Off the window's thread, as when a chat began is read from
/// the records of those it goes on from.
#[tauri::command]
#[specta::specta]
pub async fn chats_from_before(
    planes: tauri::State<'_, Planes>,
) -> Result<Vec<ChatFromBefore>, String> {
    let mut open = planes.every_held();
    crate::answer(
        "chats_from_before",
        "the chats phones are shown less of",
        move || {
            open.sort_by(|one, other| one.root().cmp(other.root()));
            Ok(open.iter().flat_map(|held| from_before(held)).collect())
        },
    )
    .await
}

/// **The person's press that lets phones be shown chat `session` whole** (#10585), though it began
/// before what purlis knows of its secrets: its screen, history, report, changes and asks, masked by
/// what is known now. Or, where not `whole`, the press that takes it back. It names the chat by its own
/// id `chat`. The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn show_chat_on_phones(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    chat: String,
    whole: bool,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "show_chat_on_phones",
        "showing the chat on phones",
        move || shown_on_phones(&held, session, &chat, whole),
    )
    .await
}

/// **What chat `chat` said last, and whether this process heard it.** The ledger is let go of as this returns.
fn said_last(held: &Held, chat: u32) -> Option<(String, bool)> {
    held.tasks()
        .ledger()
        .last_said_and_heard_here(chat)
        .map(|(said, here)| (said.to_owned(), here))
}

/// **Whether what chat `chat` said last may hold a value the masks do not know**, by the rule of its
/// conversation: what purlis heard since it started is shown, masked by what is known now, so only words from
/// before are in doubt, and all of a chat that may repeat a value that is not masked.
fn is_in_doubt(held: &Held, chat: u32, heard_here: bool) -> bool {
    held.chats().may_repeat_one_not_masked(chat)
        || (!heard_here && may_have_drawn_what_is_not_known(held.chats(), chat))
}

/// [`purlis_core::secrets::seen::unknown_before`], or what a test says it is.
fn unknown_before() -> Option<u64> {
    #[cfg(test)]
    if let Some(unknown) = tests::UNKNOWN_BEFORE.get() {
        return Some(unknown);
    }
    purlis_core::secrets::seen::unknown_before()
}

/// **Whether a phone reads chat `chat` at all**: where a harness runs in it. A shell tab's words are
/// told to no phone, by a read, a screen or a summary alike (ADR 0139 §2).
pub(crate) fn is_read(chats: &crate::chats::Chats, chat: u32) -> bool {
    chats.harness(chat).is_some()
}

/// **Why nothing of chat `chat` is read in the run `run`**, whatever was asked for: it is in another
/// run now ([`forphone::may_read`]), or it is one no phone reads ([`is_read`]), or it may repeat a
/// value that is not masked.
pub(crate) fn not_read(chats: &crate::chats::Chats, chat: u32, run: &str) -> Option<PhoneRead> {
    if !forphone::may_read(chats.run_of(chat).as_deref(), run) {
        return Some(PhoneRead::Gone {});
    }
    let waits = if is_read(chats, chat) {
        chats.kept_from_a_phone(chat)? == crate::chats::KeptFromAPhone::UntilTheHomeIsHeard
    } else {
        false
    };
    Some(PhoneRead::OpenOnYourComputer {
        from_before: false,
        waits,
    })
}

/// **The page `page` of what this process heard of chat `chat` in its run `run`**, and whether that
/// is the conversation from its start: not where the chat was resumed or taken back, whose earlier
/// messages are only on the computer. With no entries where nothing was heard yet.
fn conversation(held: &Held, chat: u32, run: &str, page: Option<PhonePage>) -> PhoneRead {
    let page = match page {
        None => turns::Page::Newest,
        Some(PhonePage::Before(id)) => turns::Page::Before(id),
        Some(PhonePage::After(id)) => turns::Page::After(id),
    };
    // The ledger is let go of at the end of this line: the page is masked after it.
    let taken = held.tasks().ledger().read_turns(chat, run, page);
    let began_here = held.chats().began_its_conversation_here(chat);
    let Some(read) = taken.map(turns::Taken::masked) else {
        return PhoneRead::Conversation {
            entries: Vec::new(),
            earlier: None,
            from_start: began_here,
            cursor: None,
        };
    };
    PhoneRead::Conversation {
        cursor: Some(crate::phonefollows::cursor_told(&read.cursor)),
        entries: read
            .entries
            .into_iter()
            .map(|one| entry(one, &|task, name| task_named(held.chats(), task, name)))
            .collect(),
        earlier: read.earlier,
        from_start: began_here && read.from_start,
    }
}

/// The name a phone is shown of the task `task`, kept as `name`: a mask for one that may repeat a value
/// that is not masked, as in a list.
pub(crate) fn task_named(chats: &crate::chats::Chats, task: u32, name: String) -> String {
    if chats.may_repeat_one_not_masked(task) {
        return forphone::MASK.to_owned();
    }
    name
}

/// One entry of a turn record, already masked, as the session protocol says it. `task_named` says what
/// a task is named, from its number and the name kept.
pub(crate) fn entry(entry: turns::Entry, task_named: &dyn Fn(u32, String) -> String) -> PhoneEntry {
    PhoneEntry {
        id: entry.id,
        at: entry.at / 1000,
        at_ms: Some(entry.at),
        turn: (entry.turn > 0).then_some(entry.turn),
        kind: match entry.kind {
            turns::Kind::Sent {
                text,
                by,
                action,
                state,
            } => PhoneEntryKind::Sent {
                text,
                from_a_phone: by == turns::SentBy::Phone,
                act: None,
                action,
                delivered: state == turns::Delivery::Delivered,
            },
            turns::Kind::Asked { text } => PhoneEntryKind::Asked { text },
            turns::Kind::Ran { line, exit, failed } => PhoneEntryKind::Ran { line, exit, failed },
            turns::Kind::Answered { text } => PhoneEntryKind::Answered { text },
            turns::Kind::Ask {
                ask,
                title,
                outcome,
            } => PhoneEntryKind::Ask {
                ask,
                title,
                outcome,
            },
            turns::Kind::Task { chat, name, ended } => PhoneEntryKind::Task {
                chat,
                name: task_named(chat, name),
                ended: ended.map(|ended| PhoneTaskEnded {
                    outcome: ended.outcome,
                    says: ended.says,
                }),
            },
            turns::Kind::Withheld => PhoneEntryKind::Withheld {},
        },
    }
}

/// Whether `read` fits [`MOST_READ_BYTES`] as JSON, escapes and all.
fn fits(read: &PhoneRead) -> bool {
    serde_json::to_string(read).is_ok_and(|json| json.len() <= MOST_READ_BYTES)
}

/// What chat `chat` said last, in this run or in an earlier one it goes on from: none where it has
/// said nothing yet. Not shown where it is not masked by `until`.
fn report(held: &Held, chat: u32, until: Instant) -> Option<PhoneRead> {
    let said = held.tasks().ledger().last_said(chat).map(str::to_owned);
    Some(PhoneRead::Report {
        text: match said {
            Some(said) => Some(forphone::masked_by_line_for_a_phone(&said, Some(until))?),
            None => None,
        },
    })
}

/// What chat `chat`'s branch of its own changed against the branch it was cut from, made by
/// `until`: none where it works in no branch of its own, or its changes cannot be read.
fn changes(held: &Held, chat: u32, until: Instant) -> Option<PhoneRead> {
    let cwd = held.chats().chat_at(chat)?.cwd?;
    let place = purlis_core::files::turns::place_of(held.root(), &cwd)?;
    let piece = Some(place.piece?);
    let branch = || crate::piecefiles::branch(&place.ws, &place.repo, &piece);
    let status = crate::piecefiles::status_of(held.root(), branch()).ok()?;
    if status.more > 0 || status.changes.len() > MOST_FILES {
        return Some(PhoneRead::TooLarge {});
    }
    let base = match status.base {
        Some(base) => name_masked(&base, until),
        None => String::new(),
    };
    changes_for_a_phone(base, status.changes, until, |path| {
        let changed = crate::piecefiles::what_changed_of(held.root(), branch(), path).ok()?;
        Some(changed.diff)
    })
}

/// `changes` against `base`, already masked, each with what `diff_of` says changed in the file at
/// its path, made by `until`: none where anything of them cannot be read. The time is
/// looked at inside each file too, as masking a long one takes a while.
fn changes_for_a_phone(
    base: String,
    changes: Vec<FileChange>,
    until: Instant,
    diff_of: impl Fn(&str) -> Option<FileDiff>,
) -> Option<PhoneRead> {
    let mut files = Vec::new();
    let mut left = MOST_READ_BYTES;
    for change in changes {
        if Instant::now() > until {
            return Some(PhoneRead::TooLarge {});
        }
        let Some(diff) = diff_for_a_phone(diff_of(&change.path)?, until) else {
            return Some(PhoneRead::TooLarge {});
        };
        let mut file = PhoneFileChanged {
            path: name_masked(&change.path, until),
            mark: mark_word(change.mark).to_owned(),
            from: change.from.as_deref().map(|from| name_masked(from, until)),
            diff,
        };
        let mut bytes = json_bytes(&file);
        if bytes > left
            && let PhoneDiff::Text { .. } = file.diff
        {
            file.diff = PhoneDiff::TooLarge {
                bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
            };
            bytes = json_bytes(&file);
        }
        if bytes > left {
            return Some(PhoneRead::TooLarge {});
        }
        left -= bytes;
        files.push(file);
    }
    Some(PhoneRead::Changes { base, files })
}

/// `name`, a branch's or a file's, masked: a mask alone where it is in doubt, or not masked by
/// `until`.
fn name_masked(name: &str, until: Instant) -> String {
    forphone::masked_by_line_for_a_phone(name, Some(until))
        .unwrap_or_else(|| forphone::MASK.to_owned())
}

/// The lines of `side`, masked: each a mask alone where the doubt is about no line more than another.
/// None where `until` passes first.
fn lines_masked(side: &str, until: Instant) -> Option<Vec<String>> {
    match forphone::masked_by_line_for_a_phone(side, Some(until)) {
        Some(masked) => Some(masked.lines().map(str::to_owned).collect()),
        None if Instant::now() >= until => None,
        None => Some(vec![forphone::MASK.to_owned(); side.lines().count()]),
    }
}

/// The bytes of `file` as JSON.
fn json_bytes(file: &PhoneFileChanged) -> usize {
    serde_json::to_string(file).map_or(usize::MAX, |json| json.len())
}

/// One file's change, its hunks masked with a few lines around each: none where that was not made by
/// `until`.
fn diff_for_a_phone(diff: FileDiff, until: Instant) -> Option<PhoneDiff> {
    Some(match diff {
        FileDiff::Text { base, head, hunks } => {
            let bytes = base.len() + head.len();
            if bytes > MOST_SIDE_BYTES {
                return Some(PhoneDiff::TooLarge {
                    bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
                });
            }
            // Each side masked whole, so a stretch the masks find over several lines hides each
            // of them, though the lines sent hold only a part of it. A mask never takes a line's
            // end, so each line stands where it stood.
            let base = lines_masked(&base, until)?;
            let head = lines_masked(&head, until)?;
            let base: Vec<&str> = base.iter().map(String::as_str).collect();
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            PhoneDiff::Text {
                base_lines: u32::try_from(base.len()).unwrap_or(u32::MAX),
                head_lines: u32::try_from(head.len()).unwrap_or(u32::MAX),
                hunks: with_context(&base, &head, &hunks),
            }
        }
        FileDiff::Binary => PhoneDiff::Binary,
        FileDiff::TooLarge { bytes } => PhoneDiff::TooLarge { bytes },
    })
}

/// One of git's hunks, by where each side's lines start and end, counted from 0.
#[derive(Clone, Copy)]
struct Span {
    old: (usize, usize),
    new: (usize, usize),
}

impl Span {
    fn of(hunk: &GitHunk) -> Self {
        // `git diff -U0` names a side with no lines by the line it comes after.
        let side = |start: u32, lines: u32| {
            let start = start as usize;
            let from = if lines == 0 {
                start
            } else {
                start.saturating_sub(1)
            };
            (from, from + lines as usize)
        };
        Self {
            old: side(hunk.old_start, hunk.old_lines),
            new: side(hunk.new_start, hunk.new_lines),
        }
    }
}

/// **`hunks`, as a unified diff writes them with [`CONTEXT`] lines around each**: hunks closer
/// than that are one, and a stretch of what did not change shorter than [`FOLDED_AT_LEAST`] is
/// sent whole, at the top and the end of the file too.
fn with_context(base: &[&str], head: &[&str], hunks: &[GitHunk]) -> Vec<PhoneHunk> {
    let spans: Vec<Span> = hunks.iter().map(Span::of).collect();
    let mut groups: Vec<Vec<Span>> = Vec::new();
    for span in spans {
        match groups.last_mut() {
            Some(group)
                if group.last().is_some_and(|last| {
                    span.old.0.saturating_sub(last.old.1) < 2 * CONTEXT + FOLDED_AT_LEAST
                }) =>
            {
                group.push(span);
            }
            _ => groups.push(vec![span]),
        }
    }
    let count = groups.len();
    groups
        .into_iter()
        .enumerate()
        .filter_map(|(at, group)| {
            let (first, last) = (*group.first()?, *group.last()?);
            let lead = first.old.0;
            let lo = if at == 0 && lead < CONTEXT + FOLDED_AT_LEAST {
                0
            } else {
                lead.saturating_sub(CONTEXT)
            };
            let tail = base.len().saturating_sub(last.old.1);
            let hi = if at + 1 == count && tail < CONTEXT + FOLDED_AT_LEAST {
                base.len()
            } else {
                (last.old.1 + CONTEXT).min(base.len())
            };
            let same = |from: usize, to: usize| {
                base.get(from..to.max(from))
                    .unwrap_or_default()
                    .iter()
                    .map(|line| format!(" {line}"))
                    .collect::<Vec<_>>()
            };
            let mut lines = Vec::new();
            let mut at_old = lo;
            let (mut removed, mut added) = (0, 0);
            for span in &group {
                lines.extend(same(at_old, span.old.0));
                for line in base.get(span.old.0..span.old.1).unwrap_or_default() {
                    lines.push(format!("-{line}"));
                    removed += 1;
                }
                for line in head.get(span.new.0..span.new.1).unwrap_or_default() {
                    lines.push(format!("+{line}"));
                    added += 1;
                }
                at_old = span.old.1;
            }
            lines.extend(same(at_old, hi));
            let old_lines = hi.saturating_sub(lo);
            let new_lines = (old_lines + added).saturating_sub(removed);
            let new_lo = (lo + first.new.0).saturating_sub(first.old.0);
            let start = |lo: usize, lines: usize| if lines == 0 { lo } else { lo + 1 };
            let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            Some(PhoneHunk {
                old_start: number(start(lo, old_lines)),
                old_lines: number(old_lines),
                new_start: number(start(new_lo, new_lines)),
                new_lines: number(new_lines),
                lines,
            })
        })
        .collect()
}

fn mark_word(mark: ChangeMark) -> &'static str {
    match mark {
        ChangeMark::Changed => "changed",
        ChangeMark::Added => "added",
        ChangeMark::Deleted => "deleted",
        ChangeMark::Renamed => "renamed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    std::thread_local! {
        /// The time before which this test's chats may have drawn a value the masks do not know.
        pub(super) static UNKNOWN_BEFORE: std::cell::Cell<Option<u64>> =
            const { std::cell::Cell::new(None) };
        /// What this test does once, as some words are masked and not judged yet.
        static AS_IT_IS_MASKED: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            const { std::cell::RefCell::new(None) };
    }

    /// Some words are masked, and it is to be asked again whether they are in doubt.
    pub(super) fn as_it_is_masked() {
        let does = AS_IT_IS_MASKED.take();
        if let Some(does) = does {
            does();
        }
    }

    /// A project's folder and the records of a data home of the test's own.
    fn records() -> (tempfile::TempDir, std::path::PathBuf, Store) {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).expect("a project");
        let store = Store::in_data(&dir.path().join("data"));
        (dir, root, store)
    }

    fn a_mark(mark: PhoneMark) -> MarkForAPhone {
        MarkForAPhone {
            question: 1,
            project: "01J9PRJCT00000000000000000".into(),
            chat: 3,
            ask: "A".into(),
            by: "phone:01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
            mark,
        }
    }

    #[test]
    fn a_phones_snooze_puts_its_chat_away_with_every_ask_it_holds_until_the_time_given() {
        let (_dir, root, store) = records();

        let outcome = mark_in(
            Some(&store),
            &root,
            &a_mark(PhoneMark::Snoozed { until: 500 }),
            &["A".to_owned(), "B".to_owned()],
            &[],
            100,
        );

        assert_eq!(outcome, AskOutcome::Done {});
        let snoozed = store.snoozed(&root);
        assert_eq!(snoozed[&3].asks, ["A", "B"]);
        assert_eq!(snoozed[&3].until, Some(500));
    }

    /// Whether the window, listing `holds` for chat 3 at `now`, still has it snoozed.
    fn still_snoozed(store: &Store, root: &std::path::Path, holds: &[&str], now: u64) -> bool {
        let held: purlis_core::inboxupdates::Held =
            [(3, holds.iter().map(|one| (*one).to_owned()).collect())]
                .into_iter()
                .collect();
        store
            .release(root, &held, now)
            .expect("the snooze record")
            .contains_key(&3)
    }

    #[test]
    fn a_phones_snooze_of_a_chat_that_asks_more_than_the_host_was_given_holds_as_the_window_lists_it()
     {
        let (_dir, root, store) = records();

        let outcome = mark_in(
            Some(&store),
            &root,
            &a_mark(PhoneMark::Snoozed { until: 500 }),
            &["A".to_owned()],
            &["A".to_owned(), "X".to_owned()],
            100,
        );

        assert_eq!(outcome, AskOutcome::Done {});
        assert!(still_snoozed(&store, &root, &["A", "X"], 100));
    }

    #[test]
    fn a_phones_snooze_that_would_not_hold_is_not_answered_done() {
        let (_dir, root, store) = records();

        // Its time has come already by this computer's clock.
        let outcome = mark_in(
            Some(&store),
            &root,
            &a_mark(PhoneMark::Snoozed { until: 90 }),
            &["A".to_owned()],
            &["A".to_owned()],
            100,
        );

        assert!(matches!(outcome, AskOutcome::Refused { .. }), "{outcome:?}");
        assert!(!still_snoozed(&store, &root, &["A"], 100));
    }

    #[test]
    fn a_phones_snooze_that_would_not_hold_leaves_the_windows_snooze_of_the_chat_as_it_was() {
        let (_dir, root, store) = records();
        store
            .snooze(
                &root,
                [(3, vec!["A".to_owned()])].into_iter().collect(),
                None,
            )
            .expect("the window's snooze");

        let outcome = mark_in(
            Some(&store),
            &root,
            &a_mark(PhoneMark::Snoozed { until: 90 }),
            &["A".to_owned()],
            &["A".to_owned()],
            100,
        );

        assert!(matches!(outcome, AskOutcome::Refused { .. }), "{outcome:?}");
        assert!(still_snoozed(&store, &root, &["A"], 100));
        assert_eq!(store.snoozed(&root)[&3].until, None);
    }

    #[test]
    fn a_phones_seen_mark_is_the_key_the_window_notes_an_ask_seen_by() {
        let (_dir, root, store) = records();

        let outcome = mark_in(
            Some(&store),
            &root,
            &a_mark(PhoneMark::Seen {}),
            &[],
            &[],
            100,
        );

        assert_eq!(outcome, AskOutcome::Done {});
        assert!(store.seen(&root).contains_key("ask:3:A"));
    }

    #[test]
    fn a_mark_with_no_data_home_is_refused() {
        let (_dir, root, _store) = records();

        let outcome = mark_in(None, &root, &a_mark(PhoneMark::Seen {}), &[], &[], 100);

        assert!(matches!(outcome, AskOutcome::Refused { .. }), "{outcome:?}");
    }

    #[test]
    fn what_the_window_snoozed_and_saw_is_what_every_client_is_told() {
        let (_dir, root, store) = records();
        let held = [(3_u32, vec!["A".to_owned()]), (4_u32, vec!["B".to_owned()])];
        store
            .snooze(&root, held[..1].iter().cloned().collect(), Some(500))
            .unwrap();
        store
            .snooze(&root, held[1..].iter().cloned().collect(), Some(150))
            .unwrap();
        store
            .see(&root, &["ask:3:A".to_owned(), "notice:x".to_owned()], 90)
            .unwrap();

        let (snoozed, seen) = marks_in(Some(&store), &root, 200);

        // Chat 4's time has come: it is back.
        assert_eq!(
            snoozed,
            [AskSnoozed {
                chat: 3,
                ask: "A".into(),
                until: Some(500),
            }]
        );
        assert_eq!(
            seen,
            [AskSeen {
                chat: 3,
                ask: "A".into(),
            }]
        );
    }

    /// A project with two chats in its workspace `alpha`: the first as `steward`, and a task it
    /// started working in a branch folder of its own.
    fn two_chats() -> (tempfile::TempDir, std::sync::Arc<Held>, u32, u32) {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path().join("project");
        let alpha = root.join("workspaces").join("alpha");
        let piece = alpha.join(".worktrees").join("repo").join("fix-the-test");
        std::fs::create_dir_all(&piece).expect("a branch folder");
        std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").expect("the project");
        let config = dir.path().join("config-home");
        std::fs::create_dir_all(&config).expect("a config home");
        let planes = crate::planes::Planes::telling(
            std::sync::Arc::new(|_| {}),
            crate::Shipped::default(),
            Some(config),
        );
        let id = planes.open(&root);
        let held = planes.held(&id).expect("held");
        let size = purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        };
        let start = |cwd: &std::path::Path, persona: Option<&str>| {
            let chat = purlis_core::reopen::Chat {
                program: "/bin/sh".to_owned(),
                args: vec!["-c".to_owned(), "sleep 5".to_owned()],
                name: "sh".to_owned(),
                cwd: Some(cwd.to_path_buf()),
                persona: persona.map(str::to_owned),
                ..Default::default()
            };
            held.chats().start(&chat, size).expect("it runs")
        };
        let lead = start(&alpha, Some("steward"));
        let task = start(&piece, None);
        held.chats().handed_from_for_tests(
            task,
            purlis_core::reopen::HandedFrom {
                id: None,
                chat: lead,
                name: "steward 1".to_owned(),
                workspace: purlis_core::active::Place::Workspace("alpha".to_owned()),
                report: purlis_core::reopen::Owed::Due,
                mode: purlis_core::reopen::Mode::Task,
                depth: 1,
                root: None,
                above: None,
                by_person: false,
                long: false,
                policy: None,
            },
        );
        (dir, held, lead, task)
    }

    #[test]
    fn the_chats_tab_is_told_each_chats_workspace_persona_and_the_chat_that_started_it() {
        let (_dir, held, lead, task) = two_chats();

        let about = told_about(&held, &held.chats().open_now());

        let of = |chat: u32| {
            about
                .iter()
                .find(|one| one.chat == chat)
                .unwrap_or_else(|| panic!("chat {chat} is told"))
        };
        let (lead, task) = (of(lead), of(task));
        assert_eq!(lead.workspace.as_deref(), Some("alpha"));
        assert_eq!(lead.workspace_name.as_deref(), Some("alpha"));
        assert_eq!(lead.persona.as_deref(), Some("steward"));
        assert_eq!((lead.parent, lead.task), (None, false));
        assert_eq!((task.parent, task.task), (Some(lead.chat), true));
        assert_eq!(task.workspace.as_deref(), Some("alpha"));
    }

    #[test]
    fn a_chat_outside_a_sandbox_that_went_on_from_an_earlier_run_has_its_line_told() {
        let (_dir, held, _lead, task) = two_chats();
        held.chats()
            .runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        // As a chat resumed or taken back keeps what it said: with nothing of when it was heard.
        held.tasks()
            .ledger()
            .said_again(task, vec!["Checked: 3 errors.\nMore.".to_owned()]);

        let about = told_about(&held, &held.chats().open_now());

        let told = about.iter().find(|one| one.chat == task).expect("told");
        assert_eq!(told.line.as_deref(), Some("Checked: 3 errors."));
        assert_eq!(
            report(&held, task, in_a_while()),
            Some(PhoneRead::Report {
                text: Some("Checked: 3 errors.\nMore.".to_owned())
            })
        );
    }

    #[test]
    fn the_chats_tab_is_told_each_chats_state_and_when_it_came_into_it_as_the_page_told_them() {
        let (_dir, held, lead, task) = two_chats();
        held.shown_for_phones().told(&[
            ChatStateForAPhone {
                session: lead,
                state: "waiting".to_owned(),
                since: Some(1_797_500_014_250.0),
            },
            ChatStateForAPhone {
                session: task,
                state: "working".to_owned(),
                since: None,
            },
        ]);

        let about = told_about(&held, &held.chats().open_now());

        let of = |chat: u32| about.iter().find(|one| one.chat == chat).expect("told");
        assert_eq!(
            (of(lead).chat_state.as_deref(), of(lead).last),
            (Some("waiting"), Some(1_797_500_014))
        );
        assert_eq!(
            (of(task).chat_state.as_deref(), of(task).last),
            (Some("working"), None)
        );
    }

    #[test]
    fn a_state_the_page_tells_that_is_not_one_of_the_eight_is_told_to_no_phone() {
        let (_dir, held, lead, _task) = two_chats();
        held.shown_for_phones().told(&[ChatStateForAPhone {
            session: lead,
            state: "Waiting on you: pay at example.com".to_owned(),
            since: Some(-5.0),
        }]);

        let about = told_about(&held, &held.chats().open_now());

        let lead = about.iter().find(|one| one.chat == lead).expect("told");
        assert_eq!((&lead.chat_state, lead.last), (&None, None));
    }

    /// A time no test reaches.
    fn in_a_while() -> Instant {
        Instant::now() + Duration::from_secs(600)
    }

    #[test]
    fn what_is_not_masked_by_its_time_is_not_shown() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "All done.");
        let now = Instant::now();
        assert_eq!(first_line_masked("All done.", now).as_deref(), Some("***"));
        assert_eq!(name_masked("fix-the-test", now), "***");
        assert_eq!(report(&held, lead, now), None);
        assert!(report(&held, lead, in_a_while()).is_some());
    }

    /// What a phone reads of chat `chat` in the run it is in. These chats run under no session host,
    /// so they have no id a phone would name them by.
    fn reads(held: &Held, chat: u32, what: PhoneReads) -> PhoneRead {
        read_of_the_chat(
            held,
            &ReadForAPhone {
                question: 1,
                project: "01J9PRJCT00000000000000000".into(),
                chat,
                program: String::new(),
                run: held.chats().run_of(chat).expect("a run"),
                by: "phone:01JB2Z3V5K7M9P1R3T5W7Y9A2A".into(),
                what,
                page: None,
            },
        )
    }

    /// Chat `chat` runs Claude Code and answered `text` in the run it is in.
    fn answered(held: &Held, chat: u32, text: &str) {
        held.chats()
            .runs_a_harness_for_tests(chat, purlis_core::harness::Harness::ClaudeCode);
        let run = held.chats().run_of(chat).expect("a run");
        let kind = turns::Kind::Answered { text: text.into() };
        held.tasks()
            .ledger()
            .keep_turns(|record| record.keep(chat, &run, 1, turns::Masked::of(kind)));
        held.tasks()
            .ledger()
            .said_again(chat, vec![text.to_owned()]);
    }

    /// The answers of the conversation a phone reads of chat `chat`, and whether it is told that
    /// they are all of it.
    fn conversation_read(held: &Held, chat: u32) -> (Vec<String>, bool) {
        match reads(held, chat, PhoneReads::Conversation) {
            PhoneRead::Conversation {
                entries,
                from_start,
                ..
            } => {
                let answers = entries.into_iter().map(|one| match one.kind {
                    PhoneEntryKind::Answered { text } => text,
                    other => panic!("an answer, not {other:?}"),
                });
                (answers.collect(), from_start)
            }
            other => panic!("no conversation: {other:?}"),
        }
    }

    /// As a Claude Code chat runs on macOS: its sandbox holds the commands it runs, and not its
    /// own process.
    #[test]
    fn the_conversation_of_a_claude_code_chat_whose_sandbox_holds_its_commands_alone_is_read() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let confines = purlis_core::sandbox::Confines::default();
        assert!(!confines.whole);
        held.chats().runs_so_for_tests(lead, false, Some(confines));

        let (answers, from_start) = conversation_read(&held, lead);

        assert_eq!(answers, ["The build is fixed."]);
        assert!(from_start, "that is all of it");
    }

    #[test]
    fn a_resumed_chat_is_read_and_says_that_its_earlier_messages_are_elsewhere() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "Picked up where it was.");
        held.chats().runs_so_for_tests(lead, true, None);

        assert_eq!(
            conversation_read(&held, lead),
            (vec!["Picked up where it was.".to_owned()], false)
        );
        assert_eq!(
            reads(&held, lead, PhoneReads::Report),
            PhoneRead::Report {
                text: Some("Picked up where it was.".to_owned())
            }
        );
    }

    #[test]
    fn a_chat_from_before_what_purlis_remembers_is_lost_shows_its_conversation_alone() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let began = held
            .chats()
            .id_of(lead)
            .and_then(|id| purlis_core::eventlog::written_at_ms(&id))
            .expect("its id says when it began");
        let report = || reads(&held, lead, PhoneReads::Report);
        let line = || {
            let about = told_about(&held, &held.chats().open_now());
            let one = about.into_iter().find(|one| one.chat == lead);
            one.expect("it is told of").line
        };
        let said = Some("The build is fixed.".to_owned());

        // Lost before it began: nothing of it is in doubt.
        UNKNOWN_BEFORE.set(Some(began));
        assert_eq!(report(), PhoneRead::Report { text: said.clone() });
        assert_eq!(line(), said);

        UNKNOWN_BEFORE.set(Some(began + 1));
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
        for what in [PhoneReads::Changes, PhoneReads::History] {
            assert_eq!(
                reads(&held, lead, what),
                PhoneRead::OpenOnYourComputer {
                    from_before: true,
                    waits: false
                }
            );
        }
        // An earlier process heard what it said last.
        assert!(said_last(&held, lead).is_some_and(|(_, here)| is_in_doubt(&held, lead, here)));
        assert_eq!(line().as_deref(), Some("***"));
        assert_eq!(conversation_read(&held, lead).0, ["The build is fixed."]);
    }

    #[test]
    fn the_line_a_list_shows_of_a_chat_from_before_is_the_text_its_conversation_shows() {
        let (_dir, held, lead, _task) = two_chats();
        let value = format!("{}-{}", "a value read since the start", "5p");
        purlis_core::secrets::seen::remember(&value);
        let text = format!("It works with {value} now.");
        answered(&held, lead, &text);
        held.tasks().ledger().said_last(lead, text);
        UNKNOWN_BEFORE.set(Some(u64::MAX));
        assert_eq!(
            reads(&held, lead, PhoneReads::Report),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            },
            "it is one from before"
        );
        let shown = "It works with *** now.";
        assert_eq!(conversation_read(&held, lead).0, [shown]);

        let open = held.chats().open_now();
        let about = told_about(&held, &open);
        let listed = about.iter().find(|one| one.chat == lead);
        assert_eq!(listed.expect("listed").line.as_deref(), Some(shown));
        // And so is the line of one that finished.
        assert!(said_last(&held, lead).is_some_and(|(_, here)| !is_in_doubt(&held, lead, here)));
    }

    #[test]
    fn a_chat_taken_back_at_a_start_is_from_before_whatever_the_clock_says() {
        let (_dir, held, lead, _task) = two_chats();
        let id = purlis_core::reopen::mint();
        let began = purlis_core::eventlog::written_at_ms(&id).expect("a time");
        let recorded = purlis_core::reopen::Chat {
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned(), "sleep 5".to_owned()],
            name: "sh".to_owned(),
            cwd: Some(held.root().join("workspaces").join("alpha")),
            identity: purlis_core::reopen::Identity {
                id: Some(id.clone()),
                ..Default::default()
            },
            ..Default::default()
        };
        let size = purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        };
        let record = purlis_core::reopen::Record {
            chats: vec![recorded],
            ..Default::default()
        };
        held.chats().put_back(&record, size);
        let back = held.chats().session_of_id(&id).expect("it is taken back");
        for chat in [lead, back] {
            answered(&held, chat, "The build is fixed.");
        }

        // The clock was set back between the quit and this start.
        UNKNOWN_BEFORE.set(Some(began - 60_000));

        assert!(matches!(
            reads(&held, lead, PhoneReads::Report),
            PhoneRead::Report { .. }
        ));
        assert_eq!(
            reads(&held, back, PhoneReads::Report),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
        assert_eq!(conversation_read(&held, back).0, ["The build is fixed."]);

        // So is a chat resumed from one that closed before this start.
        let closed = purlis_core::reopen::mint();
        closed_in_an_earlier_run(&held, &closed, None);
        held.chats().resumed_from_for_tests(lead, &closed);
        assert_eq!(
            reads(&held, lead, PhoneReads::Report),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
    }

    #[test]
    fn a_resumed_chat_is_from_when_the_chat_it_resumed_began() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let began = |id: &str| purlis_core::eventlog::written_at_ms(id).expect("a time");
        let resumed = "01K5XWB3QZ0000000000000000";
        let own = held.chats().id_of(lead).expect("it has an id");
        assert!(began(resumed) + 1 < began(&own));
        closed_before(&held, resumed, None);
        let report = || reads(&held, lead, PhoneReads::Report);
        let shown = PhoneRead::Report {
            text: Some("The build is fixed.".to_owned()),
        };

        UNKNOWN_BEFORE.set(Some(began(resumed) + 1));
        assert_eq!(report(), shown, "it resumed none");
        held.chats().resumed_from_for_tests(lead, resumed);
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );

        UNKNOWN_BEFORE.set(Some(began(resumed)));
        assert_eq!(report(), shown);
    }

    /// Chat `id` closed in the project, and went on from the chat `from`: one the app saw begin, so its
    /// id says when.
    fn closed_before(held: &Held, id: &str, from: Option<&str>) {
        purlis_core::secrets::seen::began_here(id);
        closed_in_an_earlier_run(held, id, from);
    }

    /// Chat `id` closed in the project before this start, and went on from the chat `from`. Each has
    /// a number of its own, as the store keeps one chat of a number.
    fn closed_in_an_earlier_run(held: &Held, id: &str, from: Option<&str>) {
        let before = purlis_core::chatrecords::every(held.root()).len();
        let number = 900 + u32::try_from(before).expect("few closed");
        let time = "2026-12-20T09:00:00Z".to_owned();
        let closed = purlis_core::chatrecords::ChatRecord {
            number,
            id: id.to_owned(),
            title: format!("steward {number}"),
            started: time.clone(),
            ended: time,
            started_by: purlis_core::chatrecords::StartedBy::Person,
            place: "alpha".to_owned(),
            earlier: Vec::new(),
            chat: Some(purlis_core::reopen::Chat {
                program: "claude".to_owned(),
                name: format!("steward {number}"),
                number: Some(number),
                identity: purlis_core::reopen::Identity {
                    id: Some(id.to_owned()),
                    resumed_from: from.map(str::to_owned),
                    ..Default::default()
                },
                ..Default::default()
            }),
        };
        purlis_core::chatrecords::keep(held.root(), &closed).expect("it is kept");
        let kept = purlis_core::chatrecords::every(held.root());
        assert_eq!(kept.len(), before + 1, "those kept before it are too");
        let kept = purlis_core::chatrecords::of_id(&kept, id).and_then(|one| one.chat.clone());
        let kept = kept.expect("it is read back");
        assert_eq!(kept.identity.resumed_from.as_deref(), from);
    }

    #[test]
    fn a_chat_resumed_from_a_resumed_chat_is_from_when_the_first_began() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let began = |id: &str| purlis_core::eventlog::written_at_ms(id).expect("a time");
        let (first, second) = ("01K5XWB3QZ0000000000000000", "01K6E8ZK6V0000000000000000");
        assert!(began(first) + 1 < began(second));
        closed_before(&held, first, None);
        closed_before(&held, second, Some(first));
        held.chats().resumed_from_for_tests(lead, second);
        let report = || reads(&held, lead, PhoneReads::Report);

        UNKNOWN_BEFORE.set(Some(began(first)));
        assert!(matches!(report(), PhoneRead::Report { .. }));

        UNKNOWN_BEFORE.set(Some(began(first) + 1));
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
    }

    #[test]
    fn a_chat_whose_beginning_cannot_be_told_shows_its_conversation_alone() {
        // Longer ago than any chat here began.
        const LONG_AGO: u64 = 1_000;
        let not_told = |how: &str, makes_it_so: &dyn Fn(&Held, u32)| {
            let (_dir, held, lead, _task) = two_chats();
            answered(&held, lead, "The build is fixed.");
            UNKNOWN_BEFORE.set(Some(LONG_AGO));
            let report = || reads(&held, lead, PhoneReads::Report);
            assert!(matches!(report(), PhoneRead::Report { .. }), "{how}");

            makes_it_so(&held, lead);

            assert_eq!(
                report(),
                PhoneRead::OpenOnYourComputer {
                    from_before: true,
                    waits: false
                },
                "{how}"
            );
            let (said, _) = conversation_read(&held, lead);
            assert_eq!(said, ["The build is fixed."], "{how}");
        };
        not_told("its arguments name a session", &|held, lead| {
            held.chats().runs_so_for_tests(lead, true, None);
        });
        not_told("it resumed a chat there is no record of", &|held, lead| {
            let chats = held.chats();
            chats.resumed_from_for_tests(lead, "01K5XWB3QZ0000000000000000");
        });
        not_told(
            "it resumed a chat that resumed one there is none of",
            &|held, lead| {
                let (first, second) = ("01K5XWB3QZ0000000000000000", "01K6E8ZK6V0000000000000000");
                closed_before(held, second, Some(first));
                held.chats().resumed_from_for_tests(lead, second);
            },
        );
        not_told("its record names no chat", &|held, lead| {
            let nobody = purlis_core::reopen::A_CHAT_NOT_NAMED;
            held.chats().resumed_from_for_tests(lead, nobody);
        });
    }

    #[test]
    fn a_chat_from_before_is_shown_whole_once_the_person_says_so_and_no_other_is() {
        let (_dir, held, lead, task) = two_chats();
        held.chats()
            .runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        UNKNOWN_BEFORE.set(Some(u64::MAX - 1));
        let withheld = PhoneRead::OpenOnYourComputer {
            from_before: true,
            waits: false,
        };
        let report = |chat| reads(&held, chat, PhoneReads::Report);
        let listed = || from_before(&held);
        assert_eq!(
            (report(lead), report(task)),
            (withheld.clone(), withheld.clone())
        );
        let before = listed();
        let sessions: Vec<u32> = before.iter().map(|one| one.session).collect();
        assert_eq!(sessions, [lead, task]);
        assert_eq!(before[0].project, "project");
        assert_eq!(&before[0].plane, held.plane_id());

        // A press drawn for another chat of that number does nothing.
        let another = purlis_core::reopen::mint();
        assert!(shown_on_phones(&held, lead, &another, true).is_err());
        assert_eq!(report(lead), withheld);
        assert_eq!(listed(), before);

        shown_on_phones(&held, lead, &before[0].chat, true).expect("it is that chat");

        let shown = PhoneRead::Report {
            text: Some("The build is fixed.".to_owned()),
        };
        assert_eq!(
            (report(lead), report(task)),
            (shown.clone(), withheld.clone())
        );
        assert!(!may_have_drawn_what_is_not_known(held.chats(), lead));
        // It is listed in its place still, with the press that takes it back.
        let mut after = before.clone();
        after[0].shown = true;
        assert_eq!(listed(), after);

        shown_on_phones(&held, lead, &before[0].chat, false).expect("it is that chat");

        assert_eq!((report(lead), report(task)), (withheld.clone(), withheld));
        assert_eq!(listed(), before);
    }

    #[test]
    fn a_press_changes_nothing_of_a_chat_that_is_not_listed_for_it() {
        let (_dir, held, lead, task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let id = |chat| held.chats().id_of(chat).expect("it has an id");
        let press = |chat, whole| shown_on_phones(&held, chat, &id(chat), whole);
        let whole = |chat| purlis_core::secrets::seen::is_shown_whole(&id(chat));

        // Phones are shown this one whole as it is.
        UNKNOWN_BEFORE.set(Some(1_000));
        assert_eq!(held_back(held.chats(), lead), None);
        assert!(press(lead, true).is_err());
        assert!(!whole(lead));

        // Held back, and a shell tab, which no phone reads.
        UNKNOWN_BEFORE.set(Some(u64::MAX - 1));
        assert!(may_have_drawn_what_is_not_known(held.chats(), task));
        assert!(!is_read(held.chats(), task));
        assert!(press(task, true).is_err());
        assert!(!whole(task));

        // One is taken back only where it was said, and said only once.
        assert!(press(lead, false).is_err());
        press(lead, true).expect("it is listed");
        assert!(press(lead, true).is_err());
        assert!(whole(lead));
    }

    /// The person's press is of what began before; a value a chat was handed that is not masked is
    /// known not to be, so no press shows that chat.
    #[test]
    fn no_press_shows_a_chat_that_was_handed_a_value_that_is_not_masked() {
        let (_dir, held, lead, task) = two_chats();
        held.chats()
            .runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        UNKNOWN_BEFORE.set(Some(u64::MAX - 1));
        let id = |chat| held.chats().id_of(chat).expect("it has an id");
        shown_on_phones(&held, lead, &id(lead), true).expect("it is listed");
        assert!(matches!(
            reads(&held, lead, PhoneReads::Report),
            PhoneRead::Report { .. }
        ));

        for chat in [lead, task] {
            held.chats().handed_one_not_masked(chat, None);
        }

        // Neither the one pressed before, nor one pressed now.
        assert!(from_before(&held).is_empty());
        assert!(shown_on_phones(&held, task, &id(task), true).is_err());
        for chat in [lead, task] {
            assert_eq!(
                reads(&held, chat, PhoneReads::Report),
                PhoneRead::OpenOnYourComputer {
                    from_before: false,
                    waits: false
                }
            );
            assert_eq!(held_back(held.chats(), chat), Some(false));
            assert_eq!(began_with_all_known(held.chats(), chat), None);
        }
    }

    /// #10619: what a chat read may still be to be heard of from its home, and no press answers that.
    #[test]
    fn no_press_shows_a_chat_that_is_in_doubt_or_marked() {
        let (_dir, held, lead, task) = two_chats();
        let chats = held.chats();
        chats.runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        UNKNOWN_BEFORE.set(Some(u64::MAX - 1));
        let id = |chat| chats.id_of(chat).expect("it has an id");
        let listed = || -> Vec<(u32, bool)> {
            let rows = from_before(&held);
            rows.iter().map(|one| (one.session, one.shown)).collect()
        };
        let is_read = |chat| {
            let read = reads(&held, chat, PhoneReads::Report);
            matches!(read, PhoneRead::Report { .. })
        };
        // One is pressed before, and one never.
        shown_on_phones(&held, lead, &id(lead), true).expect("it is listed");
        let both = [(lead, true), (task, false)];
        assert_eq!(listed(), both);
        let are_kept = |how: &str, waits: bool| {
            assert!(listed().is_empty(), "{how}");
            for chat in [lead, task] {
                for whole in [true, false] {
                    let pressed = shown_on_phones(&held, chat, &id(chat), whole);
                    assert!(pressed.is_err(), "{how}");
                }
                for what in [PhoneReads::Report, PhoneReads::Changes, PhoneReads::History] {
                    let withheld = PhoneRead::OpenOnYourComputer {
                        from_before: false,
                        waits,
                    };
                    assert_eq!(reads(&held, chat, what), withheld, "{how}");
                }
                assert_eq!(held_back(chats, chat), Some(false), "{how}");
                assert_eq!(began_with_all_known(chats, chat), None, "{how}");
            }
        };
        let none = std::collections::BTreeSet::new;

        chats.awaits_its_home();
        are_kept("the home is waited for", true);
        chats.home_is_heard(none());
        assert_eq!(listed(), both, "the press before still holds");
        assert!(is_read(lead) && !is_read(task));

        for chat in [lead, task] {
            chats.is_named_by_its_host(chat);
        }
        are_kept("its host named it", false);
        chats.asks_its_home();
        chats.home_is_heard(none());
        assert_eq!(listed(), both);

        let to_come = [lead, task].map(|chat| (chat, Some(id(chat))));
        chats.home_is_heard(to_come.into());
        are_kept("its list is to come", false);
        chats.home_is_heard(none());
        assert_eq!(listed(), both);

        for chat in [lead, task] {
            chats.handed_one_not_masked(chat, None);
        }
        are_kept("it is marked", false);
        chats.home_is_heard(none());
        are_kept("a mark stays", false);
    }

    #[test]
    fn a_phone_is_told_of_the_press_only_where_there_is_one() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        UNKNOWN_BEFORE.set(Some(u64::MAX - 1));
        let report = || reads(&held, lead, PhoneReads::Report);
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
        assert_eq!(held_back(held.chats(), lead), Some(true));

        held.chats().has_no_id_for_tests(lead);

        assert!(from_before(&held).is_empty(), "there is none to press");
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        );
        // The screen asks the same.
        assert_eq!(held_back(held.chats(), lead), Some(false));
    }

    #[test]
    fn a_chat_resumed_from_one_the_person_shows_whole_is_shown_whole_too() {
        let (_dir, held, lead, task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        answered(&held, task, "The build is fixed.");
        let resumed = held.chats().id_of(task).expect("it has an id");
        // It goes on from a chat purlis keeps no record of.
        let first = "01K5XWB3QZ0000000000000000";
        held.chats().resumed_from_for_tests(task, first);
        held.chats().resumed_from_for_tests(lead, &resumed);
        UNKNOWN_BEFORE.set(Some(1_000));
        let report = || reads(&held, lead, PhoneReads::Report);
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );

        shown_on_phones(&held, task, &resumed, true).expect("it is that chat");

        assert!(matches!(report(), PhoneRead::Report { .. }));

        // The press that takes it back is on the resumed one too, and takes both back.
        let own = held.chats().id_of(lead).expect("it has an id");
        shown_on_phones(&held, lead, &own, false).expect("it is listed as shown");
        assert_eq!(
            report(),
            PhoneRead::OpenOnYourComputer {
                from_before: true,
                waits: false
            }
        );
        assert!(!purlis_core::secrets::seen::is_shown_whole(&resumed));
    }

    #[test]
    fn a_press_on_a_resumed_chat_leaves_the_one_it_resumed_and_its_siblings_as_they_were() {
        let (_dir, held, first, pressed) = two_chats();
        let size = purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        };
        let chat = purlis_core::reopen::Chat {
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned(), "sleep 5".to_owned()],
            name: "sh".to_owned(),
            cwd: Some(held.root().join("workspaces").join("alpha")),
            ..Default::default()
        };
        let sibling = held.chats().start(&chat, size).expect("it runs");
        let id = |chat| held.chats().id_of(chat).expect("it has an id");
        // The first goes on from a chat purlis keeps no record of, so all three are held back by that.
        let gone = "01K5XWB3QZ0000000000000000";
        held.chats().resumed_from_for_tests(first, gone);
        for resumed in [pressed, sibling] {
            held.chats().resumed_from_for_tests(resumed, &id(first));
        }
        for chat in [first, pressed, sibling] {
            answered(&held, chat, "The build is fixed.");
        }
        UNKNOWN_BEFORE.set(Some(1_000));
        let are_held_back =
            || [first, pressed, sibling].map(|chat| held_back(held.chats(), chat).is_some());
        assert_eq!(are_held_back(), [true, true, true]);

        shown_on_phones(&held, pressed, &id(pressed), true).expect("it is that chat");

        assert_eq!(are_held_back(), [true, false, true]);
    }

    #[test]
    fn a_look_up_that_a_press_overtakes_does_not_keep_a_resumed_chat_held_back() {
        let (_dir, held, lead, task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        answered(&held, task, "The build is fixed.");
        let resumed = held.chats().id_of(task).expect("it has an id");
        // Both go on from one that closed in an earlier run, so when that began is known for good.
        let first = "01K5XWB3QZ0000000000000000";
        closed_in_an_earlier_run(&held, first, None);
        held.chats().resumed_from_for_tests(task, first);
        held.chats().resumed_from_for_tests(lead, &resumed);
        UNKNOWN_BEFORE.set(Some(1_000));
        assert_eq!(held.chats().began_at(lead), Some(0));
        let is_kept_late = held.chats().a_look_up_kept_late_for_tests(lead);
        assert_eq!(held_back(held.chats(), lead), Some(true));

        shown_on_phones(&held, task, &resumed, true).expect("it is that chat");
        is_kept_late();

        assert_eq!(held_back(held.chats(), lead), None);
    }

    #[test]
    fn a_press_ends_as_more_becomes_unknown_while_the_app_runs() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        let (dir, held, lead, task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        answered(&held, task, "The build is fixed.");
        let id = |chat| held.chats().id_of(chat).expect("it has an id");
        seen::keep_in_for_tests(dir.path());
        let unknown = seen::unknown_before().expect("there was no file");
        seen::more_becomes_unknown_for_tests(unknown);
        // The task's chat was resumed from the lead's since, so it is held back by that one alone.
        held.chats().resumed_from_for_tests(task, &id(lead));
        seen::began_here(&id(task));
        assert!(seen::began(&id(task)) >= Some(unknown));
        let are_held_back = || [lead, task].map(|chat| held_back(held.chats(), chat));
        assert_eq!(are_held_back(), [Some(true), Some(true)]);
        shown_on_phones(&held, lead, &id(lead), true).expect("it is that chat");
        assert_eq!(are_held_back(), [None, None]);

        // The clock was set back meanwhile, so the time before which something is unknown is the same.
        seen::more_becomes_unknown_for_tests(1);
        assert_eq!(seen::unknown_before(), Some(unknown));
        seen::began_here(&id(task));

        assert_eq!(are_held_back(), [Some(true), Some(true)]);
        let listed = from_before(&held);
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|one| !one.shown));
    }

    #[test]
    fn a_shell_tab_has_neither_its_branch_nor_a_line_told_nor_is_it_finished() {
        let (_dir, held, _lead, task) = two_chats();
        held.tasks()
            .ledger()
            .said_again(task, vec!["Said before.".to_owned()]);
        let told = || {
            let about = told_about(&held, &held.chats().open_now());
            let one = about.into_iter().find(|one| one.chat == task);
            let one = one.expect("the tab is told of");
            (one.branch, one.line)
        };
        let finished = || {
            let waiting = waiting_of(&held, &held.chats().open_now());
            waiting.iter().any(|one| one.chat == task)
        };

        assert_eq!(told(), (None, None));
        assert!(!finished());
        assert_eq!(
            reads(&held, task, PhoneReads::Report),
            PhoneRead::OpenOnYourComputer {
                from_before: false,
                waits: false
            }
        );

        // The same of a chat a harness runs is told.
        held.chats()
            .runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        assert_eq!(
            told(),
            (
                Some("fix-the-test".to_owned()),
                Some("Said before.".to_owned())
            )
        );
        assert!(finished());
    }

    #[test]
    fn a_value_a_command_read_in_a_chat_is_masked_in_what_a_phone_reads() {
        use purlis_core::hookwire::{Answer, VaultValueReadAsk};
        let (_dir, held, lead, task) = two_chats();
        // Built from parts so no line of this file holds the value whole.
        let value = format!("{}-{}", "Hn4told", "by-its-command-9w");
        answered(&held, lead, &format!("It is {value}, as asked."));
        let tells = |chat: u32, value: &str| {
            let told = VaultValueReadAsk {
                chat,
                value: value.to_owned(),
                kept_at_home: None,
            };
            crate::vaults::value_read_in_chat(&held, &told)
        };
        assert!(matches!(tells(999, &value), Answer::No { .. }));
        assert_eq!(
            conversation_read(&held, lead).0,
            [format!("It is {value}, as asked.")],
            "a chat that is not open tells nothing"
        );

        assert!(matches!(tells(lead, &value), Answer::Said { .. }));

        assert_eq!(conversation_read(&held, lead).0, ["It is ***, as asked."]);
        for refused in ["q7z", "      ", &"x".repeat(1 << 20)] {
            assert!(matches!(tells(lead, refused), Answer::No { .. }));
        }
        // Once a chat is closed, what it told is no open chat's.
        assert!(matches!(tells(task, &value), Answer::Said { .. }));
        assert!(held.values_told().has(task));
        let _ = held.close_chat(task);
        assert!(!held.values_told().has(task) && held.values_told().has(lead));
    }

    /// Has chat `chat` say that it read `value`: whether the window masks it from then on.
    fn tells(held: &Held, chat: u32, value: &str, kept_at_home: Option<u64>) -> bool {
        let told = purlis_core::hookwire::VaultValueReadAsk {
            chat,
            value: value.to_owned(),
            kept_at_home,
        };
        let answer = crate::vaults::value_read_in_chat(held, &told);
        matches!(answer, purlis_core::hookwire::Answer::Said { .. })
    }

    /// #10619: what is let go of to make room says which chats it is of, and who had their words.
    #[test]
    fn a_value_let_go_of_keeps_from_a_phone_each_chat_that_had_its_readers_words_and_no_other() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        let (_dir, held, lead, task) = two_chats();
        let (other, brought) = (two_chats_in(&held), two_chats_in(&held));
        let id_of = |chat| held.chats().id_of(chat).expect("it has an id");
        for chat in [task, brought] {
            answered(&held, chat, "The build is fixed.");
        }
        assert!(tells(&held, lead, "Hn4told-by-the-lead-9w", None));
        held.chats().hands_words_to(lead, task, None);
        // A brief is given to a number that has no id yet.
        held.chats().hands_words_to(task, 999, None);
        let begun = purlis_core::reopen::mint();
        held.chats().is_known_by(999, &begun);
        held.chats().hands_words_to(other, brought, None);
        held.values_told().closed(lead);
        assert!(!seen::is_marked(&id_of(lead)), "it is still masked");
        assert!(!is_kept_from_a_phone(&held, task));

        takes_all_the_room();

        for one in [&id_of(lead), &id_of(task), &begun] {
            assert!(seen::is_marked(one));
        }
        for one in [other, brought] {
            assert!(!seen::is_marked(&id_of(one)));
        }
        assert!(is_kept_from_a_phone(&held, task));
        assert!(!is_kept_from_a_phone(&held, brought));
    }

    /// #10619: a list of which not every chat is known goes last and marks every chat, so the steps a chat takes
    /// make none: it reads a value, gives its words to others, is resumed and closes.
    #[test]
    fn a_value_read_in_a_chat_leaves_no_list_of_which_not_every_chat_is_known() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        let (_dir, held, lead, task) = two_chats();
        for (chat, value) in [
            (lead, "Hn4told-by-the-lead-9w"),
            (task, "Jc7told-by-the-task-2p"),
            (task, "Hn4told-by-the-lead-9w"),
        ] {
            assert!(tells(&held, chat, value, None));
        }
        held.chats().hands_words_to(lead, task, None);
        held.chats().hands_words_to(task, 999, None);
        held.chats().is_known_by(999, &purlis_core::reopen::mint());
        held.chats().hands_words_to(task, lead, None);
        let _ = held.close_chat(task);
        assert_eq!(seen::lists_not_known_for_tests(), 0);

        // One whose reader has no id does make one.
        let told = seen::Teller::default().tell("told-by-no-known-chat-Rk3");
        assert_eq!(told, Ok(()));
        assert_eq!(seen::lists_not_known_for_tests(), 1);
    }

    /// Closed chats tell so much that what any other closed one told is let go of.
    fn takes_all_the_room() {
        use purlis_core::secrets::seen;
        for at in 0..seen::TOLD_AT_MOST / seen::A_CHAT_TELLS_AT_MOST {
            // One byte over and over, so there is no part of it to look for.
            let much = "z".repeat(seen::A_CHAT_TELLS_AT_MOST - at);
            assert_eq!(seen::Teller::default().tell(&much), Ok(()));
        }
    }

    /// #10619: where it is not known which chats had a value's words, a phone reads nothing of any chat there
    /// is, and all of one that begins after.
    #[test]
    fn a_value_let_go_of_that_reached_no_known_chat_keeps_each_chat_there_is_from_a_phone() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        let remembered = tempfile::tempdir().expect("a folder");
        seen::starts_again_for_tests(Some(remembered.path().to_path_buf()));
        let (_dir, held, lead, task) = two_chats();
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        let told = seen::Teller::default().tell("told-by-no-known-chat-Rk3");
        assert_eq!(told, Ok(()));
        assert!(!is_kept_from_a_phone(&held, lead) && !is_kept_from_a_phone(&held, task));

        takes_all_the_room();

        assert!(is_kept_from_a_phone(&held, lead) && is_kept_from_a_phone(&held, task));
        let after = two_chats_in(&held);
        answered(&held, after, "The build is fixed.");
        assert!(!is_kept_from_a_phone(&held, after));
    }

    /// #10619: a chat's record goes while the list it is on is still kept, so it is on no list as that one goes.
    #[test]
    fn a_chat_resumed_from_one_with_no_record_is_kept_from_a_phone_once_a_list_that_had_it_goes() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        let remembered = tempfile::tempdir().expect("a folder");
        seen::starts_again_for_tests(Some(remembered.path().to_path_buf()));
        let (_dir, held, lead, task) = two_chats();
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        let gone = purlis_core::reopen::mint();
        closed_in_an_earlier_run(&held, &gone, None);
        held.chats().resumed_from_for_tests(lead, &gone);
        let told = seen::Teller::default().tell_read_by("told-to-the-one-gone-Rk3", Some(&gone));
        assert_eq!(told, Ok(()));
        assert!(!is_kept_from_a_phone(&held, lead));

        // As the app does once the last record is past what is kept.
        std::fs::remove_file(purlis_core::chatrecords::path(held.root())).expect("it is there");
        seen::have_no_record(&[gone].into());
        assert!(!is_kept_from_a_phone(&held, lead), "its value is masked");

        takes_all_the_room();

        assert!(is_kept_from_a_phone(&held, lead));
        assert!(!is_kept_from_a_phone(&held, task));
    }

    /// What a phone's list shows of chat `chat`.
    fn the_list_has(held: &Held, chat: u32) -> Option<ChatAbout> {
        let about = told_about(held, &held.chats().open_now());
        about.into_iter().find(|one| one.chat == chat)
    }

    /// #10619: a phone is told whether it may be shown a chat by itself soon.
    #[test]
    fn a_phone_is_told_where_a_chat_is_kept_from_it_only_until_the_home_is_heard() {
        let (_dir, held, lead, task) = two_chats();
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        let read = |chat| reads(&held, chat, PhoneReads::Conversation);
        let kept = |waits| PhoneRead::OpenOnYourComputer {
            from_before: false,
            waits,
        };
        held.chats().awaits_its_home();
        assert_eq!([lead, task].map(read), [kept(true), kept(true)]);

        // One that is marked is not shown once the home was heard either.
        held.chats().handed_one_not_masked(task, None);
        assert_eq!([lead, task].map(read), [kept(true), kept(false)]);

        crate::homefacts::answers_for_tests(&held, purlis_core::decider::HomeHolds::default());
        assert_eq!(conversation_read(&held, lead).0, ["The build is fixed."]);
        assert_eq!(read(task), kept(false));

        // Once the home answered nothing waits: what it names is refused until that is settled.
        let its_id = held.chats().id_of(lead);
        held.chats()
            .home_is_heard(std::collections::BTreeSet::from([(lead, its_id)]));
        assert_eq!(read(lead), kept(false));
        held.chats()
            .home_is_heard(std::collections::BTreeSet::new());
        assert_eq!(conversation_read(&held, lead).0, ["The build is fixed."]);
        // And so is one its host names.
        held.chats().is_named_by_its_host(lead);
        assert_eq!(read(lead), kept(false));
        held.chats().asks_its_home();
        held.chats()
            .home_is_heard(std::collections::BTreeSet::new());
        assert_eq!(conversation_read(&held, lead).0, ["The build is fixed."]);
    }

    /// #10619: whether a chat is read and whether it waits are of one moment, however often the home is heard.
    #[test]
    fn a_chat_that_only_waits_is_never_said_to_be_refused_as_the_home_is_heard() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let chats = held.chats();
        let run = chats.run_of(lead).expect("its run");
        let waits = PhoneRead::OpenOnYourComputer {
            from_before: false,
            waits: true,
        };
        let is_over = std::sync::atomic::AtomicBool::new(false);
        let other = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !is_over.load(std::sync::atomic::Ordering::SeqCst) {
                    chats.awaits_its_home();
                    chats.hears_the_home(std::collections::BTreeSet::new());
                }
            });
            let mut said = (0..20_000).filter_map(|_| not_read(chats, lead, &run));
            let other = said.find(|said| *said != waits);
            is_over.store(true, std::sync::atomic::Ordering::SeqCst);
            other
        });
        assert_eq!(other, None);
    }

    /// #10619: a value makes room as a phone's list is made, after it was asked whether the chat is in doubt.
    #[test]
    fn what_a_list_shows_of_a_chat_is_a_mask_where_a_value_is_let_go_of_as_it_is_made() {
        use purlis_core::secrets::seen;
        if !purlis_core::testrun::has_the_process_to_itself() {
            return;
        }
        // The line of each, its name, its branch, and the line of a finished one.
        let every: [fn(&Held, u32) -> Option<String>; 4] = [
            |held, chat| the_list_has(held, chat)?.line,
            |held, chat| {
                let name = [(chat, held.chats().shown_name(chat))];
                let in_doubt = |chat| held.chats().may_repeat_one_not_masked(chat);
                named(name, &in_doubt).pop().map(|one| one.name)
            },
            |held, chat| the_list_has(held, chat)?.branch,
            |held, chat| {
                let (said, heard_here) = said_last(held, chat)?;
                let one = Waiting {
                    chat,
                    said,
                    heard_here,
                };
                let in_doubt = |one: &Waiting| is_in_doubt(held, one.chat, one.heard_here);
                finished(vec![one], &FirstSeen::default(), 1, &in_doubt)
                    .pop()?
                    .says
            },
        ];
        for (at, shown) in every.into_iter().enumerate() {
            let (_dir, held, _lead, task) = two_chats();
            answered(&held, task, "The build is fixed.");
            let id = held.chats().id_of(task).expect("it has an id");
            let before = shown(&held, task).expect("it is shown");
            assert_ne!(before, forphone::MASK, "{at}");

            // Marked first, and then what it was told is masked no more.
            AS_IT_IS_MASKED.set(Some(Box::new(move || seen::handed_one_not_masked(&id))));

            assert_eq!(shown(&held, task).as_deref(), Some(forphone::MASK), "{at}");
            assert!(AS_IT_IS_MASKED.take().is_none(), "{at}: it was let go of");
        }
    }

    /// Whether a phone reads nothing that chat `chat` may repeat: no read of it is answered, its line
    /// in a list is a mask, and its asks are masks.
    fn is_kept_from_a_phone(held: &Held, chat: u32) -> bool {
        let every = [
            PhoneReads::Conversation,
            PhoneReads::Report,
            PhoneReads::Changes,
            PhoneReads::History,
        ];
        let not_read = every
            .into_iter()
            .filter(|what| {
                reads(held, chat, *what)
                    == PhoneRead::OpenOnYourComputer {
                        from_before: false,
                        waits: false,
                    }
            })
            .count();
        let line = told_about(held, &held.chats().open_now())
            .into_iter()
            .find(|one| one.chat == chat)
            .and_then(|one| one.line);
        let is_a_mask = line.as_deref() == Some(forphone::MASK);
        let in_doubt = may_have_drawn_what_is_not_known(held.chats(), chat);
        assert_eq!((not_read == 4, is_a_mask), (in_doubt, in_doubt));
        in_doubt
    }

    #[test]
    fn a_phone_reads_nothing_a_chat_may_repeat_once_it_was_handed_a_value_that_is_not_masked() {
        let most = purlis_core::hookwire::A_VALUE_TOLD_IS_AT_MOST;
        // Said to be too long, longer than is taken, and one past the most of one chat.
        for (first, then) in [(0, 0), (0, most + 1), (4, most)] {
            let (_dir, held, lead, task) = two_chats();
            for chat in [lead, task] {
                answered(&held, chat, "The build is fixed.");
            }
            for at in 0..first {
                assert!(tells(&held, lead, &format!("{at}").repeat(most), None));
            }
            assert_eq!(conversation_read(&held, lead).0, ["The build is fixed."]);

            assert!(!tells(&held, lead, &"y".repeat(then), None));

            assert!(is_kept_from_a_phone(&held, lead), "{first} and {then}");
            assert_eq!(conversation_read(&held, task).0, ["The build is fixed."]);
        }
    }

    #[test]
    fn an_ordinary_value_read_with_a_window_there_changes_nothing_a_phone_reads() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        let read_now = || {
            let every = [
                PhoneReads::Conversation,
                PhoneReads::Report,
                PhoneReads::Changes,
            ];
            let list = told_about(&held, &held.chats().open_now());
            (every.map(|what| reads(&held, lead, what)), list)
        };
        let before = read_now();

        let value = format!("{}-{}", "Kd7short", "and-ordinary-2v");
        assert!(tells(&held, lead, &value, None));

        assert_eq!(read_now(), before);
        assert!(!is_kept_from_a_phone(&held, lead));
    }

    #[test]
    fn a_value_the_home_alone_masks_keeps_its_chat_from_a_phone_too() {
        let (_dir, held, lead, _task) = two_chats();
        answered(&held, lead, "The build is fixed.");
        assert!(!tells(&held, lead, "", Some(4)));
        assert!(is_kept_from_a_phone(&held, lead));
    }

    #[test]
    fn a_chat_that_goes_on_from_one_handed_a_value_that_is_not_masked_is_kept_from_a_phone_too() {
        let (_dir, held, lead, task) = two_chats();
        let (first, second) = (purlis_core::reopen::mint(), purlis_core::reopen::mint());
        closed_in_an_earlier_run(&held, &first, None);
        closed_in_an_earlier_run(&held, &second, Some(&first));
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
            held.chats().resumed_from_for_tests(chat, &second);
        }
        assert!(!is_kept_from_a_phone(&held, lead));

        // The chat of that id, whose number is another's now.
        held.chats().handed_one_not_masked(task, Some(&first));

        assert!(is_kept_from_a_phone(&held, lead));
        assert!(is_kept_from_a_phone(&held, task));
        // By the first one's id: its own is not marked.
        let id = held.chats().id_of(lead).expect("it has an id");
        assert!(purlis_core::secrets::seen::is_marked(&first));
        assert!(!purlis_core::secrets::seen::is_marked(&id));

        // Nor is it told apart once it is closed, or started again.
        let again = two_chats_in(&held);
        held.chats().followed(lead, again);
        assert!(held.chats().may_repeat_one_not_masked(again));
        held.chats().close(lead).expect("it closes");
        assert!(held.chats().may_repeat_one_not_masked(lead));
    }

    /// Another chat of the project, which goes on from none: its number.
    fn two_chats_in(held: &Held) -> u32 {
        let chat = purlis_core::reopen::Chat {
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned(), "sleep 5".to_owned()],
            name: "sh".to_owned(),
            cwd: Some(held.root().join("workspaces").join("alpha")),
            ..Default::default()
        };
        let size = purlis_core::engine::Size {
            columns: 80,
            rows: 24,
        };
        held.chats().start(&chat, size).expect("it runs")
    }

    #[test]
    fn the_names_of_a_chat_that_may_repeat_what_is_not_masked_are_a_mask_on_a_phone() {
        let (_dir, held, lead, task) = two_chats();
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        let branch = || {
            let about = told_about(&held, &held.chats().open_now());
            let its = about.into_iter().find(|one| one.chat == task);
            its.and_then(|one| one.branch)
        };
        let name = |chat| {
            let one = [(chat, held.chats().shown_name(chat))];
            let in_doubt = |chat| held.chats().may_repeat_one_not_masked(chat);
            named(one, &in_doubt).pop().map(|one| one.name)
        };
        let shown = [lead, task].map(|chat| held.chats().shown_name(chat).expect("it has one"));
        assert_eq!(branch().as_deref(), Some("fix-the-test"));
        assert_eq!([lead, task].map(name), shown.clone().map(Some));
        assert_eq!(chain(held.chats(), task), shown);

        held.chats().handed_one_not_masked(task, None);

        assert_eq!(branch().as_deref(), Some(forphone::MASK));
        assert_eq!(name(task).as_deref(), Some(forphone::MASK));
        assert_eq!(name(lead).as_ref(), Some(&shown[0]));
        let by_number = [shown[0].clone(), format!("chat {task}")];
        assert_eq!(chain(held.chats(), task), by_number);
    }

    #[test]
    fn a_task_that_may_repeat_what_is_not_masked_is_a_mask_in_the_chat_that_started_it() {
        let (_dir, held, lead, task) = two_chats();
        answered(&held, lead, "I start a task.");
        crate::turnfeed::task_started(&held, task);
        let named = || match reads(&held, lead, PhoneReads::Conversation) {
            PhoneRead::Conversation { entries, .. } => entries
                .into_iter()
                .filter_map(|one| match one.kind {
                    PhoneEntryKind::Task { chat, name, .. } => Some((chat, name)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            other => panic!("no conversation: {other:?}"),
        };
        let shown = held.chats().shown_name(task).expect("it has one");
        assert_eq!(named(), [(task, shown)]);

        held.chats().handed_one_not_masked(task, None);

        assert_eq!(named(), [(task, forphone::MASK.to_owned())]);
    }

    /// Whether the calling test, `name` here, has this process to itself: where it has not, it was run
    /// again in a child that is its own.
    fn is_alone(name: &str) -> bool {
        const ALONE: &str = "PHONEREADS_TEST_IS_ALONE";
        if std::env::var_os(ALONE).is_some() {
            return true;
        }
        let test = format!(
            "{}::{name}",
            module_path!().split_once("::").expect("in the crate").1
        );
        purlis_core::testrun::rerun(&[&test], &[(ALONE, "1".as_ref())]);
        false
    }

    /// The marks have a file of their own, so what is read here turns on nothing the masks keep.
    #[test]
    fn a_phone_reads_nothing_of_such_a_chat_once_the_app_starts_again_whatever_became_of_the_marks()
    {
        use purlis_core::secrets::seen;
        if !is_alone(
            "a_phone_reads_nothing_of_such_a_chat_once_the_app_starts_again_whatever_became_of_the_marks",
        ) {
            return;
        }
        let full: Vec<String> = (0..4096).map(|at| format!("{at:026}")).collect();
        let full = serde_json::json!({ "v": 1, "chats": full }).to_string();
        // What stands in the file at the next start, and whether every chat from before is kept too.
        let cases = [
            ("as it was", None, false),
            ("emptied", Some(""), true),
            ("another version's", Some(r#"{"v":2}"#), true),
            ("full", Some(full.as_str()), true),
            ("no folder", None, true),
        ];
        for (how, stands, all_from_before) in cases {
            let kept = tempfile::tempdir().expect("a folder");
            let file = kept.path().join("marked-chats");
            let folder = Some(kept.path().to_path_buf());
            seen::starts_again_for_tests(folder.clone());
            let (_dir, held, lead, task) = two_chats();
            for chat in [lead, task] {
                answered(&held, chat, "The build is fixed.");
            }
            // By its id alone: no number outlives a start.
            let id = held.chats().id_of(lead).expect("it has an id");
            if how != "full" {
                seen::handed_one_not_masked(&id);
            }

            // Stopped here, with nothing written as it ends.
            if let Some(stands) = stands {
                std::fs::write(&file, stands).expect("written");
            }
            seen::starts_again_for_tests(folder.filter(|_| how != "no folder"));
            if how == "full" {
                seen::handed_one_not_masked(&id);
            }

            assert!(is_kept_from_a_phone(&held, lead), "{how}");
            assert_eq!(is_kept_from_a_phone(&held, task), all_from_before, "{how}");
            // One that begins now is read as before.
            let next = two_chats_in(&held);
            assert!(!held.chats().may_repeat_one_not_masked(next), "{how}");
        }
    }

    #[test]
    fn a_chat_that_cannot_say_what_it_goes_on_from_is_kept_from_a_phone_once_one_is_not_masked() {
        let (_dir, held, lead, task) = two_chats();
        for chat in [lead, task] {
            answered(&held, chat, "The build is fixed.");
        }
        held.chats().runs_so_for_tests(lead, true, None);
        let is_kept = |chat| held.chats().may_repeat_one_not_masked(chat);

        let another = purlis_core::reopen::mint();
        held.chats().handed_one_not_masked(999, Some(&another));

        assert!(is_kept(lead), "its arguments name a session");
        assert!(!is_kept(task));
    }

    #[test]
    fn a_chat_started_again_after_it_was_handed_a_value_that_is_not_masked_is_kept_from_a_phone() {
        let (_dir, held, lead, task) = two_chats();
        assert!(!tells(&held, lead, "", None));
        assert!(!held.chats().may_repeat_one_not_masked(task));

        held.chats().followed(lead, task);

        assert!(held.chats().may_repeat_one_not_masked(task));
    }

    #[test]
    fn a_chat_is_read_in_the_run_the_phone_saw_however_it_runs() {
        let (_dir, held, _lead, task) = two_chats();
        let chats = held.chats();
        let run = chats.run_of(task).expect("it is in a run");
        assert_eq!(
            not_read(chats, task, &run),
            Some(PhoneRead::OpenOnYourComputer {
                from_before: false,
                waits: false
            }),
            "a shell tab is not read"
        );
        // In no sandbox.
        chats.runs_a_harness_for_tests(task, purlis_core::harness::Harness::ClaudeCode);
        assert_eq!(not_read(chats, task, &run), None);
        assert_eq!(not_read(chats, task, "R0"), Some(PhoneRead::Gone {}));
        assert_eq!(not_read(chats, 999, &run), Some(PhoneRead::Gone {}));
    }

    #[test]
    fn a_conversation_is_read_a_page_at_a_time_of_the_run_named_and_masked_as_it_is_read() {
        let (_dir, held, lead, _task) = two_chats();
        // Built from parts so no line of this file holds the value whole.
        let value = format!("{}-{}", "conversation words", "k3x7");
        let answered = |text: String| turns::Kind::Answered { text };
        held.tasks().ledger().keep_turns(|record| {
            let prompt = turns::Kind::Asked {
                text: "Fix the build.".into(),
            };
            record.prompted(lead, "R1", 1, turns::Masked::of(prompt));
            record.turn_began(lead, "R1");
            for at in 2..=60 {
                let said = answered(format!("{at}: used {value}."));
                record.keep(lead, "R1", at * 1000, turns::Masked::of(said));
            }
        });
        purlis_core::secrets::seen::remember(&value);
        let read = |page| match conversation(&held, lead, "R1", page) {
            PhoneRead::Conversation {
                entries,
                earlier,
                from_start,
                ..
            } => (entries, earlier, from_start),
            other => panic!("{other:?}"),
        };

        let (newest, earlier, from_start) = read(None);
        assert_eq!((newest.len(), earlier), (50, Some(11)));
        assert!(from_start);
        for one in &newest {
            let PhoneEntryKind::Answered { text } = &one.kind else {
                panic!("{one:?}");
            };
            assert_eq!(text, &format!("{}: used ***.", one.at));
        }

        let (oldest, earlier, _) = read(Some(PhonePage::Before(11)));
        assert_eq!((oldest.len(), earlier), (10, None));
        assert_eq!(
            oldest[0].kind,
            PhoneEntryKind::Asked {
                text: "Fix the build.".into()
            }
        );
        assert_eq!(oldest[0].turn, Some(1));
        let (after, _, _) = read(Some(PhonePage::After(59)));
        assert_eq!(after.iter().map(|one| one.id).collect::<Vec<_>>(), [60]);

        assert_eq!(
            conversation(&held, lead, "R0", None),
            PhoneRead::Conversation {
                entries: Vec::new(),
                earlier: None,
                from_start,
                cursor: None,
            },
            "a run nothing was heard of yet has an empty one"
        );
    }

    fn waiting(chat: u32) -> Waiting {
        Waiting {
            chat,
            said: format!("Chat {chat} is done.\nThe rest."),
            heard_here: true,
        }
    }

    fn hunk(old_start: u32, old_lines: u32, new_start: u32, new_lines: u32) -> GitHunk {
        GitHunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
        }
    }

    fn numbered(lines: usize) -> Vec<String> {
        (1..=lines).map(|n| format!("line {n}")).collect()
    }

    #[test]
    fn the_first_line_said_is_shown_trimmed_and_cut_where_it_is_long() {
        assert_eq!(
            first_line_masked("\n  All tests pass.  \nThen more.", in_a_while()).as_deref(),
            Some("All tests pass.")
        );
        let long = "é".repeat(150);
        let shown = first_line_masked(&long, in_a_while()).expect("plain words are shown");
        assert!(shown.ends_with('…'), "{shown}");
        assert!(shown.len() <= MOST_SAYS_BYTES + '…'.len_utf8(), "{shown}");
    }

    #[test]
    fn a_first_line_in_doubt_is_a_mask_alone_and_a_later_one_changes_nothing_of_it() {
        for in_doubt in ["done\u{1b}[0m\nmore", "\n\ndone\u{1b}[2Aover"] {
            assert_eq!(
                first_line_masked(in_doubt, in_a_while()).as_deref(),
                Some("***")
            );
        }
        assert_eq!(
            first_line_masked("All done.\nred\u{1b}[31m words", in_a_while()).as_deref(),
            Some("All done.")
        );
        assert_eq!(
            first_line_masked(" \n\n", in_a_while()),
            None,
            "it says nothing"
        );
    }

    #[test]
    fn every_finished_chat_shows_what_it_said_and_one_whose_line_is_in_doubt_a_mask() {
        let in_doubt = Waiting {
            chat: 2,
            said: "done\u{1b}[0m".to_owned(),
            heard_here: true,
        };
        let from_before = Waiting {
            heard_here: false,
            ..waiting(3)
        };
        let shown = finished(
            vec![waiting(1), in_doubt, from_before],
            &FirstSeen::default(),
            100,
            &|one| !one.heard_here,
        );
        let says: Vec<(u32, Option<&str>)> = shown
            .iter()
            .map(|one| (one.chat, one.says.as_deref()))
            .collect();
        assert_eq!(
            says,
            [
                (1, Some("Chat 1 is done.")),
                (2, Some("***")),
                (3, Some("***"))
            ]
        );
    }

    #[test]
    fn a_phone_is_given_every_open_chats_name_masked_whether_or_not_it_may_read_the_chat() {
        // A made-up token of a documented shape, built in halves so no scanner takes it for one.
        let token = ["ghp_", &"Ab1".repeat(12)].concat();
        let open = vec![
            (1, Some("steward 3".to_owned())),
            (2, Some("Fix the login page".to_owned())),
            (3, Some("claude 4".to_owned())),
            (4, Some("dev 5".to_owned())),
            (5, Some("zsh 6".to_owned())),
            (6, None),
            (7, Some(format!("key {token}"))),
            (8, Some("red\u{1b}[0m".to_owned())),
        ];
        let shown = named(open, &|_| false);
        let names: Vec<(u32, &str)> = shown
            .iter()
            .map(|one| (one.chat, one.name.as_str()))
            .collect();
        let chats: Vec<u32> = names.iter().map(|(chat, _)| *chat).collect();
        assert_eq!(
            chats,
            [1, 2, 3, 4, 5, 7],
            "a chat's name is not its words: every open chat is named, and left out only where \
             it has none or cannot be masked"
        );
        assert_eq!(
            names[..5],
            [
                (1, "steward 3"),
                (2, "Fix the login page"),
                (3, "claude 4"),
                (4, "dev 5"),
                (5, "zsh 6"),
            ]
        );
        assert!(
            names[5].1.starts_with("key ") && !names[5].1.contains(&token),
            "a name is masked as a read is: {}",
            names[5].1
        );
    }

    #[test]
    fn a_file_whose_sides_are_not_masked_by_the_time_there_is_has_no_diff() {
        let diff = || FileDiff::Text {
            base: "one\n".into(),
            head: "two\n".into(),
            hunks: vec![hunk(1, 1, 1, 1)],
        };
        assert!(diff_for_a_phone(diff(), Instant::now()).is_none());
        let in_time = diff_for_a_phone(diff(), Instant::now() + Duration::from_secs(600));
        let Some(PhoneDiff::Text { hunks, .. }) = in_time else {
            panic!("the file has a diff");
        };
        assert_eq!(hunks[0].lines, ["-one", "+two"]);
    }

    #[test]
    fn changes_whose_time_passes_inside_a_file_are_too_large() {
        // Whether the file was reached, which a slow machine may not do in the time there is.
        let reached = std::cell::Cell::new(false);
        let read = |head: &str, until: Instant, passes: bool| {
            let change = FileChange {
                path: "a.txt".into(),
                mark: ChangeMark::Changed,
                from: None,
                uncommitted: false,
            };
            changes_for_a_phone("main".into(), vec![change], until, |_| {
                reached.set(true);
                while passes && Instant::now() <= until {
                    std::thread::sleep(until.saturating_duration_since(Instant::now()));
                }
                Some(FileDiff::Text {
                    base: "one\n".into(),
                    head: head.into(),
                    hunks: vec![hunk(1, 1, 1, 1)],
                })
            })
        };
        let mut soon = Duration::from_millis(100);
        while !reached.get() {
            assert_eq!(
                read("two\n", Instant::now() + soon, true),
                Some(PhoneRead::TooLarge {})
            );
            soon *= 2;
        }
        // In time, the file is sent, and one that cannot be masked by its lines is not said to be
        // too large.
        let later = Instant::now() + Duration::from_secs(600);
        let Some(PhoneRead::Changes { files, .. }) = read("two\n", later, false) else {
            panic!("the changes are sent");
        };
        assert_eq!(files.len(), 1);
        assert!(matches!(
            read("t\u{1b}[2Awo\n", later, false),
            Some(PhoneRead::Changes { .. })
        ));
    }

    #[test]
    fn a_file_in_doubt_has_its_lines_hidden_and_the_others_are_shown() {
        let change = |path: &str| FileChange {
            path: path.into(),
            mark: ChangeMark::Changed,
            from: None,
            uncommitted: false,
        };
        let read = changes_for_a_phone(
            "main".into(),
            vec![change("a.rs"), change("na\u{1b}[2Ame"), change("b.rs")],
            Instant::now() + Duration::from_secs(600),
            |path| {
                let head = if path == "a.rs" || path == "b.rs" {
                    "two\nthree\n"
                } else {
                    "two\nth\u{1b}[2Aree\n"
                };
                Some(FileDiff::Text {
                    base: "one\n".into(),
                    head: head.into(),
                    hunks: vec![hunk(1, 1, 1, 2)],
                })
            },
        );
        let Some(PhoneRead::Changes { files, .. }) = read else {
            panic!("the changes are sent: {read:?}");
        };
        let shown: Vec<(&str, Vec<&str>)> = files
            .iter()
            .map(|file| match &file.diff {
                PhoneDiff::Text { hunks, .. } => (
                    file.path.as_str(),
                    hunks[0].lines.iter().map(String::as_str).collect(),
                ),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("a.rs", vec!["-one", "+two", "+three"]),
                ("***", vec!["-one", "+***", "+***"]),
                ("b.rs", vec!["-one", "+two", "+three"]),
            ]
        );
    }

    #[test]
    fn a_line_in_doubt_in_one_file_hides_itself_and_neither_its_file_nor_the_others() {
        let change = |path: &str| FileChange {
            path: path.into(),
            mark: ChangeMark::Changed,
            from: None,
            uncommitted: false,
        };
        let paths: Vec<String> = (1..=20).map(|at| format!("src/page{at}.rs")).collect();
        let read = changes_for_a_phone(
            "main".into(),
            paths.iter().map(|path| change(path)).collect(),
            Instant::now() + Duration::from_secs(600),
            |path| {
                let head = if path == "src/page7.rs" {
                    "two\n\u{1b}[31mred\u{1b}[0m\nfour\n"
                } else {
                    "two\nthree\nfour\n"
                };
                Some(FileDiff::Text {
                    base: "one\n".into(),
                    head: head.into(),
                    hunks: vec![hunk(1, 1, 1, 3)],
                })
            },
        );
        let Some(PhoneRead::Changes { files, .. }) = read else {
            panic!("the changes are sent: {read:?}");
        };
        assert_eq!(files.len(), 20);
        for file in files {
            let PhoneDiff::Text { hunks, .. } = &file.diff else {
                panic!("{file:?}");
            };
            let third = if file.path == "src/page7.rs" {
                "+***"
            } else {
                "+three"
            };
            assert_eq!(hunks[0].lines, ["-one", "+two", third, "+four"]);
        }
    }

    #[test]
    fn a_change_is_sent_as_its_hunks_with_three_lines_around_each_and_never_whole() {
        let base = numbered(40);
        let mut head = base.clone();
        head[19] = "line twenty".into();
        let (base, head): (Vec<&str>, Vec<&str>) = (
            base.iter().map(String::as_str).collect(),
            head.iter().map(String::as_str).collect(),
        );

        let hunks = with_context(&base, &head, &[hunk(20, 1, 20, 1)]);

        assert_eq!(hunks.len(), 1);
        let one = &hunks[0];
        assert_eq!(
            (one.old_start, one.old_lines, one.new_start, one.new_lines),
            (17, 7, 17, 7)
        );
        assert_eq!(
            one.lines,
            [
                " line 17",
                " line 18",
                " line 19",
                "-line 20",
                "+line twenty",
                " line 21",
                " line 22",
                " line 23"
            ]
        );
    }

    #[test]
    fn hunks_close_together_are_one_and_a_short_stretch_at_either_end_is_sent_whole() {
        let base = numbered(12);
        let mut head = base.clone();
        head[1] = "two".into();
        head[9] = "ten".into();
        let (base, head): (Vec<&str>, Vec<&str>) = (
            base.iter().map(String::as_str).collect(),
            head.iter().map(String::as_str).collect(),
        );

        let hunks = with_context(&base, &head, &[hunk(2, 1, 2, 1), hunk(10, 1, 10, 1)]);

        assert_eq!(hunks.len(), 1, "seven lines apart is one hunk");
        let one = &hunks[0];
        assert_eq!((one.old_start, one.old_lines), (1, 12), "the whole file");
        assert_eq!((one.new_start, one.new_lines), (1, 12));
        assert_eq!(one.lines.len(), 14);
    }

    #[test]
    fn a_line_added_and_one_taken_away_are_counted_on_their_own_sides() {
        let base = numbered(30);
        let mut head = base.clone();
        head.insert(15, "new".into());
        head.remove(24);
        let (base, head): (Vec<&str>, Vec<&str>) = (
            base.iter().map(String::as_str).collect(),
            head.iter().map(String::as_str).collect(),
        );

        // After line 15, one line added; line 24 taken away, after line 24 of the head.
        let hunks = with_context(&base, &head, &[hunk(15, 0, 16, 1), hunk(24, 1, 24, 0)]);

        assert_eq!(hunks.len(), 1, "eight lines apart is one hunk");
        let one = &hunks[0];
        assert_eq!((one.old_start, one.old_lines), (13, 18));
        assert_eq!((one.new_start, one.new_lines), (13, 18));
        assert_eq!(one.lines.len(), 19);
        assert_eq!(one.lines[3], "+new");
        assert_eq!(one.lines[12], "-line 24");
        assert_eq!(
            one.lines[18], " line 30",
            "six lines at the end are sent whole"
        );
    }
}
