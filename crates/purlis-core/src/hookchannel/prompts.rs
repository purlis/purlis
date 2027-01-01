// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What each chat's prompt is known to hold, kept in the session host** (#10601,
//! `docs/server-home.md`): the host follows every key it types into a chat, by the same rules as
//! the window ([`crate::promptline`]), so the value outlives the window that typed them.
//!
//! **The window asks it** ([`Prompts::holds`]) as it types the line for a phone's message: where the
//! window did not follow the chat from its start, and to keep the line out where words are known to
//! be there.
//!
//! **One value for a chat's run, in memory alone.** It is empty as the chat's program starts here
//! ([`Prompts::starts_empty`]) and gone as the program ends.
//!
//! **A host only started again hands it on** ([`Prompts::to_keep`]), and the next one goes on from
//! there ([`Prompts::goes_on`]): that it holds nothing, or something, and no more. Where the last
//! host said neither, as one that was killed does not, or a hook of the chat's spooled a line while
//! no host heard it, the prompt is not known for the rest of the run: keys may have gone in that
//! nobody followed, a Ctrl+S among them.
//!
//! **What is heard between the two hosts takes it back.** A line the last host hears once it handed the
//! prompt on has it written down again without it ([`Prompts::tells_when_heard`]). One that a hook
//! kept because no host was there may tell of a question, open still, however late it is found
//! ([`Prompts::a_line_was_missed`]).
//!
//! **What is typed is held until Enter at most**, and only for a chat of a harness whose prompt was
//! measured ([`Followed::proving`]): in memory alone, up to a longest line, not once a hook tells
//! of a question its harness may show, not before the run said it is at its prompt, and not once
//! nothing can be proven in the run. It is wiped at Enter, as what the prompt holds stops being
//! known, and as the program ends, and is in no log and nothing handed to the next host. Of a line
//! sent, a digest under the chat's prompt key is kept until its report. For any other chat the host
//! holds how many characters are in the prompt and which are backslashes
//! ([`Followed::without_words`]).
//!
//! **The bytes say whose they are** ([`Whose`]). Bytes that do not say, from a window older than
//! that word, leave the prompt not known: for the rest of the run where it is proven, and until the
//! person sends a line anywhere else.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use purlis_host::{HandedPrompt, WhenHeard};
use purlis_session_protocol::session::{PromptHolds, Whose};

use crate::dispatched::{A_LINE_IS_TAKEN_WITHIN, INTERRUPT, InPrompt};
use crate::harness::Harness;
use crate::hookwire::relay::Heard;
use crate::hookwire::spool::Look;
use crate::hookwire::{ChatTokens, Doing, PromptHeardLate};
use crate::promptline::{ChatIs, Followed};
use crate::skillspan::PromptSalt;
use crate::state::{Board, Event, Notified, Started, State};

/// One chat's prompt.
struct Kept {
    line: Followed,
    /// The harness it is followed for, as the chat's environment names it, where that is known.
    harness: Option<String>,
    /// Whether a turn of the chat's own was heard to begin, and none to end since. The board is
    /// moved by the window, whose word of a turn may come after the key typed in it.
    in_a_turn: bool,
    /// Whether what is followed as words may have gone to a question instead.
    maybe_an_answer: bool,
    /// Whether a hook may have found no host as the chat was handed over, and keep its line yet: until
    /// a turn of the chat's own ended here with none kept.
    may_have_missed: bool,
}

impl Kept {
    /// A chat whose keys are followed from now, not from its start, **whatever its harness**: who
    /// took it back may not know which it is.
    fn from_now() -> Self {
        Self {
            line: Followed::from_now().without_words().never_proven(),
            harness: None,
            in_a_turn: false,
            maybe_an_answer: false,
            may_have_missed: false,
        }
    }

    /// A chat whose keys are followed from an empty prompt as `line`, for `harness`, and proven under
    /// `key`, given only for a harness whose prompt was measured.
    fn from_empty(line: Followed, harness: Option<String>, key: Option<PromptSalt>) -> Self {
        let mut line = line.without_words();
        let known = harness.as_deref().and_then(Harness::of_registry_or_kind);
        if known.is_some_and(|harness| !harness.says_when_idle()) {
            line.never_says_idle();
        }
        Self {
            line: match key {
                Some(key) => line.proving(key),
                None => line,
            },
            harness,
            in_a_turn: false,
            maybe_an_answer: false,
            may_have_missed: false,
        }
    }
}

/// Who is told of the next thing heard of a chat, until they were. **Held while they are told**, so
/// whatever else is heard of the chat waits for it.
type Told = Arc<Mutex<Option<WhenHeard>>>;

/// The prompts of one project's chats, by the app's number for each.
#[derive(Default)]
pub(super) struct Prompts {
    chats: Mutex<HashMap<u32, Kept>>,
    /// What is known of a chat about to start, until it does ([`Self::starts_with`]).
    about_to_start: Mutex<HashMap<u32, Starts>>,
    /// Who is told of the next thing heard of a chat whose prompt was handed on
    /// ([`Self::tells_when_heard`]).
    handed_on: Mutex<HashMap<u32, Told>>,
    /// Where these chats' hooks keep the lines no host took, and the tokens they sign them by.
    spool: Option<(PathBuf, Arc<ChatTokens>)>,
}

/// What a chat's environment says of its prompt as it starts.
struct Starts {
    /// Its prompt key, where its harness is one whose prompt was measured.
    key: Option<PromptSalt>,
    /// Its harness, as it is named there.
    harness: Option<String>,
}

impl Prompts {
    /// The prompts of chats whose hooks keep the lines no host took in `spool`, signed by `tokens`.
    pub(super) fn beside(spool: PathBuf, tokens: Arc<ChatTokens>) -> Self {
        Self {
            spool: Some((spool, tokens)),
            ..Self::default()
        }
    }

    /// `told` is called once, as anything is heard of chat `number` from now on
    /// ([`Self::was_heard`]).
    pub(super) fn tells_when_heard(&self, number: u32, told: WhenHeard) {
        self.handed_on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(number, Arc::new(Mutex::new(Some(told))));
    }

    /// Something was heard of chat `number`, and is taken in here. **Returns once who is told of it
    /// has returned**, whichever line told them: until then what was handed on may stand, and no hook
    /// of the chat's is to be answered. Called with nothing held: who is told may read any of the chat.
    pub(super) fn was_heard(&self, number: u32) {
        let told = self
            .handed_on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&number)
            .cloned();
        let Some(told) = told else { return };
        let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tell) = told.take() {
            tell();
        }
    }

    /// **A hook of chat `number`'s kept a line that no host heard** as the chat was handed over. It
    /// may be of a question, open still, so its prompt is not known until the chat's own turn ends
    /// in this host's hearing.
    pub(super) fn a_line_was_missed(&self, number: u32) {
        if let Some(kept) = self.kept().get_mut(&number)
            && kept.may_have_missed
        {
            kept.line.asks();
        }
    }

    /// Looks at what chat `number`'s hooks kept, where a line that no host heard may be among it: its
    /// hook may have kept it after this host first looked. **A copy of a line this host heard is none**
    /// (#11121): with no window each line leaves one. None where there is nothing to look for.
    pub(super) fn looks(&self, number: u32) -> Option<Look> {
        let may_have_missed = self
            .kept()
            .get(&number)
            .is_some_and(|kept| kept.may_have_missed);
        let (spool, tokens) = self.spool.as_ref().filter(|_| may_have_missed)?;
        let key = tokens.spool_key(number);
        Some(crate::hookwire::spool::look(spool, number, key.as_ref()))
    }

    /// [`Self::a_line_was_missed`], where `look` found such a line or no longer stands. Answers
    /// whether it is so.
    fn takes_in(&self, look: Option<&Look>, number: u32) -> bool {
        let (Some(look), Some((spool, _))) = (look, &self.spool) else {
            return false;
        };
        let waits = !look.none_missed(spool, number);
        if waits {
            self.a_line_was_missed(number);
        }
        waits
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<u32, Kept>> {
        self.chats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn about_to_start(&self) -> MutexGuard<'_, HashMap<u32, Starts>> {
        self.about_to_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Chat `number` is about to start with `env`: its prompt is proven empty under the prompt key
    /// there, where its harness is one whose prompt was measured.
    pub(super) fn starts_with(&self, number: u32, env: &dyn Fn(&str) -> Option<String>) {
        let starts = Starts {
            key: crate::promptline::key_of(env),
            harness: crate::hookwire::chat_harness(env),
        };
        self.about_to_start().insert(number, starts);
    }

    /// Chat `number`'s program starts here: its prompt is empty, and its keys are followed from
    /// here.
    pub(super) fn starts_empty(&self, number: u32) {
        let (harness, key) = self
            .about_to_start()
            .remove(&number)
            .map_or((None, None), |starts| (starts.harness, starts.key));
        let kept = Kept::from_empty(Followed::default(), harness, key);
        self.kept().insert(number, kept);
    }

    /// **What chat `number`'s prompt holds at `at`, for the next host**, where the chat is doing what
    /// `board_says`. Only of a chat at rest where nothing else bears on it
    /// ([`Followed::may_be_handed_over`]); none where it is not known, or its harness is not.
    pub(super) fn to_keep(
        &self,
        number: u32,
        at: Instant,
        board_says: ChatIs,
    ) -> Option<HandedPrompt> {
        let holds = self.holds(number, board_says);
        let chats = self.kept();
        let kept = chats.get(&number)?;
        let may_be_said = holds != PromptHolds::NotKnown
            && board_says == ChatIs::AtRest
            && !kept.in_a_turn
            && kept.line.may_be_handed_over(at, A_LINE_IS_TAKEN_WITHIN);
        may_be_said.then_some(HandedPrompt {
            holds,
            harness: kept.harness.clone()?,
        })
    }

    /// **Chat `number` goes on from the last host, which handed `handed` over** ([`Self::to_keep`]),
    /// with its prompt key. One whose harness was measured and that has no key is not known: nothing
    /// could prove its prompt empty again.
    pub(super) fn goes_on(&self, number: u32, handed: &HandedPrompt, key: Option<PromptSalt>) {
        let measured = Harness::of_registry_or_kind(&handed.harness)
            .is_some_and(crate::promptline::is_measured);
        if handed.holds == PromptHolds::NotKnown || (measured && key.is_none()) {
            return;
        }
        let mut kept = Kept::from_empty(
            Followed::taken_over(),
            Some(handed.harness.clone()),
            key.filter(|_| measured),
        );
        // It was at its harness's own prompt, or it would not have been handed over.
        kept.line.session_started();
        if handed.holds == PromptHolds::Something {
            kept.line.put_there();
        }
        kept.may_have_missed = true;
        self.kept().insert(number, kept);
    }

    /// Chat `number`'s program ended, or the chat was closed.
    pub(super) fn forget(&self, number: u32) {
        self.about_to_start().remove(&number);
        self.kept().remove(&number);
        self.handed_on
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&number);
    }

    /// `bytes` are about to be typed into chat `number` at `at`, which `board_says` is doing: whose
    /// they are, where who sent them said.
    pub(super) fn typed(
        &self,
        number: u32,
        whose: Option<Whose>,
        bytes: &[u8],
        at: Instant,
        board_says: ChatIs,
    ) {
        self.takes_in(self.looks(number).as_ref(), number);
        let mut chats = self.kept();
        let kept = chats.entry(number).or_insert_with(Kept::from_now);
        let chat_is = if kept.in_a_turn && board_says.at_rest() {
            ChatIs::InATurn
        } else {
            board_says
        };
        let at_a_question = kept.line.may_be_asked() || board_says == ChatIs::ShowingAPrompt;
        let line = &mut kept.line;
        match whose.unwrap_or(Whose::Unknown) {
            Whose::Terminal => {}
            Whose::Person => {
                line.person_typed(chat_is, bytes, at, A_LINE_IS_TAKEN_WITHIN);
            }
            Whose::PersonAsItWoke => {
                line.handed(bytes);
                line.moved(at);
            }
            Whose::Purlis => {
                if bytes.ends_with(b"\r") {
                    line.purlis_typed(bytes);
                    line.moved(at);
                } else if bytes == INTERRUPT {
                    line.interrupted();
                }
            }
            Whose::PurlisPutThere => line.put_there(),
            Whose::Unknown => {
                line.typed_by_no_one_said(bytes);
                line.moved(at);
            }
        }
        kept.maybe_an_answer =
            line.left() == InPrompt::Words && (kept.maybe_an_answer || at_a_question);
    }

    /// What was to be typed into chat `number` never reached it.
    pub(super) fn not_typed(&self, number: u32) {
        if let Some(kept) = self.kept().get_mut(&number) {
            kept.line.no_longer_known();
        }
    }

    /// Chat `number`'s harness may show a question from now on.
    pub(super) fn asks(&self, number: u32) {
        if let Some(kept) = self.kept().get_mut(&number) {
            kept.line.asks();
        }
    }

    /// The channel heard `heard` of chat `number`, **before any board moves by it**. A turn counts
    /// only where the chat's own run said it, as `board` will take it, and never a helper's.
    ///
    /// `look` was made for this line ([`Self::looks`]), before `board` was held.
    pub(super) fn heard_after(
        &self,
        look: Option<&Look>,
        number: u32,
        heard: &Heard,
        at: Instant,
        board: &Board,
    ) {
        let missed_one = self.takes_in(look, number);
        if may_ask(heard) {
            self.asks(number);
        } else if board.waits_on_its_prompt(number)
            && let Some(kept) = self.kept().get_mut(&number)
        {
            kept.line.forgets_words();
        }
        let report = match heard {
            Heard::Report(report) => report,
            Heard::Doing(said) => return self.a_tool_began(number, said, at, board),
            _ => return,
        };
        if report.agent.is_some() || !board.would_take(number, report) {
            return;
        }
        let mut chats = self.kept();
        let Some(kept) = chats.get_mut(&number) else {
            return;
        };
        match report.event {
            Event::UserPromptSubmit => {
                kept.line.own_turn_began();
                if let Some(said) = &report.detail.whole_prompt {
                    kept.line.reported(said);
                }
                kept.line.moved(at);
                kept.in_a_turn = true;
            }
            Event::Stop | Event::StopFailure => {
                if report.detail.work_is_out() {
                    // A question of a helper's outlasts the turn.
                    kept.line.work_is_out();
                } else {
                    kept.line.asks_no_more();
                    kept.may_have_missed &= missed_one;
                }
                if report.detail.went_on {
                    kept.line.next_end_is_another();
                }
                kept.line.own_turn_ended();
                kept.line.moved(at);
                kept.in_a_turn = false;
            }
            // Compacted within a turn, which goes on, whatever is shown.
            Event::SessionStart if report.detail.started == Started::Compacted => {}
            Event::SessionStart => {
                kept.line.session_started();
                kept.in_a_turn = false;
            }
            Event::SessionEnd => kept.in_a_turn = false,
            Event::Notification if report.detail.idle => {
                if kept.line.sits_idle(at, A_LINE_IS_TAKEN_WITHIN) {
                    kept.in_a_turn = false;
                }
            }
            Event::Notification | Event::SubagentStop => {}
        }
    }

    /// [`Self::heard_after`] a look made now.
    #[cfg(test)]
    pub(super) fn heard(&self, number: u32, heard: &Heard, at: Instant, board: &Board) {
        self.heard_after(self.looks(number).as_ref(), number, heard, at, board);
    }

    /// A tool of the chat's own began ([`Followed::own_tool_began`]). **Outside a turn, the turn
    /// begins here**: its prompt was not heard, as the window reads the same line (#8904).
    fn a_tool_began(&self, number: u32, said: &Doing, at: Instant, board: &Board) {
        if said.agent.is_some()
            || said.helpers_unnamed
            || !said.doing.starts_a_tool_of_its_own()
            || !board.spoken_by(number, &said.speaker)
            || board.waits_on_its_prompt(number)
        {
            return;
        }
        if let Some(kept) = self.kept().get_mut(&number) {
            kept.line.own_tool_began();
            kept.line.moved(at);
            kept.in_a_turn = true;
        }
    }

    /// `late` was drained from what its chat's hooks kept, heard by nobody in time.
    pub(super) fn heard_late(&self, late: &PromptHeardLate, at: Instant, board: &Board) {
        if board.spoken_by(late.chat, &late.speaker)
            && let Some(kept) = self.kept().get_mut(&late.chat)
        {
            kept.line.prompt_heard_late();
            kept.line.moved(at);
        }
    }

    /// **What chat `number`'s prompt holds, for the window**, where the chat is doing what
    /// `board_says`. Nothing, only where every key was followed here from the chat's start; something,
    /// only where it surely went to the prompt. Not known while its harness may show a question.
    pub(super) fn holds(&self, number: u32, board_says: ChatIs) -> PromptHolds {
        self.takes_in(self.looks(number).as_ref(), number);
        let chats = self.kept();
        let Some(kept) = chats.get(&number) else {
            return PromptHolds::NotKnown;
        };
        if kept.line.may_be_asked() || board_says == ChatIs::ShowingAPrompt {
            return PromptHolds::NotKnown;
        }
        match kept.line.left() {
            InPrompt::Words | InPrompt::PutThere if !kept.maybe_an_answer => PromptHolds::Something,
            InPrompt::Nothing if kept.line.is_empty_for_another() => PromptHolds::Nothing,
            _ => PromptHolds::NotKnown,
        }
    }

    /// What is left in chat `number`'s prompt, as far as it could be followed.
    #[cfg(test)]
    pub(super) fn left(&self, number: u32) -> crate::dispatched::InPrompt {
        self.kept()
            .get(&number)
            .map_or(crate::dispatched::InPrompt::NotSeen, |kept| {
                kept.line.left()
            })
    }

    /// Whether the words being typed into chat `number` are held.
    #[cfg(test)]
    pub(super) fn holds_words(&self, number: u32) -> bool {
        self.kept()
            .get(&number)
            .is_some_and(|kept| kept.line.holds_words())
    }
}

/// Whether `heard` may say that a question is shown, a helper's too: a notice that does not say it
/// asks nothing.
fn may_ask(heard: &Heard) -> bool {
    matches!(heard, Heard::Report(report)
        if report.event == Event::Notification
            && !report.detail.idle
            && matches!(report.detail.notified, Notified::Asks(_) | Notified::Unsaid))
}

/// What chat `number` is doing, by `board`: where its keys go.
pub(super) fn chat_is(board: &Board, number: u32) -> ChatIs {
    if board.waits_on_its_prompt(number) {
        ChatIs::ShowingAPrompt
    } else if board.state(number) != State::Waiting {
        ChatIs::InATurn
    } else if board.wakes_on_its_own_work(number) {
        ChatIs::AtRestWithWorkOut
    } else {
        ChatIs::AtRest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hookwire::{Conversation, Report, Speaker};

    const CHAT: u32 = 7;
    const ITS_PID: u32 = 4007;

    /// `event` of chat 7, from process `pid`, or from its helper `agent`.
    fn report(event: Event, pid: u32, agent: Option<&str>) -> Heard {
        Heard::Report(Report {
            chat: CHAT,
            event,
            conversation: Conversation::Named("its-own".to_owned()),
            pid: Some(pid),
            agent: agent.map(str::to_owned),
            detail: crate::state::Detail::default(),
        })
    }

    /// A chat that started here, was heard from and rests, with the board that says so.
    fn at_rest() -> (Prompts, Board) {
        let mut board = Board::default();
        board.opened(CHAT, Some(crate::harness::Harness::ClaudeCode), None);
        let prompts = Prompts::default();
        prompts.starts_empty(CHAT);
        for event in [Event::SessionStart, Event::UserPromptSubmit, Event::Stop] {
            says(&prompts, &mut board, event);
        }
        assert_eq!(chat_is(&board, CHAT), ChatIs::AtRest, "it rests");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        (prompts, board)
    }

    /// Chat 7's own run says `event`, heard here and moving `board`.
    fn says(prompts: &Prompts, board: &mut Board, event: Event) {
        let heard = report(event, ITS_PID, None);
        board.hear_at(&heard, 0);
        prompts.heard(CHAT, &heard, Instant::now(), board);
    }

    fn typed(prompts: &Prompts, board: &Board, whose: Option<Whose>, bytes: &[u8]) {
        prompts.typed(CHAT, whose, bytes, Instant::now(), chat_is(board, CHAT));
    }

    #[test]
    fn the_person_s_words_are_followed_until_the_turn_their_line_began() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on");
        assert_eq!(prompts.left(CHAT), InPrompt::Words);
        typed(&prompts, &board, Some(Whose::Person), b"\r");
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn bytes_that_do_not_say_whose_they_are_leave_the_prompt_not_known_until_a_line_is_sent() {
        for whose in [None, Some(Whose::Unknown)] {
            let (prompts, mut board) = at_rest();
            typed(&prompts, &board, whose, b"x");
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown, "{whose:?}");
            typed(&prompts, &board, Some(Whose::Person), b"\r");
            says(&prompts, &mut board, Event::UserPromptSubmit);
            assert_eq!(prompts.left(CHAT), InPrompt::Nothing, "{whose:?}");
        }
    }

    #[test]
    fn a_line_no_one_said_is_theirs_takes_the_next_turn_and_none_of_the_person_s() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, None, b"a line\r");
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn the_window_is_told_of_nothing_only_where_every_key_was_followed_from_the_start() {
        let says_of = |prompts: &Prompts, board: &Board| prompts.holds(CHAT, chat_is(board, CHAT));
        let (prompts, mut board) = at_rest();
        assert_eq!(says_of(&prompts, &board), PromptHolds::Nothing);
        typed(&prompts, &board, Some(Whose::Person), b"go on");
        assert_eq!(says_of(&prompts, &board), PromptHolds::Something);
        typed(&prompts, &board, Some(Whose::Person), b"\r");
        assert_eq!(says_of(&prompts, &board), PromptHolds::NotKnown);
        says(&prompts, &mut board, Event::UserPromptSubmit);
        says(&prompts, &mut board, Event::Stop);
        assert_eq!(says_of(&prompts, &board), PromptHolds::Nothing);
        typed(&prompts, &board, Some(Whose::PurlisPutThere), b"a prompt");
        assert_eq!(says_of(&prompts, &board), PromptHolds::Something);

        // One key that nobody said is theirs, and a line taken since; and a chat taken back.
        let missed_one = at_rest();
        typed(&missed_one.0, &missed_one.1, None, b"x");
        for (prompts, mut board) in [missed_one, (Prompts::default(), at_rest().1)] {
            typed(&prompts, &board, Some(Whose::Person), b"go on\r");
            says(&prompts, &mut board, Event::UserPromptSubmit);
            says(&prompts, &mut board, Event::Stop);
            assert_eq!(says_of(&prompts, &board), PromptHolds::NotKnown);
        }
        assert_eq!(
            Prompts::default().holds(CHAT, ChatIs::AtRest),
            PromptHolds::NotKnown
        );
    }

    #[test]
    fn what_may_have_answered_a_question_is_not_said_to_be_in_the_prompt() {
        let (prompts, mut board) = at_rest();
        says(&prompts, &mut board, Event::UserPromptSubmit);
        // Heard here, and on no board yet.
        prompts.asks(CHAT);
        assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);
        typed(&prompts, &board, Some(Whose::Person), b"1");
        says(&prompts, &mut board, Event::Stop);
        assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);
        // What is typed once that is sent went to the prompt.
        typed(&prompts, &board, Some(Whose::Person), b"\r");
        typed(&prompts, &board, Some(Whose::Person), b"go on");
        assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::Something);
    }

    #[test]
    fn what_the_terminal_answers_is_no_key() {
        let (prompts, board) = at_rest();
        typed(&prompts, &board, Some(Whose::Terminal), b"\x1b[I");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_line_of_purlis_s_takes_a_turn_and_text_it_put_there_waits_for_the_person() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Purlis), b"a task reported\r");
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        says(&prompts, &mut board, Event::UserPromptSubmit);
        says(&prompts, &mut board, Event::Stop);
        typed(&prompts, &board, Some(Whose::PurlisPutThere), b"a prompt");
        assert_eq!(prompts.left(CHAT), InPrompt::PutThere);
    }

    #[test]
    fn a_turn_purlis_stopped_leaves_its_prompt_not_known() {
        let (prompts, mut board) = at_rest();
        says(&prompts, &mut board, Event::UserPromptSubmit);
        typed(&prompts, &board, Some(Whose::Purlis), INTERRUPT);
        says(&prompts, &mut board, Event::Stop);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn a_chat_that_sits_idle_after_its_turn_was_stopped_is_at_rest_here_too() {
        for heard_idle in [true, false] {
            let (prompts, mut board) = at_rest();
            says(&prompts, &mut board, Event::UserPromptSubmit);
            typed(&prompts, &board, Some(Whose::Person), b"\x1b");
            let later = Instant::now() + A_LINE_IS_TAKEN_WITHIN;
            let Heard::Report(mut nudge) = report(Event::Notification, ITS_PID, None) else {
                unreachable!("a report")
            };
            nudge.detail.idle = heard_idle;
            let nudge = Heard::Report(nudge);
            board.hear_at(&nudge, 0);
            prompts.heard(CHAT, &nudge, later, &board);
            prompts.typed(CHAT, Some(Whose::Person), b"go on\r", later, ChatIs::AtRest);
            says(&prompts, &mut board, Event::UserPromptSubmit);
            let known = prompts.left(CHAT) == InPrompt::Nothing;
            assert_eq!(known, heard_idle);
        }
    }

    #[test]
    fn a_turn_said_to_have_gone_on_leaves_ctrl_c_not_trusted() {
        for went_on in [true, false] {
            let (prompts, mut board) = at_rest();
            says(&prompts, &mut board, Event::UserPromptSubmit);
            let Heard::Report(mut ended) = report(Event::Stop, ITS_PID, None) else {
                unreachable!("a report")
            };
            ended.detail.went_on = went_on;
            let ended = Heard::Report(ended);
            board.hear_at(&ended, 0);
            prompts.heard(CHAT, &ended, Instant::now(), &board);
            let later = Instant::now() + A_LINE_IS_TAKEN_WITHIN;
            let person = Some(Whose::Person);
            prompts.typed(CHAT, person, b"half\x03", later, chat_is(&board, CHAT));
            let known = prompts.left(CHAT) == InPrompt::Nothing;
            assert_eq!(known, !went_on);
        }
    }

    #[test]
    fn a_line_typed_as_the_chat_woke_leaves_its_prompt_not_known() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::PersonAsItWoke), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn a_line_typed_in_a_turn_the_board_does_not_show_yet_is_one_sent_in_a_turn() {
        let (prompts, board) = at_rest();
        // Heard here, and the window has not said yet what it moved.
        let begins = report(Event::UserPromptSubmit, ITS_PID, None);
        prompts.heard(CHAT, &begins, Instant::now(), &board);
        assert_eq!(chat_is(&board, CHAT), ChatIs::AtRest);
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        // The turn it is sent in ends, and another begins: whose it is, is not known.
        prompts.heard(CHAT, &begins, Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    /// The prompt of chat 7's own that process `pid`'s hook kept, drained.
    fn late(pid: u32) -> PromptHeardLate {
        let Heard::Report(report) = report(Event::UserPromptSubmit, pid, None) else {
            unreachable!("a report")
        };
        PromptHeardLate::said_by(&report).expect("a prompt of its own")
    }

    #[test]
    fn the_words_typed_are_not_kept() {
        let (prompts, board) = at_rest();
        for chat in [CHAT, CHAT + 1] {
            let person = Some(Whose::Person);
            prompts.typed(
                chat,
                person,
                b"go on",
                Instant::now(),
                chat_is(&board, CHAT),
            );
            assert_eq!(prompts.left(chat), InPrompt::Words);
            assert!(!prompts.kept()[&chat].line.holds_words());
        }
    }

    #[test]
    fn a_prompt_heard_and_then_drained_too_takes_no_second_line() {
        // Its hook gave up on an answer that came late, so its line was heard and kept as well.
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        says(&prompts, &mut board, Event::Stop);
        typed(&prompts, &board, Some(Whose::Person), b"and on\r");
        prompts.heard_late(&late(ITS_PID), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn a_prompt_heard_late_clears_the_line_whose_turn_ended_with_no_beginning() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        says(&prompts, &mut board, Event::Stop);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        prompts.heard_late(&late(ITS_PID + 1), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown, "another run's");
        prompts.heard_late(&late(ITS_PID), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    /// A tool of chat 7's, begun by process `pid`, or by its helper `agent`.
    fn tool(pid: u32, agent: Option<&str>) -> Heard {
        Heard::Doing(Doing {
            chat: CHAT,
            doing: crate::doing::Said::Began {
                kind: crate::doing::Kind::Command,
                name: None,
            },
            agent: agent.map(str::to_owned),
            helpers_unnamed: false,
            speaker: Speaker {
                pid: Some(pid),
                conversation: Conversation::Named("its-own".to_owned()),
            },
        })
    }

    #[test]
    fn a_line_taken_into_the_turn_it_was_sent_in_leaves_the_next_one_sent_at_rest() {
        let (prompts, mut board) = at_rest();
        says(&prompts, &mut board, Event::UserPromptSubmit);
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        prompts.heard(CHAT, &tool(ITS_PID, None), Instant::now(), &board);
        says(&prompts, &mut board, Event::Stop);
        typed(&prompts, &board, Some(Whose::Person), b"and on\r");
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_turn_that_ended_with_work_out_leaves_a_tool_to_take_no_line() {
        let (prompts, mut board) = at_rest();
        says(&prompts, &mut board, Event::UserPromptSubmit);
        let Heard::Report(mut ended) = report(Event::Stop, ITS_PID, None) else {
            unreachable!("a report")
        };
        ended.detail.helpers_at_work = true;
        prompts.heard(CHAT, &Heard::Report(ended), Instant::now(), &board);
        // The board says no more of that work by the time the line is sent.
        says(&prompts, &mut board, Event::Stop);
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        prompts.heard(CHAT, &tool(ITS_PID, None), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn a_tool_begun_outside_a_turn_clears_the_line_and_its_late_prompt_clears_no_other() {
        let (prompts, mut board) = at_rest();
        // Long enough after the last turn that the tool is not of that turn, gone on.
        prompts.typed(
            CHAT,
            Some(Whose::Person),
            b"go on\r",
            Instant::now() + A_LINE_IS_TAKEN_WITHIN,
            chat_is(&board, CHAT),
        );
        for other in [tool(ITS_PID + 1, None), tool(ITS_PID, Some("a-helper"))] {
            prompts.heard(CHAT, &other, Instant::now(), &board);
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        }
        prompts.heard(CHAT, &tool(ITS_PID, None), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        says(&prompts, &mut board, Event::Stop);

        typed(&prompts, &board, Some(Whose::Person), b"and on\r");
        prompts.heard_late(&late(ITS_PID), Instant::now(), &board);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
    }

    #[test]
    fn only_the_chat_s_own_run_begins_the_turn_that_takes_a_line() {
        let (prompts, mut board) = at_rest();
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        for other in [
            report(Event::UserPromptSubmit, ITS_PID + 1, None),
            report(Event::UserPromptSubmit, ITS_PID, Some("a-helper")),
        ] {
            prompts.heard(CHAT, &other, Instant::now(), &board);
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        }
        says(&prompts, &mut board, Event::UserPromptSubmit);
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_chat_this_host_did_not_start_or_whose_keys_did_not_arrive_is_not_known() {
        let (prompts, board) = at_rest();
        prompts.not_typed(CHAT);
        assert_eq!(prompts.left(CHAT), InPrompt::NotKnown);
        // Taken back from the last host, or started again after its end was forgotten.
        prompts.forget(CHAT);
        assert_eq!(prompts.left(CHAT), InPrompt::NotSeen);
        typed(&prompts, &board, Some(Whose::Terminal), b"\x1b[I");
        assert_eq!(prompts.left(CHAT), InPrompt::NotSeen);
    }

    /// The environment a chat on `harness` starts with.
    fn env_on(harness: &str) -> impl Fn(&str) -> Option<String> + use<> {
        let harness = harness.to_owned();
        move |want| match want {
            crate::hookwire::PROMPT_KEY_ENV => Some("5f".repeat(32)),
            crate::hookwire::HARNESS_ENV => Some(harness.clone()),
            _ => None,
        }
    }

    /// As [`at_rest`], a chat that started here on `harness` with a prompt key.
    fn at_rest_on(harness: &str) -> (Prompts, Board) {
        let (_, board) = at_rest();
        let prompts = Prompts::default();
        prompts.starts_with(CHAT, &env_on(harness));
        prompts.starts_empty(CHAT);
        let started = report(Event::SessionStart, ITS_PID, None);
        prompts.heard(CHAT, &started, Instant::now(), &board);
        (prompts, board)
    }

    /// `heard` as it comes in: told here first, and only then to a board.
    fn comes_in(prompts: &Prompts, board: &mut Board, heard: &Heard) {
        prompts.heard(CHAT, heard, Instant::now(), board);
        board.hear_at(heard, 0);
    }

    /// Process `pid`'s hook on `harness` reports that it took `words`.
    fn took(pid: u32, harness: &str, words: &str) -> Heard {
        let Heard::Report(mut taken) = report(Event::UserPromptSubmit, pid, None) else {
            unreachable!("a report")
        };
        taken.detail.whole_prompt =
            crate::promptline::WholePrompt::reported(words, &env_on(harness)).map(Box::new);
        Heard::Report(taken)
    }

    /// Its session `started`, in `conversation`.
    fn session(started: Started, conversation: &str) -> Heard {
        let Heard::Report(mut said) = report(Event::SessionStart, ITS_PID, None) else {
            unreachable!("a report")
        };
        said.detail.started = started;
        said.conversation = Conversation::Named(conversation.to_owned());
        Heard::Report(said)
    }

    #[test]
    fn the_first_report_of_a_run_counts_though_no_board_has_moved_by_it() {
        let mut board = Board::default();
        board.opened(CHAT, Some(crate::harness::Harness::ClaudeCode), None);
        let prompts = Prompts::default();
        prompts.starts_with(CHAT, &env_on("claude-code"));
        prompts.starts_empty(CHAT);
        let start = session(Started::Freshly, "its-own");
        comes_in(&prompts, &mut board, &start);
        typed(&prompts, &board, Some(Whose::Person), b"go on");
        assert!(prompts.holds_words(CHAT), "it is at its prompt");
        typed(&prompts, &board, Some(Whose::Person), b"\r");
        comes_in(&prompts, &mut board, &took(ITS_PID, "claude-code", "go on"));
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
    }

    #[test]
    fn a_session_cleared_is_at_its_prompt_and_one_compacted_says_nothing() {
        for (started, conversation, held) in [
            (Started::Cleared, "another", true),
            (Started::Compacted, "its-own", false),
        ] {
            let (prompts, mut board) = at_rest_on("claude-code");
            typed(&prompts, &board, Some(Whose::Person), b"/clear\r");
            comes_in(&prompts, &mut board, &session(started, conversation));
            typed(&prompts, &board, Some(Whose::Person), b"made-up");
            assert_eq!(prompts.holds_words(CHAT), held, "{started:?}");
        }
    }

    #[test]
    fn a_quiet_minute_after_ctrl_s_is_enough_only_where_the_harness_never_says_it_sits_idle() {
        for (harness, left) in [
            ("claude-code", InPrompt::NotKnown),
            ("codex", InPrompt::Nothing),
        ] {
            let (prompts, mut board) = at_rest_on(harness);
            typed(&prompts, &board, Some(Whose::Person), b"aside\x13one\r");
            comes_in(&prompts, &mut board, &took(ITS_PID, harness, "one"));
            comes_in(&prompts, &mut board, &report(Event::Stop, ITS_PID, None));
            let later = Instant::now() + A_LINE_IS_TAKEN_WITHIN;
            let person = Some(Whose::Person);
            prompts.typed(CHAT, person, b"two\r", later, chat_is(&board, CHAT));
            prompts.heard(CHAT, &took(ITS_PID, harness, "two"), later, &board);
            assert_eq!(prompts.left(CHAT), left, "{harness}");
        }
    }

    #[test]
    fn a_line_heard_while_a_question_is_open_does_not_close_it() {
        let (prompts, mut board) = at_rest_on("claude-code");
        let begins = report(Event::UserPromptSubmit, ITS_PID, None);
        comes_in(&prompts, &mut board, &begins);
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        prompts.asks(CHAT);
        comes_in(&prompts, &mut board, &took(ITS_PID, "claude-code", "go on"));
        typed(&prompts, &board, Some(Whose::Person), b"an-answer");
        assert!(!prompts.holds_words(CHAT));
        assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);

        // Nor does its turn's end, where a helper of its own may ask still.
        typed(&prompts, &board, Some(Whose::Person), b"\x03");
        for (at_work, held) in [(true, false), (false, true)] {
            let Heard::Report(mut ended) = report(Event::Stop, ITS_PID, None) else {
                unreachable!("a report")
            };
            ended.detail.helpers_at_work = at_work;
            prompts.heard(CHAT, &Heard::Report(ended), Instant::now(), &board);
            typed(&prompts, &board, Some(Whose::Person), b"made-up");
            assert_eq!(prompts.holds_words(CHAT), held, "{at_work}");
            typed(&prompts, &board, Some(Whose::Person), b"\x03");
        }
    }

    #[test]
    fn a_line_sent_in_a_turn_is_proven_on_the_harnesses_measured_alone() {
        for (harness, left) in [
            ("claude-code", InPrompt::Nothing),
            ("codex", InPrompt::Nothing),
            ("opencode", InPrompt::NotKnown),
        ] {
            let (prompts, mut board) = at_rest_on(harness);
            says(&prompts, &mut board, Event::UserPromptSubmit);
            typed(&prompts, &board, Some(Whose::Person), b"go on\r");
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown, "{harness}");
            let taken = took(ITS_PID, harness, "go on");
            prompts.heard(CHAT, &taken, Instant::now(), &board);
            assert_eq!(prompts.left(CHAT), left, "{harness}");
        }
    }

    #[test]
    fn a_report_of_other_words_or_of_another_run_proves_nothing() {
        for (pid, words, left) in [
            (ITS_PID, "left there go on", InPrompt::NotKnown),
            (ITS_PID + 1, "go on", InPrompt::NotKnown),
            (ITS_PID, "go on", InPrompt::Nothing),
        ] {
            let (prompts, mut board) = at_rest_on("codex");
            says(&prompts, &mut board, Event::UserPromptSubmit);
            typed(&prompts, &board, Some(Whose::Person), b"go on\r");
            let taken = took(pid, "codex", words);
            prompts.heard(CHAT, &taken, Instant::now(), &board);
            assert_eq!(prompts.left(CHAT), left, "{pid} {words}");
        }
    }

    #[test]
    fn the_words_are_held_for_a_measured_harness_until_enter() {
        for (harness, held) in [("claude-code", true), ("codex", true), ("opencode", false)] {
            let (prompts, board) = at_rest_on(harness);
            typed(&prompts, &board, Some(Whose::Person), b"made-up");
            let holds = |prompts: &Prompts| prompts.kept()[&CHAT].line.holds_words();
            assert_eq!(holds(&prompts), held, "{harness}");
            typed(&prompts, &board, Some(Whose::Person), b"\r");
            assert!(!holds(&prompts), "{harness}: sent");
        }
    }

    #[test]
    fn the_words_are_wiped_as_the_harness_shows_a_question() {
        // Its own, or a helper's.
        for asker in [None, Some("a-helper")] {
            let (prompts, mut board) = at_rest_on("claude-code");
            let begins = report(Event::UserPromptSubmit, ITS_PID, None);
            comes_in(&prompts, &mut board, &begins);
            typed(&prompts, &board, Some(Whose::Person), b"made-up");
            assert!(prompts.holds_words(CHAT));
            let asks = report(Event::Notification, ITS_PID, asker);
            prompts.heard(CHAT, &asks, Instant::now(), &board);
            assert!(!board.waits_on_its_prompt(CHAT), "no board says so yet");
            assert!(!prompts.holds_words(CHAT), "{asker:?}: wiped");
            typed(&prompts, &board, Some(Whose::Person), b"an-answer");
            assert!(!prompts.holds_words(CHAT), "{asker:?}: none held since");
        }
    }

    #[test]
    fn a_permission_asked_for_wipes_the_words_and_so_does_a_digit_that_answers_it() {
        let (prompts, mut board) = at_rest_on("codex");
        let begins = report(Event::UserPromptSubmit, ITS_PID, None);
        comes_in(&prompts, &mut board, &begins);
        typed(&prompts, &board, Some(Whose::Person), b"made-up");
        assert!(prompts.holds_words(CHAT));
        prompts.asks(CHAT);
        assert!(!prompts.holds_words(CHAT));

        // Where only the board was told of it.
        let (prompts, mut board) = at_rest_on("codex");
        comes_in(&prompts, &mut board, &begins);
        typed(&prompts, &board, Some(Whose::Person), b"made-up");
        board.hear_at(&report(Event::Notification, ITS_PID, None), 0);
        assert_eq!(chat_is(&board, CHAT), ChatIs::ShowingAPrompt);
        typed(&prompts, &board, Some(Whose::Person), b"1");
        assert!(!prompts.holds_words(CHAT));
    }

    #[test]
    fn a_chat_taken_back_from_the_last_host_is_not_known_for_the_rest_of_its_run() {
        let (_, mut board) = at_rest();
        let prompts = Prompts::default();
        for words in ["go on", "and on", "and on again"] {
            typed(&prompts, &board, Some(Whose::Person), words.as_bytes());
            assert!(!prompts.holds_words(CHAT), "{words}");
            typed(&prompts, &board, Some(Whose::Person), b"\r");
            comes_in(&prompts, &mut board, &took(ITS_PID, "claude-code", words));
            comes_in(&prompts, &mut board, &report(Event::Stop, ITS_PID, None));
            assert_eq!(chat_is(&board, CHAT), ChatIs::AtRest);
            assert_eq!(prompts.left(CHAT), InPrompt::NotKnown, "{words}");
        }
    }

    /// What the next host would be told of chat 7's prompt at `at`.
    fn handed_on(prompts: &Prompts, board: &Board, at: Instant) -> Option<PromptHolds> {
        let handed = prompts.to_keep(CHAT, at, chat_is(board, CHAT))?;
        Some(handed.holds)
    }

    #[test]
    fn a_prompt_is_handed_on_only_at_rest_and_where_nothing_else_bears_on_it() {
        type Then = fn(&Prompts, &mut Board);
        fn types(prompts: &Prompts, board: &Board, keys: &[&[u8]]) {
            for key in keys {
                typed(prompts, board, Some(Whose::Person), key);
            }
        }
        let rows: [(&str, Then, Option<PromptHolds>); 14] = [
            ("no key", |_, _| {}, Some(PromptHolds::Nothing)),
            (
                "an Enter as it woke, so its next turn may be no line's",
                |prompts, board| {
                    typed(prompts, board, Some(Whose::PersonAsItWoke), b"\r");
                    assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
                },
                None,
            ),
            (
                "a paste that has begun",
                |prompts, board| types(prompts, board, &[b"\x1b[200~", b"pasted"]),
                None,
            ),
            (
                "work of its own that is out now",
                |prompts, board| {
                    let Heard::Report(mut ended) = report(Event::Stop, ITS_PID, None) else {
                        unreachable!("a report")
                    };
                    ended.detail.helpers_at_work = true;
                    board.hear_at(&Heard::Report(ended), 0);
                    assert_eq!(chat_is(board, CHAT), ChatIs::AtRestWithWorkOut);
                    assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
                },
                None,
            ),
            (
                "words",
                |prompts, board| types(prompts, board, &[b"go on"]),
                Some(PromptHolds::Something),
            ),
            (
                "text purlis put there",
                |prompts, board| typed(prompts, board, Some(Whose::PurlisPutThere), b"a prompt"),
                Some(PromptHolds::Something),
            ),
            (
                "a line whose turn has not begun",
                |prompts, board| types(prompts, board, &[b"go on\r"]),
                None,
            ),
            (
                "a turn",
                |prompts, board| {
                    types(prompts, board, &[b"go on\r"]);
                    comes_in(prompts, board, &took(ITS_PID, "claude-code", "go on"));
                },
                None,
            ),
            (
                "words put aside",
                |prompts, board| types(prompts, board, &[b"go on", b"\x13"]),
                None,
            ),
            (
                "an Escape and a letter taken back",
                |prompts, board| types(prompts, board, &[b"\x1b", b"x", b"\x7f"]),
                None,
            ),
            (
                "a key nobody said is theirs",
                |prompts, board| typed(prompts, board, None, b"x"),
                None,
            ),
            (
                "keys that did not arrive",
                |prompts, _| prompts.not_typed(CHAT),
                None,
            ),
            (
                "a question that may be shown",
                |prompts, _| prompts.asks(CHAT),
                None,
            ),
            (
                "a question on the board alone",
                |_, board| {
                    // One is shown in a turn: a notice at rest is not read as a question there.
                    board.hear_at(&report(Event::UserPromptSubmit, ITS_PID, None), 0);
                    board.hear_at(&report(Event::Notification, ITS_PID, None), 0);
                    assert_eq!(chat_is(board, CHAT), ChatIs::ShowingAPrompt);
                },
                None,
            ),
        ];
        for harness in ["claude-code", "codex"] {
            for (what, then, told) in &rows {
                let (prompts, mut board) = at_rest_on(harness);
                then(&prompts, &mut board);
                let now = Instant::now();
                assert_eq!(handed_on(&prompts, &board, now), *told, "{harness}: {what}");
            }
        }
        let taken_back = Prompts::default();
        assert_eq!(handed_on(&taken_back, &at_rest().1, Instant::now()), None);
        // Started with no word of its harness, so the next host could not follow it.
        let (unnamed, board) = at_rest();
        let later = Instant::now() + A_LINE_IS_TAKEN_WITHIN;
        assert_eq!(handed_on(&unnamed, &board, later), None);
    }

    /// #10601: a hook is answered only once what was handed on is taken back. Else a host that ends in
    /// between leaves the next one what a line it never hears made untrue.
    #[test]
    fn every_line_heard_waits_until_what_was_handed_on_is_taken_back() {
        use std::sync::mpsc;
        use std::time::Duration;
        const A_WHILE: Duration = Duration::from_millis(200);
        const PATIENCE: Duration = Duration::from_secs(20);

        let prompts = Arc::new(Prompts::default());
        let (begun, begins) = mpsc::channel();
        let (go_on, waits) = mpsc::channel::<()>();
        prompts.tells_when_heard(
            CHAT,
            Box::new(move || {
                begun.send(()).unwrap();
                waits.recv().unwrap();
            }),
        );
        let (answered, answers) = mpsc::channel();
        let hears = |line: &'static str, chat: u32| {
            let (prompts, answered) = (Arc::clone(&prompts), answered.clone());
            std::thread::spawn(move || {
                prompts.was_heard(chat);
                answered.send(line).unwrap();
            });
        };

        hears("the first", CHAT);
        begins
            .recv_timeout(PATIENCE)
            .expect("it is being taken back");
        hears("the second", CHAT);
        assert_eq!(
            answers.recv_timeout(A_WHILE),
            Err(mpsc::RecvTimeoutError::Timeout),
            "neither is answered yet"
        );
        // Nothing else waits for it: another chat's line, or another chat that is handed on.
        hears("another chat's", CHAT + 1);
        assert_eq!(answers.recv_timeout(PATIENCE), Ok("another chat's"));
        prompts.tells_when_heard(CHAT + 1, Box::new(|| {}));

        go_on.send(()).unwrap();
        let mut both = [(); 2].map(|()| answers.recv_timeout(PATIENCE).expect("answered"));
        both.sort_unstable();
        assert_eq!(both, ["the first", "the second"]);
    }

    #[test]
    fn a_turn_just_over_may_go_on_so_its_prompt_is_not_handed_on_yet() {
        let (prompts, mut board) = at_rest_on("codex");
        typed(&prompts, &board, Some(Whose::Person), b"go on\r");
        comes_in(&prompts, &mut board, &took(ITS_PID, "codex", "go on"));
        comes_in(&prompts, &mut board, &report(Event::Stop, ITS_PID, None));
        assert_eq!(prompts.left(CHAT), InPrompt::Nothing);
        let now = Instant::now();
        assert_eq!(handed_on(&prompts, &board, now), None);
        assert_eq!(
            handed_on(&prompts, &board, now + A_LINE_IS_TAKEN_WITHIN),
            Some(PromptHolds::Nothing)
        );
    }

    /// Chat 7 as the next host has it, told that its prompt holds `holds`.
    fn goes_on_with(harness: &str, holds: PromptHolds) -> Prompts {
        let prompts = Prompts::default();
        let handed = HandedPrompt {
            holds,
            harness: harness.to_owned(),
        };
        prompts.goes_on(CHAT, &handed, PromptSalt::read(&env_on(harness)));
        prompts
    }

    #[test]
    fn a_chat_goes_on_from_what_the_last_host_said_and_is_handed_on_again() {
        for harness in ["claude-code", "codex", "opencode"] {
            let (_, mut board) = at_rest();
            let prompts = goes_on_with(harness, PromptHolds::Nothing);
            assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::Nothing);
            let now = Instant::now();
            assert_eq!(
                handed_on(&prompts, &board, now),
                Some(PromptHolds::Nothing),
                "{harness}"
            );
            typed(&prompts, &board, Some(Whose::Person), b"go on\r");
            assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);
            comes_in(&prompts, &mut board, &took(ITS_PID, harness, "go on"));
            comes_in(&prompts, &mut board, &report(Event::Stop, ITS_PID, None));
            assert_eq!(
                handed_on(&prompts, &board, Instant::now() + A_LINE_IS_TAKEN_WITHIN),
                Some(PromptHolds::Nothing),
                "{harness}"
            );
        }
    }

    /// Chat 7, taken back at rest with nothing in its prompt, beside a spool of its own.
    struct Beside {
        prompts: Prompts,
        board: Board,
        spool: PathBuf,
        token: crate::hookwire::ChatToken,
        _held: tempfile::TempDir,
    }

    impl Beside {
        fn a_spool() -> Self {
            let held = tempfile::tempdir().unwrap();
            let spool = held.path().join(".purlis/app/spool");
            let tokens = Arc::new(ChatTokens::spooling_into(spool.clone()));
            let token = tokens.issue_to_this_process(CHAT).unwrap();
            let mut prompts = goes_on_with("codex", PromptHolds::Nothing);
            prompts.spool = Some((spool.clone(), tokens));
            let (_, board) = at_rest();
            let beside = Self {
                prompts,
                board,
                spool,
                token,
                _held: held,
            };
            assert_eq!(beside.holds(), PromptHolds::Nothing);
            beside
        }

        fn holds(&self) -> PromptHolds {
            self.prompts.holds(CHAT, ChatIs::AtRest)
        }

        /// `event` is heard with no window there, and its hook keeps a copy.
        fn hears_and_keeps(&mut self, event: Event) {
            let heard = report(event, ITS_PID, None);
            let Heard::Report(line) = &heard else {
                unreachable!("a report")
            };
            let delivery = crate::hookwire::Delivery::new().unwrap();
            let content = crate::hookwire::content_of(line);
            let known = crate::hookwire::deliveries();
            assert!(known.begin(CHAT, &delivery, &content, std::time::Duration::ZERO));
            {
                let _line = crate::hookwire::BeingHeard::held(CHAT, &delivery, &content);
                comes_in(&self.prompts, &mut self.board, &heard);
                crate::hookwire::this_line_is_heard();
            }
            known.finish(CHAT, &delivery, &content, false);
            let kept = crate::hookwire::with_delivery(line, Some(&delivery)).unwrap();
            crate::hookwire::spool::append_patiently(&self.spool, CHAT, &self.token, &kept)
                .unwrap();
        }

        /// A hook keeps a line that no host heard.
        fn keeps_a_missed_line(&self) {
            let Heard::Report(line) = report(Event::Notification, ITS_PID, None) else {
                unreachable!("a report")
            };
            let delivery = crate::hookwire::Delivery::new().unwrap();
            let kept = crate::hookwire::with_delivery(&line, Some(&delivery)).unwrap();
            crate::hookwire::spool::append_patiently(&self.spool, CHAT, &self.token, &kept)
                .unwrap();
        }

        /// The file of a line that a hook is writing.
        fn half_written(&self) -> PathBuf {
            let key = crate::hookwire::spool::SpoolKey::of(&self.token).id();
            let folder = self.spool.join(CHAT.to_string());
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join(format!("{key}.900.part"));
            std::fs::write(&file, "{").unwrap();
            file
        }
    }

    /// #11121: with no window each line leaves a copy, which is of no line that anyone missed.
    #[test]
    fn copies_of_the_lines_heard_here_do_not_keep_the_prompt_not_known_past_its_turn() {
        let mut chat = Beside::a_spool();
        for turn in ["the first", "the next"] {
            chat.hears_and_keeps(Event::UserPromptSubmit);
            chat.hears_and_keeps(Event::Stop);
            assert_eq!(chat.holds(), PromptHolds::Nothing, "{turn}");
        }

        let mut chat = Beside::a_spool();
        chat.keeps_a_missed_line();
        assert_eq!(chat.holds(), PromptHolds::NotKnown);
        chat.hears_and_keeps(Event::Stop);
        assert_eq!(chat.holds(), PromptHolds::NotKnown, "it waits there yet");
    }

    /// #11121: a line that is being written may be one that no host heard, and may be lost yet. So it
    /// counts as one until the chat's own turn ended.
    #[test]
    fn a_line_being_written_leaves_the_prompt_not_known_until_the_turn_ends() {
        let mut chat = Beside::a_spool();
        let file = chat.half_written();
        assert_eq!(chat.holds(), PromptHolds::NotKnown);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(chat.holds(), PromptHolds::NotKnown, "it may be lost");
        chat.hears_and_keeps(Event::Stop);
        assert_eq!(chat.holds(), PromptHolds::Nothing);
    }

    /// #11121: a line that comes after the look made for a turn's end, and before that end is taken in,
    /// is one that nobody read.
    #[test]
    fn a_line_that_comes_while_a_turns_end_is_taken_in_is_not_passed_over() {
        let mut chat = Beside::a_spool();
        let ended = report(Event::Stop, ITS_PID, None);
        let look = chat.prompts.looks(CHAT);
        chat.keeps_a_missed_line();
        let now = Instant::now();
        chat.prompts
            .heard_after(look.as_ref(), CHAT, &ended, now, &chat.board);
        chat.board.hear_at(&ended, 0);
        assert_eq!(chat.holds(), PromptHolds::NotKnown);
    }

    #[test]
    fn words_the_last_host_told_of_keep_a_line_out_until_they_are_sent() {
        for harness in ["claude-code", "codex"] {
            let prompts = goes_on_with(harness, PromptHolds::Something);
            assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::Something);
            let (_, board) = at_rest();
            typed(&prompts, &board, Some(Whose::Person), b"\r");
            assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);
        }
    }

    /// The last host says nothing of an Escape typed before, after which a letter is a command.
    #[test]
    fn a_letter_taken_back_first_leaves_a_prompt_handed_over_not_known() {
        let (_, board) = at_rest();
        let prompts = goes_on_with("claude-code", PromptHolds::Nothing);
        typed(&prompts, &board, Some(Whose::Person), b"p");
        typed(&prompts, &board, Some(Whose::Person), b"\x7f");
        assert_eq!(prompts.holds(CHAT, ChatIs::AtRest), PromptHolds::NotKnown);
    }

    #[test]
    fn what_was_handed_over_is_not_known_with_no_key_to_prove_it_by_or_a_word_of_a_later_host() {
        for harness in ["claude-code", "codex"] {
            let prompts = Prompts::default();
            let handed = HandedPrompt {
                holds: PromptHolds::Nothing,
                harness: harness.to_owned(),
            };
            prompts.goes_on(CHAT, &handed, None);
            assert_eq!(prompts.left(CHAT), InPrompt::NotSeen, "{harness}");
            let later = goes_on_with(harness, PromptHolds::NotKnown);
            assert_eq!(later.left(CHAT), InPrompt::NotSeen, "{harness}");
        }
    }

    #[test]
    fn a_key_is_taken_by_the_start_it_was_for_and_goes_with_the_chat() {
        let (prompts, board) = at_rest_on("codex");
        assert!(prompts.about_to_start().is_empty());
        // Started again under its number with no key: the last one's proves nothing here.
        prompts.starts_empty(CHAT);
        typed(&prompts, &board, Some(Whose::Person), b"made-up");
        assert!(!prompts.kept()[&CHAT].line.holds_words());
        // One that did not start after all.
        prompts.starts_with(CHAT, &env_on("codex"));
        prompts.forget(CHAT);
        assert!(prompts.about_to_start().is_empty());
        assert!(prompts.kept().is_empty());
    }
}
