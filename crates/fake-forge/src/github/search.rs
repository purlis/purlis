// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **GitHub's issue search query, as the fake models it** (spec-verified-forge §3.3): the one
//! matcher REST's `search/issues` and GraphQL's `search(type: ISSUE)` (A2b) both read a `q` with.
//!
//! It models `repo:`, `is:issue`, `is:pr` (`is:pull-request`), `type:issue` and `type:pr` (which
//! gh's `issue list` filters send), `is:open`, `is:closed`, `state:`, `label:` (a comma is either
//! label, two qualifiers are both), `milestone:` (by its title, as `gh issue list --milestone`
//! sends it), `author:` (`@me` too) and `review-requested:` (`@me` too; the fake never records a
//! review request, so it matches nothing), each qualifier joined by AND, a quoted value
//! (`label:"good first issue"`, `milestone:"M1 · UI"`), and a group (`( is:open ) repo:acme/app`,
//! as gh 2.106 sends `gh issue list --search`), which with no operator is only more AND, and a
//! free word of letters and digits, which an item has as a whole word of its title, body or a
//! comment, whatever its case. Anything else (a phrase, `AND`, `OR`, `NOT`, a word with
//! punctuation, `in:`, a negated `-qualifier`, `is:merged`, a query naming no `repo:`) is a term
//! it does not model, which the caller answers with the unknown-path rule, never with a list
//! GitHub would not send.

use std::collections::BTreeMap;

use super::model::{Item, Milestone, State};

/// The one repo the fake serves, and the one login it knows.
const REPO: &str = "acme/app";
const LOGIN: &str = "octocat";

/// A parsed issue search: what an item must be to match.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Search {
    /// Each kind an `is:` asks for: `true` for a pull request, `false` for an issue.
    pulls: Vec<bool>,
    states: Vec<State>,
    /// Each entry is one `label:` qualifier: an item holds at least one of its names.
    labels: Vec<Vec<String>>,
    /// Each `milestone:` qualifier's title: an item's milestone has every one.
    milestones: Vec<String>,
    /// A `review-requested:` qualifier: no item has a review requested of anyone in the fake.
    review_requested: bool,
    /// Each free word, lower-cased: an item has every one.
    words: Vec<String>,
}

/// Why a query is not searched.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No `q`, or an empty one: GitHub's `missing` validation error.
    Missing,
    /// A `repo:` or `author:` GitHub would not find: its `422` naming the listed users and
    /// repositories.
    Unsearchable,
    /// The terms the fake does not model, each as written in `q`.
    Unmodelled(Vec<String>),
}

impl Search {
    /// `q`, decoded, as a search; or why it is not one.
    pub(crate) fn parse(q: &str) -> Result<Self, Refusal> {
        let terms = terms(q);
        if terms.is_empty() {
            return Err(Refusal::Missing);
        }
        let mut search = Self::default();
        let mut unmodelled = Vec::new();
        let mut unsearchable = false;
        let mut repo = false;
        for term in &terms {
            // A group's parenthesis, as a term of its own: no operator is modelled, so a group
            // joins its terms by AND as the rest of the query does.
            if term == "(" || term == ")" {
                continue;
            }
            let Some((key, value)) = term.split_once(':').filter(|_| !term.starts_with('-')) else {
                if is_word(term) {
                    search.words.push(term.to_lowercase());
                } else {
                    unmodelled.push(term.clone());
                }
                continue;
            };
            let value = value.trim_matches('"');
            match (key.to_ascii_lowercase().as_str(), value) {
                ("repo", v) => {
                    repo = true;
                    unsearchable |= !v.eq_ignore_ascii_case(REPO);
                }
                ("is" | "type", "issue") => search.pulls.push(false),
                ("is", "pr" | "pull-request") | ("type", "pr") => search.pulls.push(true),
                ("is" | "state", "open") => search.states.push(State::Open),
                ("is" | "state", "closed") => search.states.push(State::Closed),
                ("label", v) if !v.is_empty() => search.labels.push(
                    v.split(',')
                        .map(|l| l.trim_matches('"').to_owned())
                        .collect(),
                ),
                ("milestone", v) if !v.is_empty() => search.milestones.push(v.to_owned()),
                ("author", v) => {
                    unsearchable |= !(v == "@me" || v.eq_ignore_ascii_case(LOGIN));
                }
                ("review-requested", v) => {
                    search.review_requested = true;
                    unsearchable |= !(v == "@me" || v.eq_ignore_ascii_case(LOGIN));
                }
                _ => unmodelled.push(term.clone()),
            }
        }
        if !repo {
            unmodelled.push("(no repo:)".to_owned());
        }
        if !unmodelled.is_empty() {
            return Err(Refusal::Unmodelled(unmodelled));
        }
        if unsearchable {
            return Err(Refusal::Unsearchable);
        }
        Ok(search)
    }

    /// Whether `item` matches every qualifier, its milestone read from `milestones`.
    pub(crate) fn matches(&self, item: &Item, milestones: &BTreeMap<u64, Milestone>) -> bool {
        let title = item
            .milestone
            .and_then(|m| milestones.get(&m))
            .map(|m| m.title.as_str());
        !self.review_requested
            && self.pulls.iter().all(|p| item.pull.is_some() == *p)
            && self
                .milestones
                .iter()
                .all(|want| title.is_some_and(|t| t.eq_ignore_ascii_case(want)))
            && self.states.iter().all(|s| item.state == *s)
            && self.labels.iter().all(|any| {
                any.iter()
                    .any(|want| item.labels.iter().any(|l| l.eq_ignore_ascii_case(want)))
            })
            && self.words.iter().all(|want| has_word(item, want))
    }
}

/// Whether a term with no qualifier is a free word the fake searches for.
fn is_word(term: &str) -> bool {
    !matches!(term, "AND" | "OR" | "NOT") && term.chars().all(char::is_alphanumeric)
}

/// Whether `want`, lower-cased, is a word of the item's title, body or a comment.
fn has_word(item: &Item, want: &str) -> bool {
    std::iter::once(item.title.as_str())
        .chain(item.body.as_deref())
        .chain(item.comments.iter().map(|c| c.body.as_str()))
        .any(|text| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|word| word.to_lowercase() == want)
        })
}

/// `q`'s terms, split at spaces outside double quotes.
fn terms(q: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut term = String::new();
    let mut quoted = false;
    for c in q.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                term.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !term.is_empty() {
                    terms.push(std::mem::take(&mut term));
                }
            }
            c => term.push(c),
        }
    }
    if !term.is_empty() {
        terms.push(term);
    }
    terms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_value_keeps_its_spaces_and_a_bare_space_splits_terms() {
        assert_eq!(
            terms(r#"repo:acme/app  label:"good first issue" is:open"#),
            ["repo:acme/app", r#"label:"good first issue""#, "is:open"]
        );
        let search = Search::parse(r#"repo:acme/app label:"good first issue",bug"#).unwrap();
        assert_eq!(
            search.labels,
            [vec!["good first issue".to_owned(), "bug".to_owned()]]
        );
        let search =
            Search::parse(r#"repo:acme/app milestone:"M66 · UI system" state:open"#).unwrap();
        assert_eq!(search.milestones, ["M66 · UI system"]);
    }

    #[test]
    fn gh_2_106s_group_and_type_qualifier_are_read_as_and() {
        assert_eq!(
            Search::parse("( is:open ) repo:acme/app state:open type:issue"),
            Ok(Search {
                pulls: vec![false],
                states: vec![State::Open, State::Open],
                ..Search::default()
            })
        );
    }

    #[test]
    fn a_free_word_is_a_whole_word_of_a_title_a_body_or_a_comment_in_any_case() {
        let search = Search::parse("( Edited ) repo:acme/app").unwrap();
        assert_eq!(search.words, ["edited"]);
    }

    #[test]
    fn every_term_it_does_not_model_is_named_and_an_empty_query_is_missing() {
        assert_eq!(
            Search::parse(r#"is:issue OR two-words "a phrase" -label:x sort:created"#),
            Err(Refusal::Unmodelled(vec![
                "OR".into(),
                "two-words".into(),
                r#""a phrase""#.into(),
                "-label:x".into(),
                "sort:created".into(),
                "(no repo:)".into(),
            ]))
        );
        assert_eq!(Search::parse("  "), Err(Refusal::Missing));
        assert_eq!(
            Search::parse("repo:Acme/App is:issue"),
            Ok(Search {
                pulls: vec![false],
                ..Search::default()
            }),
            "a repo's name is read case aside, as GitHub reads it"
        );
    }

    #[test]
    fn a_review_requested_of_the_one_user_matches_nothing_and_of_another_is_unsearchable() {
        // What `gh pr status` asks (#9041).
        let search = Search::parse("repo:acme/app state:open review-requested:@me").unwrap();
        assert!(search.review_requested);
        assert!(Search::parse("repo:acme/app review-requested:octocat").is_ok());
        assert_eq!(
            Search::parse("repo:acme/app review-requested:someone"),
            Err(Refusal::Unsearchable)
        );
    }
}
