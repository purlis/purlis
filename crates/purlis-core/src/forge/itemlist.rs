// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A repo's items for the item cache, page by page** (W2, #735): the walk and the cursor
//! [`super::WorkItems::list`] keeps the same on every forge, which asks each page in its own
//! words.
//!
//! A forge lists a repo's issues oldest change first, from a time it takes again (GitHub's
//! `since`, GitLab's `updated_after`: each answers what changed at that time or later). Each
//! page asks from the last change the page before ended on, so nothing at that time is skipped
//! and nothing moves under a page number while an item changes. Only when a whole page changed
//! at one time does the next page ask that time again at its next page number. A first fill
//! (ruling P5) reads the open items changed before its cut-off, then everything changed since
//! the cut-off, open and closed alike, which is what a later poll reads from its cursor.

use jiff::Timestamp;

use super::ForgeError;
use super::backend::{FIRST_FILL_DAYS, ItemPage, LIST_PAGES, Since};
use crate::work::cache::Cached;

/// One page a walk asks the forge for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ask {
    /// The open items alone (a first fill's, before its cut-off), or every state.
    pub open: bool,
    /// The change the page starts at, taken again; none for the first page of the open items.
    pub from: Option<Timestamp>,
    /// The page of the listing from `from`, counted from 1.
    pub page: u32,
}

/// A row of a forge's answer, read for when it changed.
pub(crate) struct Row {
    pub at: Timestamp,
    pub listed: Listed,
}

/// What a row is to the item cache.
pub(crate) enum Listed {
    /// An item the cache takes.
    Item(Cached),
    /// No item (a pull request GitHub lists among its issues): it moves the cursor, and is
    /// left out.
    NotItem,
    /// An item with no page purlis can key it by: left out and counted, not the whole listing
    /// failed.
    Unkeyable,
}

/// A forge's rows per page: a page of fewer is the last.
pub(crate) const PER_PAGE: usize = 100;

/// The items of a repo from `since`, at most [`LIST_PAGES`] pages, each asked with `ask`.
pub(crate) fn list(
    since: Since<'_>,
    doing: &str,
    mut ask: impl FnMut(Ask) -> Result<Vec<Row>, ForgeError>,
) -> Result<ItemPage, ForgeError> {
    let mut walk = Walk {
        ask: &mut ask,
        pages_left: LIST_PAGES,
        items: Vec::new(),
        skipped: 0,
        doing,
    };
    // Where the open items start, if they are still to read; the cut-off; and the page of the
    // change the first walk starts at.
    let (open_from, cutoff, page) = match since {
        Since::First { now } => (
            Some(None),
            Timestamp::from_second(now.as_second() - FIRST_FILL_DAYS * 86_400)
                .map_err(|e| ForgeError::new(format!("{doing}: {e}")))?,
            1,
        ),
        Since::Cursor(text) => match Mark::parse(text) {
            Some(Mark::Open { from, cutoff, page }) => (Some(from), cutoff, page),
            Some(Mark::Since { at, page }) => (None, at, page),
            None => {
                return Err(ForgeError::new(format!(
                    "{doing}: {text:?} is no cursor purlis wrote"
                )));
            }
        },
    };
    // A cursor at the first page of a change starts on the last change a call before read: the
    // rows the forge answers at it again were counted then.
    let read = if page == 1 { READ_ALL } else { 0 };
    let (mut all_page, mut all_read) = (page, read);
    if let Some(from) = open_from {
        // The open items changed before the cut-off: everything after it is read below.
        match walk.walk(true, from, page, read, Some(cutoff))? {
            Walked::Done(_) => (all_page, all_read) = (1, 0),
            Walked::Cut(from, page) => {
                return Ok(walk.page(Mark::Open { from, cutoff, page }, true));
            }
        }
    }
    Ok(
        match walk.walk(false, Some(cutoff), all_page, all_read, None)? {
            Walked::Done(last) => walk.page(
                Mark::Since {
                    at: last.unwrap_or(cutoff),
                    page: 1,
                },
                false,
            ),
            Walked::Cut(from, page) => walk.page(
                Mark::Since {
                    at: from.unwrap_or(cutoff),
                    page,
                },
                true,
            ),
        },
    )
}

/// What a [`list`] has read so far, and how many pages it may still ask.
struct Walk<'a, F> {
    ask: &'a mut F,
    pages_left: usize,
    items: Vec<Cached>,
    /// The rows read that are no item purlis can key, left out, each counted once.
    skipped: usize,
    doing: &'a str,
}

/// Every row a page answers at the change it starts from was read before: a cursor's first
/// page of the change it holds, which a call before read to its last row (#9398's review).
const READ_ALL: usize = usize::MAX;

/// How one state's pages ended.
enum Walked {
    /// They ran out, or reached the cut-off: the last change read, if any.
    Done(Option<Timestamp>),
    /// The pages were spent with more to read, from this change, at this page of it.
    Cut(Option<Timestamp>, u32),
}

impl<F: FnMut(Ask) -> Result<Vec<Row>, ForgeError>> Walk<'_, F> {
    /// Pages of the open items or of every state from `from`, starting at its page `page`,
    /// oldest change first, until a short page, an item changed at `until` or later, or the
    /// walk's pages are spent. The first `read` rows at `from` that are no item were counted
    /// already ([`READ_ALL`]: all of them).
    ///
    /// A page asked from the last change the page before ended on answers that change's rows
    /// again, as GitHub's `since` and GitLab's `updated_after` do: items are kept once by key,
    /// and an unkeyable row, which has none, is counted once by leaving out of the count as
    /// many at that change as the page before counted.
    fn walk(
        &mut self,
        open: bool,
        mut from: Option<Timestamp>,
        mut page: u32,
        mut read: usize,
        until: Option<Timestamp>,
    ) -> Result<Walked, ForgeError> {
        // The page at `from`: a second, after the first, only when a whole page changed at it.
        loop {
            if self.pages_left == 0 {
                return Ok(Walked::Cut(from, page));
            }
            self.pages_left -= 1;
            let rows = (self.ask)(Ask { open, from, page })?;
            let full = rows.len() == PER_PAGE;
            let mut last = None;
            // The rows that are no item at `last`, counted on this page.
            let mut counted_at_last = 0;
            for Row { at, listed } in rows {
                if until.is_some_and(|until| at >= until) {
                    return Ok(Walked::Done(last.or(from)));
                }
                if last != Some(at) {
                    counted_at_last = 0;
                }
                last = Some(at);
                match listed {
                    Listed::Item(item) => self.items.push(item),
                    Listed::NotItem => {}
                    Listed::Unkeyable if Some(at) == from && read > 0 => read -= 1,
                    Listed::Unkeyable => {
                        self.skipped += 1;
                        counted_at_last += 1;
                    }
                }
            }
            if !full {
                return Ok(Walked::Done(last.or(from)));
            }
            if last == from {
                // The whole page changed at `from`: its next page holds rows not read yet.
                page = page.checked_add(1).ok_or_else(|| {
                    ForgeError::new(format!(
                        "{}: more pages changed at {} than purlis can count",
                        self.doing,
                        from.map_or_else(|| "one time".to_owned(), |at| at.to_string())
                    ))
                })?;
                read = 0;
            } else {
                (from, page, read) = (last, 1, counted_at_last);
            }
        }
    }

    /// The items read, each once (a page starts on the change the page before ended on, so it
    /// may read an item again), and where the next call starts.
    fn page(self, next: Mark, more: bool) -> ItemPage {
        let mut seen = std::collections::HashSet::new();
        let mut items: Vec<Cached> = self
            .items
            .into_iter()
            .rev()
            .filter(|item| seen.insert(item.key.clone()))
            .collect();
        items.reverse();
        ItemPage {
            items,
            cursor: next.to_string(),
            more,
            skipped: self.skipped,
        }
    }
}

/// **A [`list`] cursor**: the change a later poll reads from (an RFC 3339 time, to the
/// millisecond where the forge says one), or, in a first fill that ran out of pages among the
/// open items, `open <from> <cut-off>`. Either ends ` p<n>` when the next call starts at page
/// `n` of that change: a whole page or more changed at that one time, and the pages before `n`
/// were read.
///
/// Two corners a cursor cannot see, both rare and both bounded:
///
/// - **A stale page.** ` p<n>` is a position in the listing at that time, not a row. If an item
///   read on an earlier page of it changes before the next call, it moves to a later time, the
///   rows behind it each move up a place, and the one that moves onto page `n - 1` is not read
///   until it changes again. The item that changed is read at its new time all the same.
/// - **An unkeyable row's count.** A call that starts at the first page of its cursor's change
///   counts none of the rows that are no item at that change, as the call before counted them.
///   Where the call before was cut with that change's rows running past its last page, those
///   past it go uncounted; they are left out of the cache either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Since {
        at: Timestamp,
        page: u32,
    },
    Open {
        from: Option<Timestamp>,
        cutoff: Timestamp,
        page: u32,
    },
}
impl Mark {
    fn parse(text: &str) -> Option<Mark> {
        let (text, page) = match text.rsplit_once(" p") {
            Some((text, page)) if page.bytes().all(|b| b.is_ascii_digit()) => {
                (text, page.parse().ok().filter(|page| *page > 1)?)
            }
            _ => (text, 1),
        };
        match text.split(' ').collect::<Vec<_>>()[..] {
            [at] => Some(Mark::Since {
                at: at.parse().ok()?,
                page,
            }),
            ["open", from, cutoff] => Some(Mark::Open {
                from: if from == "-" {
                    None
                } else {
                    Some(from.parse().ok()?)
                },
                cutoff: cutoff.parse().ok()?,
                page,
            }),
            _ => None,
        }
    }
}

impl std::fmt::Display for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let page = match self {
            Mark::Since { at, page } => {
                write!(f, "{at}")?;
                page
            }
            Mark::Open { from, cutoff, page } => {
                match from {
                    Some(from) => write!(f, "open {from} {cutoff}")?,
                    None => write!(f, "open - {cutoff}")?,
                }
                page
            }
        };
        if *page > 1 {
            write!(f, " p{page}")?;
        }
        Ok(())
    }
}
