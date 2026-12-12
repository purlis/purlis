// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Group by one field** (W7, part of #737): the board (by state) and the milestones view (by
//! milestone) are one mechanism, [`group`], over the cached items the model is built from. The
//! view only draws the groups it is handed.
//!
//! - **A group's counts are of the items purlis holds of it**, the ones W6's cap left out of the
//!   rows included: a milestone's progress is its closed items over all of them, across both
//!   states. They are not the forge's whole milestone, only the items purlis holds.
//! - **A group's rows** are the keys of the model's rows that fall in it, in the model's order.
//! - Pure, like the model: the same items give the same groups, and nothing is written.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use purlis_core::work::State;
use purlis_core::work::cache::Cached;

/// **The groups of a workspace's items, by each field the view can group by.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct WorkGroups {
    /// The board: Open, then Closed, both always there.
    pub state: Vec<WorkGroup>,
    /// A group per milestone, the soonest due first and those with no due day after them, by
    /// title; then the items in no milestone, where there are any.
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
    /// How many of its items are closed, of the items purlis holds of it (not only those in
    /// `rows`).
    pub closed: u32,
    /// How many of the items purlis holds are in it, those past the model's cap included.
    pub total: u32,
    /// The keys of the model's rows in it, in the model's order.
    pub rows: Vec<String>,
}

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

/// The order of the groups on `field`: the board's Open then Closed; milestones the soonest due
/// first, then those with no due day, by title, and no milestone last.
fn order(field: Field, group: &WorkGroup, due: Option<Date>) -> (u8, Option<Date>, String) {
    match field {
        Field::State => (u8::from(group.key == "closed"), None, String::new()),
        Field::Milestone => match (group.key.as_str(), due) {
            ("none", _) => (2, None, String::new()),
            (_, Some(due)) => (0, Some(due), group.title.clone()),
            (_, None) => (1, None, group.title.clone()),
        },
    }
}

/// The group `falls` names in `groups`, made where it is not yet, its due day the earliest given.
fn open(groups: &mut BTreeMap<String, (WorkGroup, Option<Date>)>, falls: Falls) -> &mut WorkGroup {
    let entry = groups.entry(falls.key.clone()).or_insert_with(|| {
        (
            WorkGroup {
                key: falls.key,
                title: falls.title,
                due: None,
                closed: 0,
                total: 0,
                rows: Vec::new(),
            },
            None,
        )
    });
    entry.1 = match (entry.1, falls.due) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    &mut entry.0
}

/// **The groups of `items` on `field`**, in the model's order, each with the keys of those
/// of its items that are `rows` of the model.
pub(crate) fn group(field: Field, items: &[&Cached], rows: &BTreeSet<&str>) -> Vec<WorkGroup> {
    let mut groups: BTreeMap<String, (WorkGroup, Option<Date>)> = BTreeMap::new();
    for falls in field.always() {
        open(&mut groups, falls);
    }
    for item in items {
        let group = open(&mut groups, field.of(item));
        group.total = group.total.saturating_add(1);
        if item.state == State::Closed {
            group.closed = group.closed.saturating_add(1);
        }
        if rows.contains(item.key.as_str()) {
            group.rows.push(item.key.as_str().to_owned());
        }
    }
    let mut groups: Vec<(WorkGroup, Option<Date>)> = groups.into_values().collect();
    groups.sort_by_cached_key(|(group, due)| order(field, group, *due));
    groups
        .into_iter()
        .map(|(mut group, due)| {
            group.due = due.map(|day| day.to_string());
            group
        })
        .collect()
}

/// **Both groupings of `items`** (in the model's order), with the keys of the model's `rows`.
pub(crate) fn groups(items: &[&Cached], rows: &BTreeSet<&str>) -> WorkGroups {
    WorkGroups {
        state: group(Field::State, items, rows),
        milestone: group(Field::Milestone, items, rows),
    }
}
