// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A profile's rules, laid out so one operation reads few of them** (#10414).
//!
//! A profile of a chat with the toolchains preset holds about 1,860 patterns, 93 names for each
//! of 20 folders, and every one ran for every write. What decides is the last rule that matches,
//! so this keeps the same rules in the same order and passes over only what cannot change the
//! answer:
//!
//! - **By operation.** The rules that name each operation, picked out once.
//! - **By run.** Neighbouring rules that decide the same way, where which of them matched does not
//!   matter. Runs are read from the last, and the first with a match decides.
//! - **By fixed beginning.** In a run, a path's own folders are looked up among the `subpath` and
//!   `literal` filters, and the patterns are grouped by the text each must begin with
//!   ([`begins`]). Only a group whose beginning the path has is tried, all its patterns at once.
//!
//! A pattern passed over by mistake would be a hole in the sandbox, so its beginning is read from
//! the regular expression parser's own form of it, never from its text, and is empty (always
//! tried) for any shape but the one that proves it. The tests hold every answer to
//! [`super::Profile::allows_in_turn`]'s.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use regex::{Regex, RegexSet};
use regex_syntax::hir::{HirKind, Look};

use super::{Filter, Op, Rule, names};

/// Every operation asked about, by [`super::operation`]'s word for it.
const ASKED: [&str; 9] = [
    "file-read-data",
    "file-read-metadata",
    "file-write-data",
    "file-write-create",
    "file-write-unlink",
    "file-write-mode",
    "file-write-times",
    "network-outbound",
    "network-bind",
];

/// The rules of a profile, by the operation asked about.
#[derive(Debug, Clone)]
pub(super) struct Index {
    runs: HashMap<&'static str, Vec<Run>>,
}

/// Neighbouring rules that decide the same way: any filter of any of them matching decides it.
#[derive(Debug, Clone)]
struct Run {
    allow: bool,
    /// One of the rules has no filter, so it matches everything.
    always: bool,
    /// `subpath` filters: the path or a folder above it is one of these.
    below: HashSet<PathBuf>,
    /// `literal` filters: the path is one of these.
    exactly: HashSet<PathBuf>,
    patterns: Vec<Group>,
    /// Every other filter, each tried.
    others: Vec<Filter>,
}

/// Patterns that begin with the same text and hold beside the same other filters.
#[derive(Debug, Clone)]
struct Group {
    /// What every path one of them matches begins with.
    begins: String,
    any: Arc<AnyOf>,
    /// What must match too: the rest of the `require-all` each pattern is in.
    beside: Vec<Filter>,
}

/// Patterns tried at once.
#[derive(Debug)]
struct AnyOf {
    each: Vec<Regex>,
    /// All of them compiled as one, the first time a path begins as they do; `None` where they are
    /// too large as one, and each is tried.
    as_one: OnceLock<Option<RegexSet>>,
}

impl AnyOf {
    fn matches(&self, text: &str) -> bool {
        match self
            .as_one
            .get_or_init(|| RegexSet::new(self.each.iter().map(Regex::as_str)).ok())
        {
            Some(set) => set.is_match(text),
            None => self.each.iter().any(|one| one.is_match(text)),
        }
    }
}

/// The text every match of `pattern` begins with, at the start of what it is matched on: the
/// letters after its `^`, where its parsed form is a sequence of that `^`, those letters and
/// whatever follows. Empty for any other form.
fn begins(pattern: &Regex) -> String {
    // The parser and the settings `Regex::new` reads a pattern with.
    let Ok(parsed) = regex_syntax::Parser::new().parse(pattern.as_str()) else {
        return String::new();
    };
    let HirKind::Concat(parts) = parsed.kind() else {
        return String::new();
    };
    match parts.as_slice() {
        [start, letters, ..] => match (start.kind(), letters.kind()) {
            (HirKind::Look(Look::Start), HirKind::Literal(letters)) => {
                String::from_utf8(letters.0.to_vec()).unwrap_or_default()
            }
            _ => String::new(),
        },
        _ => String::new(),
    }
}

impl Index {
    pub(super) fn of(rules: &[Rule]) -> Index {
        // Operations share most of their groups, so each set of patterns is kept, and compiled,
        // once.
        let mut shared: HashMap<Vec<String>, Arc<AnyOf>> = HashMap::new();
        // And each pattern is parsed for its beginning once.
        let mut begun: HashMap<String, String> = HashMap::new();
        let runs = ASKED
            .into_iter()
            .map(|asked| {
                let mut drafts: Vec<Draft> = Vec::new();
                for rule in rules {
                    if !rule.ops.iter().any(|it| names(it, asked)) {
                        continue;
                    }
                    if drafts
                        .last()
                        .is_none_or(|last| last.run.allow != rule.allow)
                    {
                        drafts.push(Draft::new(rule.allow));
                    }
                    if let Some(draft) = drafts.last_mut() {
                        draft.add(rule, &mut begun);
                    }
                }
                let runs = drafts.into_iter().map(|it| it.done(&mut shared)).collect();
                (asked, runs)
            })
            .collect();
        Index { runs }
    }

    /// Whether `op`, named `asked`, is allowed: the last run with a match decides, and none
    /// refuses it.
    pub(super) fn allows(&self, asked: &str, op: &Op<'_>) -> bool {
        let file = match op {
            Op::File { path, .. } => Some((*path, path.to_string_lossy())),
            _ => None,
        };
        self.runs
            .get(asked)
            .and_then(|runs| runs.iter().rev().find(|run| run.matches(op, file.as_ref())))
            .is_some_and(|run| run.allow)
    }
}

impl Run {
    /// Whether a rule of this run matches `op`; `file` is its path and the path's text, where it
    /// is on a file, which alone the filters by path match.
    fn matches(&self, op: &Op<'_>, file: Option<&(&Path, Cow<'_, str>)>) -> bool {
        if self.always {
            return true;
        }
        if let Some((path, text)) = file
            && (self.exactly.contains(*path)
                || (!self.below.is_empty() && path.ancestors().any(|it| self.below.contains(it)))
                || self.patterns.iter().any(|group| {
                    text.starts_with(&group.begins)
                        && group.any.matches(text)
                        && group.beside.iter().all(|it| it.matches(op, !self.allow))
                }))
        {
            return true;
        }
        self.others.iter().any(|it| it.matches(op, !self.allow))
    }
}

/// A run being put together, its patterns not yet shared.
struct Draft {
    run: Run,
    groups: Vec<(String, Vec<Filter>, Vec<Regex>)>,
    /// Where in `groups` each beginning, with the words of what is beside it, is.
    at: HashMap<(String, String), usize>,
}

impl Draft {
    fn new(allow: bool) -> Draft {
        Draft {
            run: Run {
                allow,
                always: false,
                below: HashSet::new(),
                exactly: HashSet::new(),
                patterns: Vec::new(),
                others: Vec::new(),
            },
            groups: Vec::new(),
            at: HashMap::new(),
        }
    }

    fn add(&mut self, rule: &Rule, begun: &mut HashMap<String, String>) {
        self.run.always |= rule.filters.is_empty();
        for filter in &rule.filters {
            match filter {
                // An empty path is above every relative one, which `ancestors` says too, but no
                // profile names one: left to the plain reading.
                Filter::Subpath(path) if path.is_absolute() => {
                    self.run.below.insert(path.clone());
                }
                Filter::Literal(path) => {
                    self.run.exactly.insert(path.clone());
                }
                Filter::Regex(pattern) => self.pattern(pattern, Vec::new(), begun),
                Filter::All(all) => {
                    let at = all.iter().position(|it| matches!(it, Filter::Regex(_)));
                    if let Some(at) = at
                        && let Filter::Regex(pattern) = &all[at]
                    {
                        let mut beside = all.clone();
                        beside.remove(at);
                        self.pattern(pattern, beside, begun);
                    } else {
                        self.run.others.push(filter.clone());
                    }
                }
                _ => self.run.others.push(filter.clone()),
            }
        }
    }

    fn pattern(
        &mut self,
        pattern: &Regex,
        beside: Vec<Filter>,
        begun: &mut HashMap<String, String>,
    ) {
        let begins = begun
            .entry(pattern.as_str().to_owned())
            .or_insert_with(|| begins(pattern))
            .clone();
        // A filter's debug form names all it holds, a pattern's text among it, so two alike in it
        // are the same filter.
        let key = (begins.clone(), format!("{beside:?}"));
        let at = *self.at.entry(key).or_insert_with(|| {
            self.groups.push((begins, beside, Vec::new()));
            self.groups.len() - 1
        });
        self.groups[at].2.push(pattern.clone());
    }

    fn done(mut self, shared: &mut HashMap<Vec<String>, Arc<AnyOf>>) -> Run {
        for (begins, beside, each) in self.groups {
            let key = each.iter().map(|it| it.as_str().to_owned()).collect();
            let any = shared.entry(key).or_insert_with(|| {
                Arc::new(AnyOf {
                    each,
                    as_one: OnceLock::new(),
                })
            });
            self.run.patterns.push(Group {
                begins,
                any: Arc::clone(any),
                beside,
            });
        }
        self.run
    }
}
