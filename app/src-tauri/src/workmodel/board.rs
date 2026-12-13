// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Group by one field** (W7, part of #737): the board (by state) and the milestones view (by
//! milestone) are one mechanism, [`group`], over the cached items the model is built from. The
//! view only draws the groups it is handed.
//!
//! - **A milestone's progress is the forge's own** (#9510): in each repo whose milestone list the
//!   fill read ([`Counts`]), its open and closed counts there, those purlis does not hold
//!   included; in a repo whose list did not name it, the items purlis holds of it there. A
//!   milestone shared by title across repos is one group, summed over them, and names the repos
//!   it spans.
//! - **Open milestones first** (#9510): the milestones with open items, the soonest due first,
//!   then the finished ones, then the items in no milestone.
//! - **A state's counts are of the items purlis holds of it**, the ones W6's cap left out of the
//!   rows included.
//! - **A group's rows** are the keys of the model's rows that fall in it, in the model's order.
//! - Pure, like the model: the same items give the same groups, and nothing is written.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use purlis_core::work::State;
use purlis_core::work::cache::{Cached, Place};

/// **The groups of a workspace's items, by each field the view can group by.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkGroups {
    /// The board: Open, then Closed, both always there.
    pub state: Vec<WorkGroup>,
    /// A group per milestone: those with open items first, then the finished ones, each the
    /// soonest due first and those with no due day after them, by title; then the items in no
    /// milestone, where there are any.
    pub milestone: Vec<WorkGroup>,
}

/// **One group**: a board's column or a milestone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkGroup {
    /// What tells it apart from the field's other groups: `open`, `closed`, `milestone:<title>`
    /// or `none`.
    pub key: String,
    /// Its name as the view draws it: `Open`, a milestone's title, `No milestone`.
    pub title: String,
    /// A milestone's due day (`YYYY-MM-DD`): the earliest any repo gives a milestone of its
    /// title. `null` for a state, or a milestone with no due day.
    pub due: Option<String>,
    /// How many of its items are closed: for a milestone, as the forge counts them in each repo
    /// whose milestone list named it, and of the items purlis holds elsewhere; for a state, of
    /// the items purlis holds.
    pub closed: u32,
    /// How many items are in it, counted as `closed` is.
    pub total: u32,
    /// How many of the items purlis holds are in it, those past the model's cap included.
    pub held: u32,
    /// The repos a milestone's items purlis holds are in, as their keys begin
    /// (`github:github.com/acme/api`), in order: more than one where a title is shared across
    /// repos. Empty for a state, and for the items in no milestone.
    pub repos: Vec<String>,
    /// The keys of the model's rows in it, in the model's order.
    pub rows: Vec<String>,
}

/// **Each milestone's own counts, as the forge said**, by its repo's place and its title: how
/// many of its items are open and closed there ([`purlis_core::work::cache::Held::milestones`]).
pub(crate) type Counts<'a> = BTreeMap<(&'a Place, &'a str), (u64, u64)>;

/// A field the view can group by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    State,
    Milestone,
}

/// Where an item falls on a field: the group's key, its title and its due day.
struct Falls {
    key: String,
    title: String,
    due: Option<Date>,
}

impl Field {
    /// The group `item` falls in.
    fn of(self, item: &Cached) -> Falls {
        match self {
            Field::State => match item.state {
                State::Open => state_group("open", "Open"),
                State::Closed => state_group("closed", "Closed"),
            },
            Field::Milestone => match &item.milestone {
                Some(milestone) => Falls {
                    key: format!("milestone:{}", milestone.title),
                    title: milestone.title.clone(),
                    due: milestone.due,
                },
                None => Falls {
                    key: "none".to_owned(),
                    title: "No milestone".to_owned(),
                    due: None,
                },
            },
        }
    }

    /// The groups drawn even with no item in them: the board's two columns.
    fn always(self) -> Vec<Falls> {
        match self {
            Field::State => vec![state_group("open", "Open"), state_group("closed", "Closed")],
            Field::Milestone => Vec::new(),
        }
    }
}

fn state_group(key: &str, title: &str) -> Falls {
    Falls {
        key: key.to_owned(),
        title: title.to_owned(),
        due: None,
    }
}

/// The order of the groups on `field`: the board's Open then Closed; milestones with open items
/// before the finished ones, each the soonest due first, then those with no due day, by title,
/// and no milestone last.
fn order(field: Field, group: &WorkGroup, due: Option<Date>) -> (u8, Option<Date>, String) {
    match field {
        Field::State => (u8::from(group.key == "closed"), None, String::new()),
        Field::Milestone => {
            let finished = if group.closed >= group.total { 2 } else { 0 };
            match (group.key.as_str(), due) {
                ("none", _) => (4, None, String::new()),
                (_, Some(due)) => (finished, Some(due), group.title.clone()),
                (_, None) => (finished + 1, None, group.title.clone()),
            }
        }
    }
}

/// What a group holds of each repo, while its items are counted: open and closed.
type Held<'a> = BTreeMap<&'a Place, (u32, u32)>;

/// A group being counted: the group, its earliest due day and what it holds of each repo.
type Counting<'a> = (WorkGroup, Option<Date>, Held<'a>);

/// The group `falls` names in `groups`, made where it is not yet, its due day the earliest given.
fn open<'a, 'g>(
    groups: &'g mut BTreeMap<String, Counting<'a>>,
    falls: Falls,
) -> &'g mut Counting<'a> {
    let entry = groups.entry(falls.key.clone()).or_insert_with(|| {
        (
            WorkGroup {
                key: falls.key,
                title: falls.title,
                due: None,
                closed: 0,
                total: 0,
                held: 0,
                repos: Vec::new(),
                rows: Vec::new(),
            },
            None,
            Held::new(),
        )
    });
    entry.1 = match (entry.1, falls.due) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    entry
}

/// **`group`'s counts from what it holds of each repo**: a milestone's from the forge's `counts`
/// where its repo's list named it, and from what purlis holds elsewhere; a state's from what
/// purlis holds.
fn count(field: Field, group: &mut WorkGroup, held: &Held<'_>, counts: &Counts<'_>) {
    let milestone = field == Field::Milestone && group.key != "none";
    let (mut closed, mut total) = (0_u32, 0_u32);
    for (place, (open, closed_held)) in held {
        let (closed_here, total_here) = match counts.get(&(*place, group.title.as_str())) {
            Some((open, closed)) if milestone => {
                let closed = u32::try_from(*closed).unwrap_or(u32::MAX);
                let open = u32::try_from(*open).unwrap_or(u32::MAX);
                (closed, closed.saturating_add(open))
            }
            _ => (*closed_held, closed_held.saturating_add(*open)),
        };
        closed = closed.saturating_add(closed_here);
        total = total.saturating_add(total_here);
    }
    group.closed = closed;
    group.total = total;
    if milestone {
        group.repos = held.keys().map(|place| place.as_str().to_owned()).collect();
    }
}

/// **The groups of `items` on `field`** (each with its repo's place), in the model's order, each
/// with the keys of those of its items that are `rows` of the model.
pub(crate) fn group(
    field: Field,
    items: &[(&Place, &Cached)],
    counts: &Counts<'_>,
    rows: &BTreeSet<&str>,
) -> Vec<WorkGroup> {
    let mut groups: BTreeMap<String, Counting<'_>> = BTreeMap::new();
    for falls in field.always() {
        open(&mut groups, falls);
    }
    for (place, item) in items {
        let (group, _, held) = open(&mut groups, field.of(item));
        group.held = group.held.saturating_add(1);
        let here = held.entry(place).or_default();
        if item.state == State::Closed {
            here.1 = here.1.saturating_add(1);
        } else {
            here.0 = here.0.saturating_add(1);
        }
        if rows.contains(item.key.as_str()) {
            group.rows.push(item.key.as_str().to_owned());
        }
    }
    let mut groups: Vec<(WorkGroup, Option<Date>)> = groups
        .into_values()
        .map(|(mut group, due, held)| {
            count(field, &mut group, &held, counts);
            (group, due)
        })
        .collect();
    groups.sort_by_cached_key(|(group, due)| order(field, group, *due));
    groups
        .into_iter()
        .map(|(mut group, due)| {
            group.due = due.map(|day| day.to_string());
            group
        })
        .collect()
}

/// **Both groupings of `items`** (in the model's order, each with its repo's place), the
/// milestones counted with the forge's `counts`, with the keys of the model's `rows`.
pub(crate) fn groups(
    items: &[(&Place, &Cached)],
    counts: &Counts<'_>,
    rows: &BTreeSet<&str>,
) -> WorkGroups {
    WorkGroups {
        state: group(Field::State, items, counts, rows),
        milestone: group(Field::Milestone, items, counts, rows),
    }
}
