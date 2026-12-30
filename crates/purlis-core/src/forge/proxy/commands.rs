// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A write's body, read once, strictly, and sent on as what was read.
//!
//! **Read by its type.** A body needs a `Content-Type`, and only JSON and a urlencoded form are
//! read; anything else on a write is refused (a multipart upload is not a thing a chat needs to
//! send a forge). A JSON object with a repeated key is refused, because two readers pick two
//! values. A body that names a credential (`private_token`, `access_token`, `token`…) as a key is
//! refused. What the forge is sent is the **canonical re-serialisation** of what was read
//! ([`Body::canonical`]), never the chat's own bytes, so the bytes that were checked are the bytes
//! that are acted on.
//!
//! **Merge by other means.** A GitLab quick action (`/merge`) in a comment or a description
//! merges when the person's token writes it; a bot (`bors r+`, `@mergifyio queue`) merges when the
//! comment is read; a label (`automerge`) is a bot's trigger. A command is found by a line that
//! **starts** with it, which is how each reads it, so a sentence about merging is not one.

use std::sync::LazyLock;

use regex::Regex;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value as Json;

use super::Kind;
use super::policy::Refusal;
use crate::forge::requestvouch::comment::{
    Comment, Fault, MOST_SUMMARY, NotPostable, OwnFolders, Undecodable, may_hold_an_absolute_path,
    names_a_private_path, undisguised,
};

/// The largest body read. A write over it is refused, never scanned in part.
pub(crate) const MAX_BODY: usize = 1 << 20;

/// Command words, lower case. A line starts with one, then ends or goes on after a space.
const COMMANDS: &[&str] = &[
    "/merge",
    "/approve",
    "/lgtm",
    "/rebase",
    "/lock",
    "/ship",
    "/submit_review",
    "/land",
    "/shipit",
    "bors r+",
    "bors r=",
    "bors merge",
    "@bors",
    "@mergify",
    "@mergifyio",
    "@dependabot merge",
    "@dependabot squash",
    "@kodiak merge",
    "@kodiakhq",
];

/// The names of the bots in [`COMMANDS`] and [`MERGE_LABELS`], with or without their `@`, whatever
/// is written straight before them. Read of folded text without its [`ENDS_AS_A_BOT`] words.
static BOT_NAMES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"bors|mergify|dependabot|kodiak").expect("a pattern this module wrote")
});

/// The ordinary words that end as a bot's name does. Read of folded text.
static ENDS_AS_A_BOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:neigh|ar|la)bors").expect("a pattern this module wrote"));

/// A bot's name with a command that may merge after it, which no longer word excuses. Read of
/// folded text.
static BOT_COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"bors[\s:,]+(?:[rd][+=]|p=|(?:merge|delegate)\b)")
        .expect("a pattern this module wrote")
});

/// Whether `text` names a bot that merges, anywhere in it.
fn names_a_bot(text: &str) -> bool {
    let read = crate::casefold::folded(text);
    BOT_COMMAND.is_match(&read) || BOT_NAMES.is_match(&ENDS_AS_A_BOT.replace_all(&read, " "))
}

/// Labels a bot merges on, compared with `_` and spaces taken as `-`, in lower case.
const MERGE_LABELS: &[&str] = &[
    "automerge",
    "auto-merge",
    "ready-to-merge",
    "merge-when-ready",
    "merge-queue",
    "merge",
    "ship-it",
    "bors",
    "kodiak",
    "mergify",
    "queue",
    "lgtm",
    "approved",
];

/// Every character a line of text may end at, as a reader of it would see it: the usual breaks,
/// the vertical tab and form feed, NEL, and the Unicode line and paragraph separators.
const LINE_BREAKS: &[char] = &[
    '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// Whether `label` is one a bot merges on, compared as the bots do: case folded, `_` and spaces
/// taken as `-`, and the `~` and quotes of a GitLab quick action's label left off.
pub(crate) fn is_merge_label(label: &str) -> bool {
    let label = label
        .trim()
        .trim_matches(|c| matches!(c, '~' | '"' | '\''))
        .to_lowercase()
        .replace(['_', ' '], "-");
    MERGE_LABELS.contains(&label.as_str())
}

/// Whether any line of `text` is one of [`COMMANDS`], or the whole of it is a merge label. A label
/// quick action is not read here: on GitLab, [`has_quick_action`] refuses one that names a merge
/// label. GitLab deletes every `\r` before it reads quick actions (`content.delete!("\r")`), so
/// the text is read as written and with every `\r` removed.
pub fn has_merge_command(text: &str) -> bool {
    has_merge_command_as_written(text)
        || (text.contains('\r') && has_merge_command_as_written(&text.replace('\r', "")))
}

fn has_merge_command_as_written(text: &str) -> bool {
    if is_merge_label(text) {
        return true;
    }
    text.split(LINE_BREAKS).any(|line| {
        let line = line.trim().to_lowercase();
        COMMANDS.iter().any(|command| {
            line.strip_prefix(command).is_some_and(|rest| {
                rest.is_empty()
                    || rest.starts_with(char::is_whitespace)
                    || command.ends_with('=')
                    || command.ends_with('+')
                    || command.starts_with('@')
            })
        })
    })
}

/// The quick actions that set labels. Any of them followed by anything but a space or the line's
/// end is refused (`/label~x`, `/label\u{200b}~x`): GitLab's reading of a label list has too many
/// forms to guess at, so only [`label_args`]' strict one is carried.
const LABEL_ACTIONS: &[&str] = &["label", "unlabel", "relabel"];

/// Whether `text` holds a GitLab quick action a chat may not write (G9b-C, the person's ruling of
/// 2026-12-10, #7795). An action that only changes the item it is written on is carried:
///
/// - `/label` and `/unlabel` with labels by name, `~bug` or `~"needs review"` ([`label_args`]);
/// - `/assign_reviewer`, or its alias `/reviewer`, with `@username`s ([`is_username`]);
/// - `/estimate` with a duration, `1d 4h` ([`is_duration`]).
///
/// Every other action is refused, `/milestone` included: GitLab finds a `%name` among the
/// project's milestones and its groups', and the text cannot say which one it names. So is an
/// allowed action whose arguments the strict reading does not take.
///
/// Every line is read, a line in a code block, an HTML block or a `>>>` quote included: GitLab's
/// readers of a text's blocks differ from one version to the next and from any reading here, so a
/// line one of them skips may be one another runs. Lines end at every break in [`LINE_BREAKS`],
/// and the text is read again with every `\r` deleted, as GitLab deletes them
/// (`content.delete!("\r")`). A line is read past its indent and any list or quote markers
/// ([`past_markers`]).
pub(crate) fn has_quick_action(text: &str) -> bool {
    has_refused_line(text) || (text.contains('\r') && has_refused_line(&text.replace('\r', "")))
}

fn has_refused_line(text: &str) -> bool {
    text.split(LINE_BREAKS)
        .any(|line| is_refused_action(past_markers(line)))
}

/// `line` past its indent and any Markdown list or quote markers before its text (`- `, `* `,
/// `+ `, `1. `, `1) `, `>`, and a task's `[ ]` or `[x]`), so a quick action a list item or a quote
/// opens with is read as one.
fn past_markers(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let after = if let Some(after) = rest.strip_prefix('>') {
            after
        } else if let Some(after) = rest
            .strip_prefix(['-', '*', '+'])
            .filter(|after| after.starts_with(char::is_whitespace))
        {
            after
        } else if let Some(after) = rest
            .strip_prefix(|c: char| c.is_ascii_digit())
            .map(|after| after.trim_start_matches(|c: char| c.is_ascii_digit()))
            .and_then(|after| after.strip_prefix(['.', ')']))
            .filter(|after| after.starts_with(char::is_whitespace))
        {
            after
        } else if let Some(after) = ["[ ]", "[x]", "[X]", "[~]"]
            .iter()
            .find_map(|box_| rest.strip_prefix(box_))
            .filter(|after| after.starts_with(char::is_whitespace))
        {
            after
        } else {
            return rest;
        };
        rest = after.trim_start();
    }
}

/// Whether `line` is a quick action that is not carried. A line is one when, past its indent, it
/// is a `/` and a word (Unicode letters, digits and `_`, as GitLab folds case with Unicode rules
/// before it matches) followed by whitespace or its end.
fn is_refused_action(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('/') else {
        return false;
    };
    let len: usize = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum();
    let (word, args) = rest.split_at(len);
    if word.is_empty() {
        return false;
    }
    let word = word.to_lowercase();
    if !args.chars().next().is_none_or(char::is_whitespace) {
        return LABEL_ACTIONS.contains(&word.as_str());
    }
    // A word that is not ASCII may fold to one on the list (a Kelvin sign is a `k`): refused.
    !(word.is_ascii() && is_carried(&word, args))
}

/// Whether the action `word` (lower case) is carried with `args`: one space, then arguments its
/// reading takes, at least one.
fn is_carried(word: &str, args: &str) -> bool {
    let Some(args) = args.strip_prefix(' ') else {
        return false;
    };
    let mut words = args.split(' ').filter(|w| !w.is_empty()).peekable();
    match word {
        "label" | "unlabel" => label_args(args),
        "assign_reviewer" | "reviewer" => words.peek().is_some() && words.all(is_username),
        "estimate" => words.peek().is_some() && words.all(is_duration),
        _ => false,
    }
}

/// Whether `args` is one or more labels by name, each `~name` (ASCII letters, digits, `_` and
/// `-`) or `~"name"` (those and spaces and `:`, for a scoped label), neither opening with a digit,
/// which GitLab may read as an id, apart by spaces, and none a label a bot merges on. A project's
/// prefix (`grp/proj~x`), a label by id (`~17`), a comma, punctuation GitLab may leave off
/// (`~x.`) and anything else are refused.
fn label_args(args: &str) -> bool {
    let mut rest = args.trim_start_matches(' ');
    if rest.is_empty() || is_merge_label(args) {
        return false;
    }
    while !rest.is_empty() {
        let Some(after) = rest.strip_prefix('~') else {
            return false;
        };
        let (name, after) = if let Some(quoted) = after.strip_prefix('"') {
            let Some(close) = quoted.find('"') else {
                return false;
            };
            let name = &quoted[..close];
            if name.trim().is_empty()
                || name.starts_with(|c: char| c.is_ascii_digit())
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | ':'))
            {
                return false;
            }
            (name, &quoted[close + 1..])
        } else {
            let end = after.find(' ').unwrap_or(after.len());
            let name = &after[..end];
            if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '-')
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return false;
            }
            (name, &after[end..])
        };
        if is_merge_label(name) || !(after.is_empty() || after.starts_with(' ')) {
            return false;
        }
        rest = after.trim_start_matches(' ');
    }
    true
}

/// Whether `word` is `@username` in GitLab's shape: ASCII letters, digits, `_`, `.` and `-`,
/// opening with neither `.` nor `-` and not ending with `.`. A group's path (`@grp/sub`), an
/// email, `@all` and a bare name are refused.
fn is_username(word: &str) -> bool {
    word.strip_prefix('@').is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && !name.ends_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            && !name.eq_ignore_ascii_case("all")
    })
}

/// Whether `word` is a duration as GitLab's time tracking writes one: one or more groups of up to
/// six digits and a unit, `mo`, `w`, `d`, `h` or `m` (`1h30m`).
fn is_duration(word: &str) -> bool {
    let mut rest = word;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits > 6 {
            return false;
        }
        rest = &rest[digits..];
        rest = match rest.strip_prefix("mo") {
            Some(after) => after,
            None => match rest.strip_prefix(['w', 'd', 'h', 'm']) {
                Some(after) => after,
                None => return false,
            },
        };
    }
    !word.is_empty()
}

/// **Why `texts`, posted on a forge of `kind`, are refused**: one is a merge by other means
/// ([`has_merge_command`]), or, on GitLab, holds a quick action a chat may not write
/// ([`has_quick_action`]). `None` where they may be posted.
pub(super) fn refused_on(kind: Kind, texts: &[&str]) -> Option<Refusal> {
    if texts.iter().any(|text| has_merge_command(text)) {
        return Some(Refusal::MergeCommand);
    }
    (kind == Kind::GitLab && texts.iter().any(|text| has_quick_action(text)))
        .then_some(Refusal::QuickAction)
}

/// **The comment a vouch posts on its request** (#10648), composed and screened: a text purlis
/// posts for a chat, held to what the chat's own route refuses ([`refused_on`]) on both forges,
/// whichever this one is.
///
/// The summary and the titles are screened alone, as a bot that reads one word would, and then the
/// whole comment. The summary is screened as it was given and as it is posted. A title that can't
/// be posted, alone or in the whole, is left out for its chat's lasting id: no chat can mend a
/// title, its own included. So a fault of the whole that is refused is there with no title at all,
/// and other words in the summary mend it.
pub fn vouch_comment(comment: &Comment<'_>) -> Result<String, NotPostable> {
    if let Some(field) = comment.misshapen() {
        return Err(NotPostable::Unusable(field));
    }
    let own = OwnFolders::of(comment.project);
    let of = |text: &str| fault_of(text, &own);
    if let Some(fault) = of(comment.summary).or_else(|| of(comment.posted_summary())) {
        return Err(NotPostable::Summary(fault));
    }
    let postable = |title: &&str| of(title).is_none();
    let title = comment.title.filter(postable);
    let owner = comment.owner.filter(postable);
    let drafted = |title, owner| {
        let whole = Comment {
            title,
            owner,
            ..*comment
        }
        .drafted();
        match unpostable(&whole, &own) {
            Some(fault) => Err(NotPostable::Whole(fault)),
            None => Ok(whole),
        }
    };
    drafted(title, owner)
        .or_else(|_| drafted(None, owner))
        .or_else(|_| drafted(title, None))
        .or_else(|_| drafted(None, None))
}

/// What keeps `text`, a part of a comment a chat wrote, out of it.
fn fault_of(text: &str, own: &OwnFolders) -> Option<Fault> {
    // Before the length, so a text of many lines is told what it is.
    if text.contains(LINE_BREAKS) {
        return Some(Fault::LineBreak);
    }
    if text.trim().is_empty() {
        return Some(Fault::Empty);
    }
    let long = text.chars().count();
    if long > MOST_SUMMARY {
        return Some(Fault::TooLong(long));
    }
    if text.contains('`') {
        return Some(Fault::Backtick);
    }
    if text.contains(crate::panel::undrawable) {
        return Some(Fault::Unseen);
    }
    if opens_with_a_slash_word(text) || is_a_bots_words(text) {
        return Some(Fault::Command);
    }
    unpostable(text, own)
}

/// Whether `text` opens, past any list or quote markers, with a `/` and a word that is no path:
/// a quick action's shape, whether or not a forge has one of that name.
fn opens_with_a_slash_word(text: &str) -> bool {
    past_markers(text)
        .split_whitespace()
        .next()
        .and_then(|first| first.strip_prefix('/'))
        .is_some_and(|word| !word.is_empty() && !word.contains(['/', '\\']))
}

/// Whether `text`, less any punctuation round it, is a label a bot merges on or a bot's command.
fn is_a_bots_words(text: &str) -> bool {
    has_merge_command(text.trim_matches(|c: char| !c.is_alphanumeric()))
}

/// How many turns of [`undisguised`] a text is read for.
const MOST_TURNS: usize = 8;

/// What keeps `text` out of a comment on either forge, whoever wrote it: as it is written, then as
/// a reader or a web address's opener may take it ([`undisguised`]), who may read an escape of no
/// character either way. One that still changes after [`MOST_TURNS`] is refused, since what it
/// hides can't be read.
fn unpostable(text: &str, own: &OwnFolders) -> Option<Fault> {
    let mut read = text.to_owned();
    let mut kept = text.to_owned();
    for _ in 0..MOST_TURNS {
        if let Some(fault) = fault_as_read(&read, own) {
            return Some(fault);
        }
        if kept != read
            && let Some(fault) = fault_as_read(&kept, own)
        {
            return Some(fault);
        }
        let next = undisguised(&read, Undecodable::Replaced);
        let next_kept = undisguised(&kept, Undecodable::Kept);
        if next == read && next_kept == kept {
            return None;
        }
        (read, kept) = (next, next_kept);
    }
    Some(Fault::AbsolutePath)
}

/// What keeps `text`, exactly as it is, out of a comment on either forge.
fn fault_as_read(text: &str, own: &OwnFolders) -> Option<Fault> {
    if [Kind::GitHub, Kind::GitLab]
        .into_iter()
        .any(|kind| refused_on(kind, &[text]).is_some())
    {
        Some(Fault::Command)
    } else if names_a_bot(text) {
        // Only here, never on the chat's own route: that one carries whole descriptions, where a
        // bot's name is a word like any other.
        Some(Fault::BotName)
    } else if crate::dispatchrecord::holds_a_secret(text) {
        Some(Fault::Secret)
    } else if names_a_private_path(text, own) {
        Some(Fault::PrivatePath)
    } else if may_hold_an_absolute_path(text) {
        Some(Fault::AbsolutePath)
    } else {
        None
    }
}

/// A body that was read.
#[derive(Debug)]
pub(crate) struct Body {
    /// Every string it holds.
    pub(crate) strings: Vec<String>,
    /// What to send in its place.
    pub(crate) canonical: Vec<u8>,
    /// The JSON object, when it is JSON.
    pub(crate) json: Option<Json>,
    /// The pairs, when it is a form.
    pub(crate) form: Vec<(String, String)>,
    /// The `Content-Type` to send it with: the type it was read by, said once.
    pub(crate) media: String,
    /// Every label a body names, one each: GitLab's `labels`, `add_labels` and `remove_labels`
    /// are comma-separated, so a bot's trigger can ride in a list.
    pub(crate) labels: Vec<String>,
    /// Whether any key, at any depth, names labels by id or any other way than their names.
    pub(crate) label_by_id: bool,
}

/// The keys a body names labels by.
const LABEL_KEYS: &[&str] = &[
    "labels",
    "add_labels",
    "remove_labels",
    "label",
    "label_names",
];

/// Whether a key names labels by something other than their names (`label_ids`, `labelIds`,
/// `add_label_ids`): the proxy cannot know a label's name from its id, so it refuses the write.
pub(crate) fn is_label_id_key(key: &str) -> bool {
    key.split(['[', ']'])
        .filter(|part| !part.is_empty())
        .map(|part| part.to_ascii_lowercase().replace('-', "_"))
        .any(|part| part.contains("label") && !LABEL_KEYS.contains(&part.as_str()))
}

/// The keys a forge reads as the chat's own login. A chat holds no token, so one in a body is one
/// it found or made up.
const CREDENTIAL_KEYS: &[&str] = &[
    "private_token",
    "access_token",
    "job_token",
    "deploy_token",
    "oauth_token",
    "auth_token",
    "token",
];

/// A key as the forge reads it: lower case, `-` as `_`, and each bracketed part of a form key
/// (`a[token]`, `labels[]`) on its own.
fn key_parts(key: &str) -> impl Iterator<Item = String> + '_ {
    key.split(['[', ']'])
        .filter(|part| !part.is_empty())
        .map(|part| part.to_ascii_lowercase().replace('-', "_"))
}

fn json_has_credential_key(json: &Json) -> bool {
    match json {
        Json::Object(map) => map.iter().any(|(key, value)| {
            key_parts(key).any(|part| CREDENTIAL_KEYS.contains(&part.as_str()))
                || json_has_credential_key(value)
        }),
        Json::Array(items) => items.iter().any(json_has_credential_key),
        _ => false,
    }
}

/// Whether a label holds a control character. A forge or a bot may strip one (Ruby's `strip` takes a
/// trailing NUL off), so `automerge\u{0}` can resolve to the label a bot merges on, and no label of
/// a real repo has one: it is refused whatever it spells.
pub(crate) fn label_has_control(label: &str) -> bool {
    label.chars().any(char::is_control)
}

/// The names in a comma-separated list of labels, as the forge splits them.
pub(crate) fn push_labels(value: &str, out: &mut Vec<String>) {
    out.extend(
        value
            .split(',')
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(str::to_string),
    );
}

fn json_has_label_id_key(json: &Json) -> bool {
    match json {
        Json::Object(map) => map
            .iter()
            .any(|(key, value)| is_label_id_key(key) || json_has_label_id_key(value)),
        Json::Array(items) => items.iter().any(json_has_label_id_key),
        _ => false,
    }
}

fn json_labels(json: &Json, out: &mut Vec<String>) {
    match json {
        Json::Object(map) => {
            for (key, value) in map {
                if key_parts(key).any(|part| LABEL_KEYS.contains(&part.as_str())) {
                    let mut strings = Vec::new();
                    json_strings(value, &mut strings);
                    strings.iter().for_each(|s| push_labels(s, out));
                }
                json_labels(value, out);
            }
        }
        Json::Array(items) => items.iter().for_each(|v| json_labels(v, out)),
        _ => {}
    }
}

/// Read a write's body by its `Content-Type`. `Ok(None)` is no body at all.
pub(crate) fn parse(body: &[u8], content_type: Option<&str>) -> Result<Option<Body>, Refusal> {
    if body.is_empty() {
        return Ok(None);
    }
    if body.len() > MAX_BODY {
        return Err(Refusal::BodyUnreadable);
    }
    let media = content_type
        .and_then(|ct| ct.split(';').next())
        .map(|m| m.trim().to_ascii_lowercase())
        .ok_or(Refusal::BodyUnreadable)?;
    match media.as_str() {
        "application/json" => {
            let json = strict_json(body).ok_or(Refusal::BodyUnreadable)?;
            if json_has_credential_key(&json) {
                return Err(Refusal::CredentialInBody);
            }
            let mut strings = Vec::new();
            json_strings(&json, &mut strings);
            let mut labels = Vec::new();
            json_labels(&json, &mut labels);
            let canonical = serde_json::to_vec(&json).map_err(|_| Refusal::BodyUnreadable)?;
            let label_by_id = json_has_label_id_key(&json);
            Ok(Some(Body {
                strings,
                canonical,
                json: Some(json),
                form: Vec::new(),
                media: "application/json".to_string(),
                labels,
                label_by_id,
            }))
        }
        "application/x-www-form-urlencoded" => {
            let form: Vec<(String, String)> = url::form_urlencoded::parse(body)
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            if form
                .iter()
                .any(|(k, _)| key_parts(k).any(|part| CREDENTIAL_KEYS.contains(&part.as_str())))
            {
                return Err(Refusal::CredentialInBody);
            }
            let mut labels = Vec::new();
            for (key, value) in &form {
                if key_parts(key).any(|part| LABEL_KEYS.contains(&part.as_str())) {
                    push_labels(value, &mut labels);
                }
            }
            let label_by_id = form.iter().any(|(key, _)| is_label_id_key(key));
            let mut out = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in &form {
                out.append_pair(k, v);
            }
            Ok(Some(Body {
                strings: form.iter().map(|(_, v)| v.clone()).collect(),
                canonical: out.finish().into_bytes(),
                json: None,
                form,
                media: "application/x-www-form-urlencoded".to_string(),
                labels,
                label_by_id,
            }))
        }
        "multipart/form-data" => Err(Refusal::Multipart),
        _ => Err(Refusal::BodyUnreadable),
    }
}

/// A multipart body that is one file and nothing else: the one shape a chat may send, to a route
/// that takes an upload. The parts are counted by the boundary, which may not appear in the file;
/// the part is named `file`, with a file name that is a name and not a path; and its headers are
/// `Content-Disposition` and, at most, `Content-Type`. Anything else is refused whole, and what is
/// sent is the bytes that were read.
pub(crate) fn parse_upload(body: &[u8], content_type: Option<&str>) -> Result<Body, Refusal> {
    if body.is_empty() || body.len() > MAX_BODY {
        return Err(Refusal::BodyUnreadable);
    }
    let content_type = content_type.ok_or(Refusal::Multipart)?;
    let mut parts = content_type.split(';');
    if !parts
        .next()
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("multipart/form-data"))
    {
        return Err(Refusal::Multipart);
    }
    let params: Vec<&str> = parts.map(str::trim).collect();
    let [param] = params.as_slice() else {
        return Err(Refusal::Multipart);
    };
    let boundary = param
        .strip_prefix("boundary=")
        .map(|b| b.trim_matches('"'))
        .filter(|b| {
            (1..=70).contains(&b.len())
                && b.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"'()+_,-./:=?".contains(&c))
        })
        .ok_or(Refusal::Multipart)?;
    let open = format!("--{boundary}\r\n");
    let close = format!("\r\n--{boundary}--");
    let inner = body
        .strip_prefix(open.as_bytes())
        .ok_or(Refusal::Multipart)?;
    let text_end = find(inner, close.as_bytes()).ok_or(Refusal::Multipart)?;
    // Only a closing line, then at most one line break, follows.
    let after = &inner[text_end + close.len()..];
    if !(after.is_empty() || after == b"\r\n") {
        return Err(Refusal::Multipart);
    }
    let part = &inner[..text_end];
    // The boundary inside the part is a second part.
    if find(part, format!("--{boundary}").as_bytes()).is_some() {
        return Err(Refusal::Multipart);
    }
    let split = find(part, b"\r\n\r\n").ok_or(Refusal::Multipart)?;
    let headers = std::str::from_utf8(&part[..split]).map_err(|_| Refusal::Multipart)?;
    let mut disposition = false;
    for line in headers.split("\r\n") {
        let (name, value) = line.split_once(':').ok_or(Refusal::Multipart)?;
        match name.trim().to_ascii_lowercase().as_str() {
            "content-disposition" if !disposition => {
                disposition = true;
                let value = value.trim();
                let ok = value.starts_with("form-data;")
                    && param_of(value, "name") == Some("file")
                    && file_name_of(value).is_some_and(|f| {
                        !f.is_empty()
                            && f.len() <= 255
                            && !f.contains(['/', '\\'])
                            && f != ".."
                            && !f.bytes().any(|b| b.is_ascii_control())
                    });
                if !ok {
                    return Err(Refusal::Multipart);
                }
            }
            "content-type" => {}
            _ => return Err(Refusal::Multipart),
        }
    }
    if !disposition {
        return Err(Refusal::Multipart);
    }
    Ok(Body {
        strings: Vec::new(),
        canonical: body.to_vec(),
        json: None,
        form: Vec::new(),
        media: format!("multipart/form-data; boundary={boundary}"),
        labels: Vec::new(),
        label_by_id: false,
    })
}

fn file_name_of(disposition: &str) -> Option<&str> {
    param_of(disposition, "filename")
}

/// The value of one quoted parameter of a `Content-Disposition`, matched by its whole name:
/// `name` is not found inside `filename`.
fn param_of<'a>(disposition: &'a str, wanted: &str) -> Option<&'a str> {
    let mut found = None;
    for part in disposition.split(';').skip(1) {
        let (name, value) = part.trim().split_once('=')?;
        if name.trim().eq_ignore_ascii_case(wanted) {
            if found.is_some() {
                return None;
            }
            found = Some(value.trim().strip_prefix('"')?.strip_suffix('"')?);
        }
    }
    found
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(crate) fn json_strings(json: &Json, out: &mut Vec<String>) {
    match json {
        Json::String(s) => out.push(s.clone()),
        Json::Array(items) => items.iter().for_each(|v| json_strings(v, out)),
        Json::Object(map) => map.values().for_each(|v| json_strings(v, out)),
        _ => {}
    }
}

/// JSON read strictly: an object may not repeat a key.
struct Strict(Json);

/// `body` read as JSON whose objects give each key once, at any depth; `None` where it is not
/// JSON or repeats a key. A key is compared as it decodes, so `"a"` and `"\u0061"` are one key.
pub(super) fn strict_json(body: &[u8]) -> Option<Json> {
    serde_json::from_slice::<Strict>(body)
        .ok()
        .map(|Strict(json)| json)
}

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Json;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON with no repeated key")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Json, E> {
                Ok(Json::Bool(v))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Json, E> {
                Ok(v.into())
            }
            fn visit_u64<E>(self, v: u64) -> Result<Json, E> {
                Ok(v.into())
            }
            fn visit_f64<E>(self, v: f64) -> Result<Json, E> {
                Ok(serde_json::Number::from_f64(v).map_or(Json::Null, Json::Number))
            }
            fn visit_str<E>(self, v: &str) -> Result<Json, E> {
                Ok(Json::String(v.to_string()))
            }
            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }
            fn visit_none<E>(self) -> Result<Json, E> {
                Ok(Json::Null)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
                let mut items = Vec::new();
                while let Some(Strict(item)) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Json::Array(items))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
                let mut out = serde_json::Map::new();
                // With `arbitrary_precision`, serde_json hands a number over as a one-key map.
                const NUMBER: &str = "$serde_json::private::Number";
                while let Some(key) = map.next_key::<String>()? {
                    if key == NUMBER && out.is_empty() {
                        // Only a number: this key is serde_json's own spelling of one, never a
                        // way for a string to be read as JSON of another shape.
                        let digits: String = map.next_value()?;
                        return match serde_json::from_str::<Json>(&digits) {
                            Ok(number @ Json::Number(_)) => Ok(number),
                            _ => Err(de::Error::custom("not a number")),
                        };
                    }
                    let Strict(value) = map.next_value()?;
                    if out.insert(key.clone(), value).is_some() {
                        return Err(de::Error::custom(format!("repeated key {key}")));
                    }
                }
                Ok(Json::Object(out))
            }
        }
        d.deserialize_any(V).map(Strict)
    }
}

#[cfg(test)]
mod tests;
