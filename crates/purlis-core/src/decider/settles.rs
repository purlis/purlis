// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a home settles of its chats while no window holds the project** (#2226): a task's report
//! and a chat's session record, asked for as the window is asked, and decided by the same rules
//! ([`crate::taskreport::comes`]).
//!
//! **Whose task a chat is, is what a window told the home**, never what a file says. A home that
//! was told of no chat, as one started again with no window is, takes nothing. Nor does it take a
//! report of a chat its window did not say it may settle ([`ChatFacts::settles_here`]): one being
//! stopped or cancelled, or any chat of a window that settles none here.
//!
//! **One settles at a time, and a window that takes the project waits for it** ([`Home::held_by`]),
//! so a report is the home's to settle or the window's, never both. The dispatch's record keeps
//! that the home settled it, so the word stands over a restart of the home too.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use super::*;
use crate::handback::{self, For};
use crate::hookwire::{RecordAsk, ReportBack};
use crate::taskreport::comes::{Comes, Standing, Word, comes_to};
use crate::taskreport::{self, Goes, Known, Lands, Stop};

impl Home {
    /// **The home's answer to a ticket, a report or a session record asked for with no window
    /// there**, on hook connection `connection`. `None` leaves it to the window, which is also how
    /// it is refused where none is there.
    pub(super) fn settles(
        &self,
        ask: &Ask,
        connection: u64,
        board: &dyn Fn() -> Board,
    ) -> Option<Answer> {
        if !matches!(
            ask,
            Ask::Ticket { .. } | Ask::Report(_) | Ask::SessionRecord(_)
        ) {
            return None;
        }
        let settling = lock(&self.settling);
        let me = self.alone_with(ask.chat())?;
        let answer = match ask {
            // Only a report is settled here, so only a task's ticket is worth one.
            Ask::Ticket { chat } if me.from.is_some() && me.settles_here => self
                .tickets
                .mint(*chat, connection, Instant::now())
                .map(|ticket| Answer::Ticket { ticket }),
            Ask::Report(back) if me.settles_here => self
                .tickets
                .spend(back.chat, connection, &back.ticket, Instant::now())
                .and_then(|()| self.reported(&me, back, board)),
            // Begun under the hold and written without it: git is asked of the chat's folder, and
            // a window that takes the project does not wait for that.
            Ask::SessionRecord(ask) if me.records_here => {
                let _writing = Writing::begun(self);
                drop(settling);
                self.recorded(&me, ask)
            }
            _ => return None,
        };
        Some(answer.unwrap_or_else(|why| Answer::No { why }))
    }

    /// Chat `chat`, where no window holds the project and one told the home of it.
    fn alone_with(&self, chat: u32) -> Option<ChatFacts> {
        let holds = lock(&self.holds);
        if !holds.links.is_empty() {
            return None;
        }
        holds.in_use(chat).cloned()
    }

    fn reported(
        &self,
        me: &ChatFacts,
        back: &ReportBack,
        board: &dyn Fn() -> Board,
    ) -> Result<Answer, String> {
        let from = me.from.as_ref().ok_or("this chat was dispatched by none")?;
        let record = dispatchrecord::latest_for(&self.root, &me.as_recorded()).ok_or(
            "purlis has no record of this chat's dispatch, so its report needs the window",
        )?;
        let asker = self.asker_that_reads(from, board);
        let word = Word::Report {
            summary: &back.summary,
            said: back.task.as_ref(),
            below: Vec::new(),
            // No window is there to read its request and hold its wait, so it ends at its report.
            starts: None,
        };
        let standing = Standing {
            from,
            asker_reads: asker.is_some(),
            // Neither stopped nor cancelled, or its window would not have it settled here.
            stop: Stop::default(),
            limit: None,
            known: Known {
                cancelled: false,
                record: dispatchrecord::worker_last_record(&self.root, &record)
                    .and_then(|path| handback::record_path(&path)),
                stepped_in: me.stepped_in,
                branch: branch_of(&record),
            },
        };
        let comes = comes_to(standing, word)?.ok_or("there is nothing to report")?;
        // One the record says ended otherwise is not ended twice.
        let waits_for_it = match comes.record.as_ref().map(|one| one.lands) {
            Some(Lands::OnceMore) => !record.running(),
            _ => record.running(),
        };
        if !waits_for_it {
            return Err(
                "this chat's dispatch has ended already, so its report needs the window".to_owned(),
            );
        }
        let to = asker.map_or_else(|| from.name.clone(), |asker| asker.name);
        self.carried_out(me, from, &record, &comes, &to)?;
        // Its program is the window's to end, once one is back: so it is not said to end.
        Ok(comes.answer(to, false))
    }

    /// Leaves what `comes` says for the chat that asked, and then ends the record with it.
    fn carried_out(
        &self,
        me: &ChatFacts,
        from: &HandedFrom,
        record: &Dispatched,
        comes: &Comes,
        to: &str,
    ) -> Result<(), String> {
        let (Some(says), Some(lands)) = (&comes.says, &comes.record) else {
            return Err("there is nothing to report".to_owned());
        };
        let sender = taskreport::Sender {
            name: &me.name,
            pool: None,
            workspace: me.workspace.clone().map(Place::Workspace),
        };
        let report = taskreport::written(
            from,
            sender,
            to,
            says.summary.clone(),
            says.task.clone(),
            says.stopped.clone(),
        );
        let whose = match says.goes {
            Goes::ToTheAsker => Some(For::Chat(from.chat)),
            Goes::ToItsWorkspace => Some(For::Place(&from.workspace)),
            Goes::ToThePerson => None,
        };
        let left = whose
            .map(|whose| {
                let settlement = dispatchrecord::settlement_of(record);
                let by = me.id.as_deref();
                handback::leave_settling(&self.root, whose, &report, by, &settlement)
            })
            .transpose()
            .map_err(|why| format!("the report could not be kept ({why})"))?;
        let owes = comes.owes.unwrap_or(from.report);
        let ending = dispatchrecord::ended_reporting(
            record,
            lands.outcome,
            &lands.text,
            lands.changed.as_deref(),
            me.id
                .as_deref()
                .and_then(|id| crate::usage::spent(&self.root, id)),
        );
        let undelivered = (says.goes == Goes::ToItsWorkspace).then(|| {
            left.as_deref()
                .and_then(|file| handback::kept_name(&self.root, file))
        });
        let settled = dispatchrecord::settled_at_home(
            &self.root,
            &record.id,
            dispatchrecord::AtHome {
                lands: lands.lands,
                ending,
                owes,
                undelivered,
                unread: says.goes != Goes::ToTheAsker,
            },
            jiff::Timestamp::now(),
        );
        if !matches!(settled, Ok(true)) {
            // Nothing was settled, so nothing is left either: the chat may send it again.
            if let Some(file) = left {
                handback::took(&self.root, &file);
            }
            return Err("the report could not be put on this dispatch's record".to_owned());
        }
        if let Some(one) = lock(&self.holds).chats.get_mut(&me.chat)
            && let Some(from) = &mut one.from
        {
            from.report = owes;
        }
        Ok(())
    }

    /// **Task `chat`'s program ended with no window there**, and its record says so and that its
    /// asking chat is owed the word ([`dispatchrecord::ended_unwatched`]): where that chat reads,
    /// it is handed it now, once, as one that comes back is. The window finds it told
    /// ([`taskreport::told_by_its_host`]).
    pub(super) fn tells_of_its_end(&self, chat: u32, board: &dyn Fn() -> Board) {
        let _settling = lock(&self.settling);
        let Some(me) = self.alone_with(chat).filter(|me| me.settles_here) else {
            return;
        };
        let Some(from) = &me.from else { return };
        let Some(record) = dispatchrecord::latest_for(&self.root, &me.as_recorded())
            .filter(taskreport::settled_by_its_host)
        else {
            return;
        };
        if self.asker_that_reads(from, board).is_none() {
            return;
        }
        let owing = crate::dispatchrestart::take_back(&self.root, |one| one.id == record.id);
        crate::dispatchrestart::hand_to(&self.root, &owing, from.chat);
    }

    /// **The chat that asked, where it reads what is left for it**: it is open under the number
    /// and the lasting id it asked by, and its program still runs.
    fn asker_that_reads(&self, from: &HandedFrom, board: &dyn Fn() -> Board) -> Option<ChatFacts> {
        let asker = lock(&self.holds).in_use(from.chat).cloned()?;
        let same = from.id.is_some() && asker.id == from.id;
        let ended = matches!(
            Stands::on(&board(), from.chat).state,
            State::Done | State::Failed
        );
        (same && !ended).then_some(asker)
    }

    /// Writes the session record `ask` hands over, by what the window told of the chat. It closes
    /// no tab: a smart close is the window's.
    fn recorded(&self, me: &ChatFacts, ask: &RecordAsk) -> Result<Answer, String> {
        self.records.allow(ask.chat, Instant::now())?;
        let asker = crate::sessionrecord::Asker {
            number: me.chat,
            place: me
                .workspace
                .clone()
                .map_or(Place::PlaneRoot, Place::Workspace),
            persona: me.persona.clone(),
        };
        let now = jiff::Zoned::now().datetime();
        let recorded = crate::sessionrecord::brokered(&self.root, &asker, ask, now)?;
        dispatchrecord::session_recorded(&self.root, &me.as_recorded(), &recorded.shown);
        lock(&self.holds).wrote.push(WroteRecord {
            settlement: dispatchrecord::mint(),
            chat: me.chat,
            id: me.id.clone(),
            path: recorded.shown.clone(),
            smart_closing: me.smart_closing,
        });
        Ok(Answer::Recorded {
            record: recorded.shown,
            closes: false,
            warnings: recorded.warnings,
        })
    }

    /// **What the home settled of `chats` that no window has said it knows**: each report its
    /// record says was settled at home, with what the task owes since. Read from the records, so it
    /// stands over a restart of the home.
    ///
    /// **Only the window's word that it knows a settlement, in `knows`, ends it**: what a window
    /// says a task owes does not, since a task may owe the same before and after a report. A
    /// window that takes one over says so on the record too.
    ///
    /// Each chat is looked at as it is first told since a `whole` telling: nothing is settled here
    /// while a window is there.
    pub(super) fn settled_of(
        &self,
        chats: &[ChatFacts],
        whole: bool,
        knows: &[String],
    ) -> Vec<Settled> {
        let mut told = lock(&self.told_settled);
        for known in knows {
            if let Some(record) = told.records.remove(known)
                && let Err(why) = dispatchrecord::settlement_known(&self.root, &record, known)
            {
                tracing::warn!("purlis: a report settled at home still says so ({why})");
            }
        }
        if whole {
            told.looked.clear();
        }
        let mut settled_here = Vec::new();
        for one in chats.iter().filter(|one| one.settles_here) {
            if !told.looked.insert(one.chat) {
                continue;
            }
            let record = dispatchrecord::latest_for(&self.root, &one.as_recorded());
            let Some((id, settled)) = record.and_then(|one| Some((one.id, one.settled_at_home?)))
            else {
                continue;
            };
            told.records.insert(settled.id.clone(), id);
            settled_here.push(Settled {
                chat: one.chat,
                id: one.id.clone(),
                settlement: settled.id,
                owes: settled.owes,
            });
        }
        settled_here
    }
}

/// What of the settled reports a window was told ([`Home::settled_of`]).
#[derive(Default)]
pub(super) struct ToldSettled {
    /// The chats looked at since a window last told every chat.
    looked: BTreeSet<u32>,
    /// The dispatch record of each settlement told and not yet known, by the settlement.
    records: BTreeMap<String, String>,
}

/// A session record being written here, counted while it is.
struct Writing<'a>(&'a Home);

impl<'a> Writing<'a> {
    fn begun(home: &'a Home) -> Self {
        lock(&home.holds).writing += 1;
        Self(home)
    }
}

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        lock(&self.0.holds).writing -= 1;
    }
}

/// The branch the app cut for the task `record` is of.
fn branch_of(record: &Dispatched) -> Option<handback::Branch> {
    let tree = record.place.worktree.as_ref()?;
    Some(handback::Branch {
        name: tree.branch.clone()?,
        repo: tree.repo.clone(),
        home: None,
    })
}

/// A session record the home wrote while no window was there, as it tells one that is back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WroteRecord {
    /// What a window says it knows it by ([`Telling::knows`]).
    pub settlement: String,
    pub chat: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Where it is, project-relative.
    pub path: String,
    /// The chat was being smart-closed, by the last window that told of it: that window closes its
    /// tab on this record, and another says that it is kept open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smart_closing: bool,
}

/// A report the home settled while no window was there, as it tells one that is back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settled {
    pub chat: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Which settlement it is.
    pub settlement: String,
    /// What the chat owes since.
    pub owes: Owed,
}
