// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The scenario format (spec-verified-forge §4.1, A7a): data, one file per scenario in
//! `crates/fake-forge/scenarios/<name>.toml`, that the real forge and the fake each run and the
//! runner compares.
//!
//! A scenario is an ordered list of steps. A step **names what it acts on only through the
//! scene's variables** ([`VARIABLES`]): `{{owner}}`, `{{repo}}`, `{{run_id}}` and `{{run_branch}}`,
//! never a literal, so the same file runs on the fixture and on the fake, which hold different
//! names. [`Scenario::parse`] refuses a file that spells a repo out or names a variable that does
//! not exist.
//!
//! The steps the runner knows (each step also has a `name`, which a difference names):
//!
//! | `do` | fields | what it does |
//! |---|---|---|
//! | `rest` | `method`, `path`, optional `body` (JSON text), one of `projection` or `whole` | a REST call, as `gh api` makes it |
//! | `graphql` | `query`, optional `variables` (JSON text) | a GraphQL document; the whole answer is compared |
//! | `git-push` | `to` (a branch, holding `{{run_branch}}`), `commit` | commits `commit` on the scenario's local repo and pushes it to `to` |
//! | `wait-until` | `method`, `path`, `field`, `equals`, `tries` | repeats a REST read until `field` is `equals` |
//!
//! A `rest` step's body is compared as its **projection** (the fields purlis's own structs for
//! that call read: [`crate::scrub::Projection`]) or, with `whole`, in full; `sets` declare the
//! lists that are sets, by a natural key ([`crate::normalise::Set`]), addressed in the projected
//! body. More step kinds (a fetch, a fixture action) land with the scenarios that need them.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::normalise::Set;
use crate::scrub::Capture;

/// What a step may name: the owner and repo of the repo under test, the run's id and the one
/// branch the run may write (`live/<run_id>/<scenario>`).
pub const VARIABLES: [&str; 4] = ["owner", "repo", "run_id", "run_branch"];

/// Where the scenarios are, in this crate.
#[must_use]
pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios")
}

/// A scenario, as its file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    pub forge: String,
    pub steps: Vec<Step>,
}

/// What a step does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Do {
    #[serde(rename = "rest")]
    Rest,
    #[serde(rename = "graphql")]
    Graphql,
    #[serde(rename = "git-push")]
    GitPush,
    #[serde(rename = "wait-until")]
    WaitUntil,
}

/// One step.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    #[serde(rename = "do")]
    pub action: Do,
    pub method: Option<String>,
    pub path: Option<String>,
    pub body: Option<String>,
    pub query: Option<String>,
    pub variables: Option<String>,
    pub to: Option<String>,
    pub commit: Option<String>,
    pub field: Option<String>,
    pub equals: Option<String>,
    pub tries: Option<u32>,
    pub projection: Option<Vec<String>>,
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub sets: Vec<SetDecl>,
}

/// A declared set, as a file spells it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDecl {
    pub at: String,
    pub by: String,
}

impl SetDecl {
    #[must_use]
    pub fn set(&self) -> Set {
        Set {
            at: self.at.clone(),
            by: self.by.clone(),
        }
    }
}

/// The scene's variables for one side of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vars {
    pub owner: String,
    pub repo: String,
    pub run_id: String,
}

impl Vars {
    /// The one branch a run's scenario writes.
    #[must_use]
    pub fn run_branch(&self, scenario: &str) -> String {
        format!("live/{}/{scenario}", self.run_id)
    }
}

impl Step {
    /// The text fields of the step, with the name each is read under in a refusal.
    fn texts(&self) -> Vec<(&'static str, &str)> {
        [
            ("path", &self.path),
            ("body", &self.body),
            ("query", &self.query),
            ("variables", &self.variables),
            ("to", &self.to),
            ("commit", &self.commit),
            ("field", &self.field),
            ("equals", &self.equals),
        ]
        .into_iter()
        .filter_map(|(n, v)| v.as_deref().map(|v| (n, v)))
        .collect()
    }
}

impl Scenario {
    /// A scenario from its file's text.
    ///
    /// # Errors
    ///
    /// A file that is not a scenario, or a step that is missing what it does, names a variable
    /// that does not exist, spells out a repo or pushes anywhere but `{{run_branch}}`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let scenario: Self = toml::from_str(text).map_err(|e| format!("not a scenario: {e}"))?;
        scenario.check()?;
        Ok(scenario)
    }

    /// Every scenario in `dir`, by file name.
    ///
    /// # Errors
    ///
    /// A folder that cannot be read, or a file that is not a scenario named for its file.
    pub fn load(dir: &Path) -> Result<Vec<Self>, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|file| {
                let text = std::fs::read_to_string(file)
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                let scenario =
                    Self::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
                if file.file_stem().and_then(|s| s.to_str()) != Some(scenario.name.as_str()) {
                    return Err(format!(
                        "{}: the file is named for the scenario, `{}`",
                        file.display(),
                        scenario.name
                    ));
                }
                Ok(scenario)
            })
            .collect()
    }

    fn check(&self) -> Result<(), String> {
        let named = |what: &str| format!("scenario `{}`: {what}", self.name);
        if self.name.is_empty()
            || !self
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(named("a name is lower-case words joined by `-`"));
        }
        if self.forge != "github" {
            return Err(named(
                "`forge` is `github`: GitLab's scenarios come with its fixture",
            ));
        }
        if self.steps.is_empty() {
            return Err(named("it has no steps"));
        }
        for (n, step) in self.steps.iter().enumerate() {
            let at = |what: &str| named(&format!("step {} (`{}`): {what}", n + 1, step.name));
            if self.steps[..n].iter().any(|s| s.name == step.name) {
                return Err(at("another step has the same name"));
            }
            for (field, text) in step.texts() {
                unknown_variable(text).map_err(|v| {
                    at(&format!(
                        "`{field}` names `{{{{{v}}}}}`, which is no variable ({})",
                        VARIABLES.join(", ")
                    ))
                })?;
            }
            let need = |field: &str, have: bool| {
                if have {
                    Ok(())
                } else {
                    Err(at(&format!("it needs `{field}`")))
                }
            };
            match step.action {
                Do::Rest | Do::WaitUntil => {
                    need("method", step.method.is_some())?;
                    need("path", step.path.is_some())?;
                    if !(step
                        .method
                        .as_deref()
                        .is_some_and(|m| matches!(m, "GET" | "POST" | "PUT" | "PATCH" | "DELETE")))
                    {
                        return Err(at("`method` is GET, POST, PUT, PATCH or DELETE"));
                    }
                    if step.projection.is_some() == step.whole {
                        return Err(at(
                            "it needs exactly one of `projection` (the fields purlis reads) or `whole`",
                        ));
                    }
                    if step.action == Do::WaitUntil {
                        need("field", step.field.is_some())?;
                        need("equals", step.equals.is_some())?;
                        need("tries", step.tries.is_some_and(|t| t > 0))?;
                    }
                    if let Some(path) = &step.path {
                        // `gh api` takes a leading `/` and any case of `repos`: both name the
                        // same repo, so both are read as `repos/…`.
                        let path = path.trim_start_matches('/');
                        let own = "repos/{{owner}}/{{repo}}";
                        if path.to_ascii_lowercase().starts_with("repos/")
                            && !(path == own || path.starts_with(&format!("{own}/")))
                        {
                            return Err(at(
                                "a repo is named `{{owner}}/{{repo}}`, never spelled out",
                            ));
                        }
                    }
                }
                Do::Graphql => {
                    need("query", step.query.is_some())?;
                    if step.projection.is_some() || step.whole {
                        return Err(at(
                            "a GraphQL answer is compared whole: leave `projection` and `whole` out",
                        ));
                    }
                }
                Do::GitPush => {
                    need("to", step.to.is_some())?;
                    need("commit", step.commit.is_some())?;
                    if step.to.as_deref().map(str::trim) != Some("{{run_branch}}") {
                        return Err(at(
                            "a push goes to `{{run_branch}}` and nothing else, the one branch a run may write",
                        ));
                    }
                }
            }
            if !step.sets.is_empty() && step.action == Do::GitPush {
                return Err(at("a push has no body to hold a set"));
            }
        }
        Ok(())
    }

    /// `text` with the `vars` of `branch` put in.
    #[must_use]
    pub fn render(&self, text: &str, vars: &Vars) -> String {
        text.replace("{{owner}}", &vars.owner)
            .replace("{{repo}}", &vars.repo)
            .replace("{{run_id}}", &vars.run_id)
            .replace("{{run_branch}}", &vars.run_branch(&self.name))
    }
}

/// The first `{{name}}` in `text` that is not a variable.
fn unknown_variable(text: &str) -> Result<(), String> {
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let inner = &rest[open + 2..];
        let Some(close) = inner.find("}}") else {
            return Err(inner.to_owned());
        };
        let name = inner[..close].trim();
        if !VARIABLES.contains(&name) {
            return Err(name.to_owned());
        }
        rest = &inner[close + 2..];
    }
    Ok(())
}

/// How the two sides' transcripts differ, one line each naming the scenario, the step and the JSON
/// path (spec §4.1): empty when they read the same. A step one side lacks is a difference too.
#[must_use]
pub fn differences(scenario: &str, real: &Capture, fake: &Capture) -> Vec<String> {
    let mut out = Vec::new();
    for n in 0..real.steps.len().max(fake.steps.len()) {
        let (Some(r), Some(f)) = (real.steps.get(n), fake.steps.get(n)) else {
            let side = if real.steps.get(n).is_some() {
                "the fake"
            } else {
                "the real forge"
            };
            out.push(format!(
                "scenario {scenario}, step {}: {side} has no such step",
                n + 1
            ));
            continue;
        };
        let at = |path: &str| format!("scenario {scenario}, step `{}`, /{path}", r.step);
        if r.step != f.step {
            out.push(format!(
                "scenario {scenario}, step {}: named `{}` here and `{}` there",
                n + 1,
                r.step,
                f.step
            ));
        }
        if r.status != f.status {
            out.push(format!(
                "{}: real {}, fake {}",
                at("status"),
                r.status,
                f.status
            ));
        }
        let (rh, fh) = (serde_json::json!(r.headers), serde_json::json!(f.headers));
        walk(&rh, &fh, &at("headers"), &mut out);
        walk(&r.body, &f.body, &at("body"), &mut out);
    }
    out
}

fn walk(real: &Value, fake: &Value, at: &str, out: &mut Vec<String>) {
    match (real, fake) {
        (Value::Object(r), Value::Object(f)) => {
            let mut keys: Vec<&String> = r.keys().chain(f.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let (rv, fv) = (
                    r.get(key).unwrap_or(&Value::Null),
                    f.get(key).unwrap_or(&Value::Null),
                );
                if r.contains_key(key) && f.contains_key(key) {
                    walk(rv, fv, &format!("{at}/{key}"), out);
                } else if r.contains_key(key) {
                    out.push(format!("{at}/{key}: real {rv}, the fake has none"));
                } else {
                    out.push(format!("{at}/{key}: the real forge has none, fake {fv}"));
                }
            }
        }
        (Value::Array(r), Value::Array(f)) if r.len() == f.len() => {
            for (n, (rv, fv)) in r.iter().zip(f).enumerate() {
                walk(rv, fv, &format!("{at}/{n}"), out);
            }
        }
        (Value::Array(r), Value::Array(f)) => {
            out.push(format!(
                "{at}: real has {} items, fake {}",
                r.len(),
                f.len()
            ));
        }
        (r, f) if r == f => {}
        (r, f) => out.push(format!("{at}: real {r}, fake {f}")),
    }
}

#[cfg(test)]
mod tests;
