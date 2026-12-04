// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A row's words, made in Rust** (M1, R-285, R-286; design §7.1, UI.3): its name, its second
//! line, its trail, its one act and its tip, built from the row's state and from
//! [`Limits`], so the window draws words and computes none (K7997 §5, D15.1).
//!
//! The #7997 prototype's row logic lives here: `secondLine` ([`second_line`]), `trailWords`
//! ([`trail_words`]), `stillHere` ([`still_here`]), `putAwayStays` ([`put_away_stays`]),
//! `removeStays` ([`remove_stays`]), `branchGoes` ([`branch_goes`]) and `branchWords`
//! ([`branch_words`]). `needsAction` and `needsCount` are M2's; `underPressure` is
//! `Disk.pressure` (D3).
//!
//! **Times** (E-7) take three forms and no other: a compact age ([`ago_said`]: "40m", "4d", the
//! units of the window's `inboxRules.ts` `agoSaid`), a day ([`day_said`]: "29 Nov", with the
//! year when it is not this year) and a local time of day ([`time_said`]: "14:20").
//!
//! **Text anyone could write** (a title, a check's name, a layer's) is said as one plain line,
//! cut at a word (D28.14), by `finished::held::one_line`, the one helper that rule has.

use std::sync::LazyLock;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use regex::Regex;

use super::{
    Act, Facts, FolderNeedsYou, FolderRow, FolderState, RowKind, RowOwner, RowWords, Size,
    WorkingKind, state,
};
use crate::counts::counted;
use crate::finished::held::one_line;
use crate::sweep::{Limits, Removal};

/// **The time words are said at**: now, and the zone the person is in.
#[derive(Debug, Clone)]
pub struct Now {
    pub at: Timestamp,
    pub zone: TimeZone,
}

impl Now {
    /// `at`, where this machine is.
    pub fn here(at: Timestamp) -> Self {
        Self {
            at,
            zone: TimeZone::system(),
        }
    }
}

/// What a settling row says, where the dry reading says it goes (UI.3, design §3.3).
const SETTLING: &str = "Merged. purlis removes the folder in a moment.";

/// **A row's words** (R-285; D4.13, D4.14, D11.1, C81, C82): what [`FolderRow::words`] holds.
/// A busy row carries no act, so its button cannot be pressed twice (R-284).
pub fn words(row: &FolderRow, limits: &Limits, now: &Now) -> RowWords {
    RowWords {
        name: name_of(row),
        short: held_by(row).map(held_short),
        second: second_line(row, limits, now),
        clamp: clamp(&row.state),
        trail: trail_words(row, limits, now),
        act: act(row),
        tip: tip(row),
    }
}

/// **Which Working sub-group a row is in** (R-285, UI.3, K7997 §4.7), from its facts: a running
/// task or a holding chat is a chat working (`holder`, the chat the sweep named); an Unfinished
/// row with an open request is waiting on a pull request; a gone row and every other Unfinished
/// cause is idle, dormant in the whole days left of [`Limits::dormant_after`] since
/// `untouched_since`. A time not known is the whole limit: nothing says it has been untouched.
/// Every other state is in no sub-group.
pub fn working_kind(
    facts: &Facts,
    untouched_since: Option<Timestamp>,
    limits: &Limits,
    now: Timestamp,
) -> Option<WorkingKind> {
    let idle = || {
        let left = left_until_dormant(untouched_since, limits, now)
            .unwrap_or_else(|| dormant_after(limits));
        let days = left.as_hours().max(0) / HOURS_A_DAY;
        WorkingKind::Idle {
            dormant_in_days: u32::try_from(days).unwrap_or(u32::MAX),
        }
    };
    match state(facts) {
        FolderState::Working => Some(WorkingKind::ChatWorking {
            holder: facts
                .reading
                .as_ref()
                .and_then(|reading| match &reading.finished {
                    Some(Removal::Held { by }) => Some(by.clone()),
                    _ => None,
                }),
        }),
        FolderState::Unfinished if facts.open_request => Some(WorkingKind::WaitingOnRequest),
        FolderState::Unfinished | FolderState::Gone => Some(idle()),
        FolderState::NotRead
        | FolderState::NeedsYou(_)
        | FolderState::Finished(_)
        | FolderState::Removing { .. }
        | FolderState::Dormant { .. } => None,
    }
}

const HOURS_A_DAY: i64 = 24;

fn dormant_after(limits: &Limits) -> SignedDuration {
    SignedDuration::try_from(limits.dormant_after).unwrap_or(SignedDuration::MAX)
}

/// How long until a folder untouched since `since` is dormant: `None` where that time is not
/// known.
fn left_until_dormant(
    since: Option<Timestamp>,
    limits: &Limits,
    now: Timestamp,
) -> Option<SignedDuration> {
    let since = since?;
    let untouched = now.duration_since(since);
    Some(dormant_after(limits).saturating_sub(untouched))
}

// ---------------------------------------------------------------------------------------------
// The name.

/// A ticket number that ends a title, as titles were cut from branches: "… file list 7998".
static TRAILING_TICKET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+\(?#?\d{3,5}\)?$").expect("a pattern"));
/// A branch's leading ticket and its id tail ("4972-…-t7dxtpke").
static BRANCH_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{3,5}-|-[a-z0-9]{8}$").expect("a pattern"));
/// A milestone's and a ticket's numbers at a branch's start ("m61-7988-…").
static LEADS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(m\d+-)?(\d{3,5}-)?").expect("a pattern"));
/// What parts a branch's words.
static PARTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_/]+").expect("a pattern"));
/// "isn t", as a branch spells "isn't".
static NOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"n t\b").expect("a pattern"));
/// Words that lead somewhere, which a name never ends on: "the listed", "a chat isn't a".
static LEADING_ON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\s+(a|an|the|of|on|to|and|or|in|for|with|is|isn't|as|at|by|from|into|listed))+$",
    )
    .expect("a pattern")
});
/// A branch cut from a title stops near here, often inside a word (`worktree::name`'s slug).
const CUT_FROM_A_TITLE_AT: usize = 44;

/// **A branch as words**, for a row with no title (D4.14, C81): no id tail, no leading ticket or
/// milestone, no hyphens, no word cut where its title was cut, and no word that leads somewhere
/// at its end; its first letter a capital.
pub fn branch_words(branch: &str) -> String {
    let slug = BRANCH_ID.replace_all(branch, "");
    let slug = LEADS.replace(&slug, "");
    let whole = if branch.chars().count() >= CUT_FROM_A_TITLE_AT {
        slug.rsplit_once('-').map_or(&*slug, |(kept, _)| kept)
    } else {
        &slug
    };
    let words = PARTS.replace_all(whole, " ");
    let words = NOT.replace_all(&words, "n't");
    let words = LEADING_ON.replace(words.trim(), "");
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `title` without the ticket number that ends it, where one does; a year ("… for 2026") is a
/// word of the title, not a ticket.
fn without_trailing_ticket(title: &str) -> String {
    let Some(found) = TRAILING_TICKET.find(title) else {
        return title.to_owned();
    };
    let digits: String = found
        .as_str()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    if YEAR.is_match(&digits) && !found.as_str().contains('#') {
        return title.to_owned();
    }
    title[..found.start()].to_owned()
}

/// A year a title may end on: 1900 to 2099.
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(19|20)\d\d$").expect("a pattern"));

/// **A row's name** (D4.13), as [`folder_name`] makes it.
fn name_of(row: &FolderRow) -> String {
    folder_name(
        row.title.as_deref(),
        row.branch.as_deref(),
        row.piece.as_deref(),
    )
}

/// **What a folder is called, in every place that names it** (D4.13, D28.37): its title, as one
/// plain line without a trailing ticket; else its branch as words; else, on no branch or one that
/// says nothing, its own name as words; else [`UNNAMED`], so a name is never drawn empty
/// (D28.30). A row's [`RowWords::name`] is this, and so is the name the Explorer's listing
/// carries for its narrowed head, so the window cleans no name of its own (#8804).
pub fn folder_name(title: Option<&str>, branch: Option<&str>, piece: Option<&str>) -> String {
    // A name whose words strip to nothing ("_") is said as it is; one made only of what draws
    // as nothing says nothing.
    let said = |name: &str| one_line(&branch_words(name)).or_else(|| one_line(name));
    title
        .and_then(one_line)
        .map(|title| without_trailing_ticket(&title))
        .filter(|title| !title.is_empty())
        .or_else(|| branch.and_then(said))
        .or_else(|| piece.and_then(said))
        .unwrap_or_else(|| UNNAMED.to_owned())
}

/// What a folder is called when neither its title, its branch nor its own name says anything.
pub const UNNAMED: &str = "Unnamed folder";

// ---------------------------------------------------------------------------------------------
// The second line, the clamp, the act.

/// The chat that holds a finished row, where one does.
fn held_by(row: &FolderRow) -> Option<&str> {
    match &row.state {
        FolderState::Finished(Removal::Held { by }) => Some(by),
        _ => None,
    }
}

/// The short form of a hold, used only in Stays (UI.4, C93).
fn held_short(by: &str) -> String {
    format!("Held by “{by}”")
}

/// **A row's second line** (D11.1, UI.3; R-297's later part), only where it adds something to
/// the row's name and is never a lone number: a Needs-you row's reason, a held finished row's
/// hold, a settling row's moment, a chat that is not the folder's own working in it; else the
/// first of its reasons' window words that adds. A waiting, dormant, removing or not-read row
/// has none, nor a finished one that is due or proposed (the standing notice says it once).
pub fn second_line(row: &FolderRow, _limits: &Limits, now: &Now) -> Option<String> {
    let first_reason = || {
        row.reasons
            .iter()
            .map(|reason| reason.in_window.clone())
            .find(|said| adds(said, &name_of(row)))
    };
    let said = match &row.state {
        FolderState::NotRead | FolderState::Removing { .. } | FolderState::Dormant { .. } => None,
        FolderState::NeedsYou(needs) => needs.first().map(|one| needs_said(one, now.at)),
        FolderState::Finished(Removal::Held { by }) => Some(format!(
            "“{by}” holds it. Close that chat, or mark the branch done."
        )),
        FolderState::Finished(_) if row.settling.is_some() => Some(SETTLING.to_owned()),
        FolderState::Finished(Removal::Due | Removal::Proposed(_)) => None,
        FolderState::Working => match &row.working {
            Some(WorkingKind::ChatWorking {
                holder: Some(holder),
            }) if !its_own(row, holder) => Some(format!("“{holder}” is working in it")),
            _ => None,
        },
        _ if row.working == Some(WorkingKind::WaitingOnRequest) => None,
        FolderState::Unfinished | FolderState::Gone | FolderState::Finished(_) => first_reason(),
    };
    said.filter(|said| adds(said, &name_of(row)))
}

/// Whether the chat `holder` is the row's own: the chat or task it was cut for.
fn its_own(row: &FolderRow, holder: &str) -> bool {
    let owner = match &row.owner {
        Some(RowOwner::Chat(title) | RowOwner::Task(title)) => Some(title.as_str()),
        _ => None,
    };
    // The holder was said as one plain line where the sweep named it, so each is said so too.
    let said = |text: Option<&str>| text.and_then(one_line);
    let holder = Some(holder.to_owned());
    said(owner) == holder || said(row.title.as_deref()) == holder
}

/// Whether `said` adds something to a row named `name`: it has a word, and is not the name.
fn adds(said: &str, name: &str) -> bool {
    let bare = |text: &str| text.trim().trim_end_matches('.').to_lowercase();
    said.chars().any(char::is_alphabetic) && bare(said) != bare(name)
}

/// **A Needs-you reason, in the row's words** (UI.3): its first fact's, in urgency order.
fn needs_said(one: &FolderNeedsYou, now: Timestamp) -> String {
    match one {
        FolderNeedsYou::Conflict { request } => {
            format!("#{request} conflicts with main. Resolve it, or ask its chat to.")
        }
        FolderNeedsYou::CheckFailed { request, check, at } => {
            let check = one_line(check).unwrap_or_else(|| "a check".to_owned());
            let when = match ago_said(now.duration_since(*at)).as_str() {
                NOW => "just now".to_owned(),
                age => format!("{age} ago"),
            };
            format!("#{request}: “{check}” failed {when}.")
        }
        FolderNeedsYou::BehindDirty { behind, changed } => format!(
            "{}, {behind} behind main, and no chat in it to finish them.",
            counted(*changed, "uncommitted file", "uncommitted files")
        ),
        // The copy row's fixed sentence (design UI.3): the layer is never said in it.
        FolderNeedsYou::Unwired { .. } => {
            "This folder lacks the project's ask rules, so chats here run without them.".to_owned()
        }
        FolderNeedsYou::MergeWaiting { request } => {
            format!("#{request} passed every check. Merging waits for you.")
        }
    }
}

/// **The clamp** (C82): 2 lines for Needs you and a failed or held finished row, else 1.
fn clamp(state: &FolderState) -> u8 {
    match state {
        FolderState::NeedsYou(_)
        | FolderState::Finished(Removal::Failed(_) | Removal::Held { .. }) => 2,
        _ => 1,
    }
}

/// **A Needs-you row's one act** (K7997 §4.10): the catalogue offer for its first fact, by the
/// verb design §7.1's act table names and the row's id. A busy row has none (R-284).
fn act(row: &FolderRow) -> Option<Act> {
    if row.busy.is_some() {
        return None;
    }
    let FolderState::NeedsYou(needs) = &row.state else {
        return None;
    };
    Some(Act::Offer(NeedsAct::of(needs.first()?).offer(&row.id)))
}

/// **The act a Needs-you fact offers** (design §7.1's act table): the one list of their verbs,
/// which M2 registers its catalogue entries from, never from copies of the strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsAct {
    Resolve,
    OpenCheck,
    StartChat,
    WireAgain,
    MergeWorktree,
    /// "Land the change…", in Merge's place on a branch of a `purlis change` (M2, R-611): never
    /// a fact's own act, set by [`super::needs::in_change`].
    LandChange,
}

impl NeedsAct {
    /// Every act: one per [`FolderNeedsYou`] kind, in their order, then the change's landing
    /// that replaces Merge.
    pub const ALL: [NeedsAct; 6] = [
        NeedsAct::Resolve,
        NeedsAct::OpenCheck,
        NeedsAct::StartChat,
        NeedsAct::WireAgain,
        NeedsAct::MergeWorktree,
        NeedsAct::LandChange,
    ];

    /// The act `need` offers.
    pub fn of(need: &FolderNeedsYou) -> Self {
        match need {
            FolderNeedsYou::Conflict { .. } => NeedsAct::Resolve,
            FolderNeedsYou::CheckFailed { .. } => NeedsAct::OpenCheck,
            FolderNeedsYou::BehindDirty { .. } => NeedsAct::StartChat,
            FolderNeedsYou::Unwired { .. } => NeedsAct::WireAgain,
            FolderNeedsYou::MergeWaiting { .. } => NeedsAct::MergeWorktree,
        }
    }

    /// Its verb, as the catalogue names the offer.
    pub fn verb(self) -> &'static str {
        match self {
            NeedsAct::Resolve => "resolve",
            NeedsAct::OpenCheck => "openCheck",
            NeedsAct::StartChat => "startChat",
            NeedsAct::WireAgain => "wireAgain",
            NeedsAct::MergeWorktree => "mergeWorktree",
            NeedsAct::LandChange => "landChange",
        }
    }

    /// The offer's id for the row `row_id`: `<verb>:<row id>`.
    pub fn offer(self, row_id: &str) -> String {
        format!("{}:{row_id}", self.verb())
    }
}

// ---------------------------------------------------------------------------------------------
// The trail and the tip.

/// **What a one-line row says at its end** (K7997 §4.8): "3 behind" for a row waiting on a pull
/// request or a dormant one, "dormant in 4d" for an idle one ([`Limits::dormant_after`] from
/// when it was last touched), "no folder" for a dormant branch with none. A busy, removing or
/// not-read row says none.
pub fn trail_words(row: &FolderRow, limits: &Limits, now: &Now) -> Option<String> {
    if row.busy.is_some()
        || matches!(
            row.state,
            FolderState::Removing { .. } | FolderState::NotRead
        )
    {
        return None;
    }
    let behind = || {
        row.behind
            .filter(|behind| *behind > 0)
            .map(|behind| format!("{behind} behind"))
    };
    match (&row.state, &row.working) {
        (FolderState::Dormant { has_folder: false }, _) => Some("no folder".to_owned()),
        (FolderState::Dormant { has_folder: true }, _)
        | (_, Some(WorkingKind::WaitingOnRequest)) => behind(),
        (_, Some(WorkingKind::Idle { .. })) => {
            let left = left_until_dormant(row.untouched_since, limits, now.at)?;
            let said = ago_said(left);
            (said != NOW).then(|| format!("dormant in {said}"))
        }
        _ => None,
    }
}

/// **What the row does not show** (K7997 §4.20): ↑↓ on its base, uncommitted, its build share
/// and its branch, each only where it says something.
fn tip(row: &FolderRow) -> Vec<String> {
    let mut tip = Vec::new();
    if let (Some(ahead), Some(behind)) = (row.ahead, row.behind) {
        tip.push(format!("↑{ahead} ↓{behind} on its base"));
    }
    if let Some(changed) = row.changed.filter(|changed| *changed > 0) {
        tip.push(format!("{changed} uncommitted"));
    }
    if let Size::Known { build_outputs, .. } = row.size
        && build_outputs > 0.0
    {
        tip.push(format!("{} of it build outputs", gb_said(build_outputs)));
    }
    if let Some(branch) = row.branch.as_deref().and_then(one_line) {
        tip.push(branch);
    }
    tip
}

// ---------------------------------------------------------------------------------------------
// Stays, and the branch's fate.

/// **Why a finished folder is still here** (the prototype's `stillHere`): being removed, held,
/// or restored by the person; else nothing to say.
pub fn still_here(row: &FolderRow) -> Option<String> {
    match &row.state {
        FolderState::Removing { .. } => Some(BEING_REMOVED.to_owned()),
        FolderState::Finished(Removal::Held { by }) => Some(held_short(by)),
        FolderState::Finished(
            Removal::NotWorkedIn { restored: true } | Removal::Young { restored: true, .. },
        ) => Some(RESTORED_BY_YOU.to_owned()),
        _ => None,
    }
}

const BEING_REMOVED: &str = "Being removed";
const RESTORED_BY_YOU: &str = "Restored by you";

/// **Why a folder stays out of Put away** (D2.6), in Stays' words: every guard the sweep keeps.
/// `None` where it may go.
pub fn put_away_stays(row: &FolderRow) -> Option<String> {
    if matches!(row.state, FolderState::Removing { .. }) {
        return Some(BEING_REMOVED.to_owned());
    }
    if matches!(row.state, FolderState::Working)
        || matches!(row.working, Some(WorkingKind::ChatWorking { .. }))
    {
        return Some("A chat is working in it".to_owned());
    }
    if let Some(by) = held_by(row) {
        return Some(held_short(by));
    }
    if let Some(changed) = row.changed.filter(|changed| *changed > 0) {
        return Some(counted(changed, "uncommitted file", "uncommitted files"));
    }
    match row.request {
        Some(request) if request.open && !matches!(row.state, FolderState::Finished(_)) => {
            Some(format!("#{} is open", request.number))
        }
        _ => None,
    }
}

/// **Why a folder stays out of Remove** (UI.4), in Stays' words: only a finished folder nobody
/// holds goes, and a restored one only where the person `chosen` it. A set-aside one is Finish
/// removing's alone (design §2.3). `None` where it goes.
pub fn remove_stays(row: &FolderRow, chosen: bool) -> Option<String> {
    let FolderState::Finished(removal) = &row.state else {
        return Some(
            match row.state {
                FolderState::Removing { .. } => BEING_REMOVED,
                _ => "Not finished",
            }
            .to_owned(),
        );
    };
    match removal {
        Removal::Held { by } => Some(held_short(by)),
        Removal::SetAside { .. } => Some("Set aside".to_owned()),
        Removal::NotWorkedIn { restored: true } | Removal::Young { restored: true, .. }
            if !chosen =>
        {
            Some(RESTORED_BY_YOU.to_owned())
        }
        _ => None,
    }
}

/// **Whether a removed folder's branch goes with it** (UI.3, D18.1): a finished folder's branch
/// has reached its base, so Remove deletes it (`DeleteReached`); any other is kept.
pub fn branch_goes(row: &FolderRow) -> bool {
    matches!(row.state, FolderState::Finished(_))
        && row.kind == RowKind::Branch
        && row.branch.is_some()
}

// ---------------------------------------------------------------------------------------------
// Times and sizes.

/// What [`ago_said`] says of less than a minute.
const NOW: &str = "now";

/// **A compact age** (E-7): the largest unit alone, rounded down, as `inboxRules.ts`'s
/// `agoSaid` writes it: "now" under a minute, then "5m", "2h", "3d".
pub fn ago_said(span: SignedDuration) -> String {
    let minutes = span.as_mins();
    if minutes < 1 {
        return NOW.to_owned();
    }
    let hours = span.as_hours();
    if hours < 1 {
        return format!("{minutes}m");
    }
    if hours < HOURS_A_DAY {
        return format!("{hours}h");
    }
    format!("{}d", hours / HOURS_A_DAY)
}

/// **A day, where this machine is** (E-7): [`day_said_in`] in the system's zone.
pub fn day_said(at: Timestamp, now: Timestamp) -> String {
    day_said_in(at, now, &TimeZone::system())
}

/// The months as `ages.ts`'s `daySaid` (en-GB) shortens them.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec",
];

/// **A day, in `zone`** (E-7): "29 Nov" within the year it is now there, and "28 Oct 2025"
/// otherwise, as `ages.ts`'s `daySaid` writes a day. Every case is in
/// `tests/fixtures/day_said.cases.json`, which the window's helper reads too (U6).
pub fn day_said_in(at: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let day = at.to_zoned(zone.clone());
    let month = MONTHS
        .get(usize::try_from(day.month()).unwrap_or(0).saturating_sub(1))
        .copied()
        .unwrap_or_default();
    if day.year() == now.to_zoned(zone.clone()).year() {
        format!("{} {month}", day.day())
    } else {
        format!("{} {month} {}", day.day(), day.year())
    }
}

/// **A time of day, in `zone`** (E-7): local `HH:MM`, as in "limited until 14:20".
pub fn time_said(at: Timestamp, zone: &TimeZone) -> String {
    at.to_zoned(zone.clone()).strftime("%H:%M").to_string()
}

const BYTES_A_GB: f64 = 1e9;
const MB_A_GB: f64 = 1e3;
/// Under this many GB a figure keeps one decimal.
const ONE_DECIMAL_UNDER: f64 = 10.0;

/// **A size** (R-454, UI.9's `gbSaid`), in GB as `du` counts them: zero is "0 GB", never
/// nothing; under a GB in MB, never "0 MB"; one decimal under 10 GB.
pub fn gb_said(bytes: f64) -> String {
    let gb = bytes / BYTES_A_GB;
    // Nothing, or no number at all, is zero.
    if gb.is_nan() || gb <= 0.0 {
        return "0 GB".to_owned();
    }
    if gb < 1.0 {
        return format!("{} MB", (gb * MB_A_GB).round().max(1.0));
    }
    if gb < ONE_DECIMAL_UNDER {
        return format!("{gb:.1} GB");
    }
    format!("{} GB", gb.round())
}

#[cfg(test)]
mod tests;
