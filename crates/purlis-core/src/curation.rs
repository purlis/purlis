// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Curation actions: a chat the operator opens on a workspace, a persona or the plane with a
//! prompt already typed into it, and never sent (ADR 0061).
//!
//! Not memory curation, which is [`crate::curate`]: that finds what a memory store could lose.
//! A curation action is a *chat*, and what it does is up to the operator reading its prompt
//! before pressing Enter. That rule has no opt-out, and nothing here sends anything: this module
//! only says which actions a subject is offered, who runs each one, where, and with what text.
//!
//! # Two sources, one list
//!
//! - **charter's own**, [`BUILTINS`]: shipped in the binary, never files, ids `charter/<id>`,
//!   always listed first and in a fixed order.
//! - **A persona's**, one file each at `personas/<persona>/curation/<id>.md`
//!   (`docs/plane-format.md`): a line-based frontmatter (`label`, `on`, `runs-in`) and a body
//!   that is the prompt template. The declaring persona runs it, and its id is `<persona>/<id>`.
//!
//! A persona's file cannot override or impersonate a built-in: one whose id or label is a
//! built-in's is an error. [`parse`] is the one place that decides what is wrong with a file,
//! and three readers ask it — [`resolve`] (which leaves a broken action out *and says so*),
//! [`lint`] (which `charter persona lint` reports) and [`add`] (which refuses to write one) —
//! so no two of them can disagree about whether an action is well-formed.
//!
//! # The template is data, not a program
//!
//! Four variables and nothing else: `{subject.kind}`, `{subject.name}`, `{subject.path}`,
//! `{plane.root}`. One plain pass: a substituted value is never scanned again, no shell sees
//! the text, and no environment variable, vault or secret is read. Any other `{word}` is an
//! error, so a typo is caught in `lint` rather than typed into a chat. `{{` and `}}` are a
//! literal `{` and `}`, in the same pass, so `{{word}}` types `{word}`.
//!
//! A persona named `charter` declares nothing: its `charter/<id>` would pass as a built-in, so
//! the name is reserved ([`crate::personas::RESERVED`]) and [`parse`] refuses its files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::personaverbs::lint::{Issue, Level};

/// The kind of thing a curation action is offered on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Workspace,
    Persona,
    Plane,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Workspace, Kind::Persona, Kind::Plane];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Workspace => "workspace",
            Kind::Persona => "persona",
            Kind::Plane => "plane",
        }
    }

    pub fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// Where the chat starts, when an action says: `runs-in: subject | plane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunsIn {
    /// The subject's own directory: the workspace's, `personas/<name>/`, or the plane root.
    Subject,
    Plane,
}

impl RunsIn {
    pub fn as_str(self) -> &'static str {
        match self {
            RunsIn::Subject => "subject",
            RunsIn::Plane => "plane",
        }
    }

    pub fn parse(word: &str) -> Option<RunsIn> {
        match word {
            "subject" => Some(RunsIn::Subject),
            "plane" => Some(RunsIn::Plane),
            _ => None,
        }
    }
}

/// Whose action it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// One of [`BUILTINS`].
    Charter,
    /// Declared in `personas/<name>/curation/`.
    Persona(String),
}

/// What an action is opened on: a workspace or a persona by name, or the plane itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub kind: Kind,
    /// The workspace's or persona's name; `None` for the plane.
    pub name: Option<String>,
}

impl Subject {
    /// `workspace:<name>`, `persona:<name>` or `plane` — how the command line names one.
    pub fn parse(spec: &str) -> Result<Subject, String> {
        let refuse =
            || format!("'{spec}' is not a subject — workspace:<name>, persona:<name> or plane");
        if spec == "plane" {
            return Ok(Subject {
                kind: Kind::Plane,
                name: None,
            });
        }
        let (kind, name) = spec.split_once(':').ok_or_else(refuse)?;
        let kind = Kind::parse(kind)
            .filter(|k| *k != Kind::Plane)
            .ok_or_else(refuse)?;
        if name.is_empty() {
            return Err(refuse());
        }
        Ok(Subject {
            kind,
            name: Some(name.to_string()),
        })
    }
}

/// A persona's action, read from its file with nothing wrong in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub persona: String,
    /// The file's stem. The full id is `<persona>/<id>`.
    pub id: String,
    pub label: String,
    pub on: Vec<Kind>,
    /// `None` when the file does not say, and the subject's kind decides ([`cwd`]).
    pub runs_in: Option<RunsIn>,
    /// The prompt template: the body under the frontmatter, stripped.
    pub template: String,
}

/// One file under `curation/`, as [`parse`] read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub id: String,
    /// The kinds it names, when it names any it can be read for; `None` when the file gives
    /// no `on:` at all, so which lists it was meant for is unknown.
    pub on: Option<Vec<Kind>>,
    /// The action, when nothing in the file is an error.
    pub action: Option<Declared>,
    /// Every finding, errors and warnings, in the order they were found.
    pub issues: Vec<Issue>,
}

impl Parsed {
    fn errors(&self) -> impl Iterator<Item = &str> {
        self.issues
            .iter()
            .filter(|i| i.level == Level::Error)
            .map(|i| i.message.as_str())
    }
}

/// The values the four template variables take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vars {
    pub kind: Kind,
    pub name: String,
    pub path: String,
    pub plane_root: String,
}

/// One action a subject is offered, ready for the app to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// `charter/<id>` or `<persona>/<id>`.
    pub id: String,
    pub label: String,
    pub source: Source,
    /// The persona the chat starts as, or `None` for no persona.
    pub runner: Option<String>,
    /// The directory the chat starts in.
    pub cwd: PathBuf,
    /// The rendered prompt, to be typed into the chat and never sent: for one of purlis's own,
    /// the sentence a harness with no direct start gets ([`Self::prompt_on`]).
    pub prompt: String,
    /// The skill it exists to start, where it is one of purlis's own (#5186). A persona's prompt
    /// is that persona's own words, one text for every harness, and is typed as written.
    pub skill: Option<crate::skillprompt::SkillPrompt>,
    /// Words drawn under its row, where the label alone would not say what a press does.
    pub says: Option<String>,
    /// The one repo it is about, for an action offered a row per repo ([`EXPLAIN_REPO`]).
    pub repo: Option<String>,
}

impl Resolved {
    /// **The prompt as a chat on `harness` is typed it**: the start of its skill in that harness's
    /// syntax, or [`Self::prompt`].
    pub fn prompt_on(&self, harness: Option<crate::harness::Harness>) -> String {
        self.skill
            .as_ref()
            .map_or_else(|| self.prompt.clone(), |skill| skill.typed_on(harness))
    }
}

/// **The harness a chat purlis opens for the person starts on in the project at `root`**: its
/// default profile's, or the first the picker lists. `None` where that is a harness purlis has no
/// adapter for, or nothing can start.
pub fn default_harness(root: &Path) -> Option<crate::harness::Harness> {
    let (set, _) = crate::profiles::for_launch(root);
    let profile = set
        .default
        .as_deref()
        .and_then(|name| set.get(name))
        .or_else(|| set.profiles().first())?;
    crate::harness::Harness::of_kind(&profile.kind)
}

/// What a subject is offered, and every action left out of it for an error, named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub actions: Vec<Resolved>,
    pub warnings: Vec<String>,
}

/// One of charter's own actions.
pub struct Builtin {
    /// The short id; the full one is `charter/<id>`.
    pub id: &'static str,
    pub label: &'static str,
    /// The skill in charter's plugin that its prompt names.
    pub skill: &'static str,
    pub on: &'static [Kind],
    /// Always at the plane root, whatever the subject: Safe remove's subject is going away.
    pub at_plane_root: bool,
    /// The prompt template, as a sentence that names the skill.
    pub template: &'static str,
    /// What follows the skill's name where its harness starts it directly: the same template, of
    /// the job alone.
    pub job: &'static str,
}

/// charter's own, in the order every list shows them.
///
/// **Each prompt is one plain line that names its skill and its subject**, and the skill holds
/// the procedure. A prompt is typed to be read before the operator presses Enter, and a harness
/// draws a longer paste as a placeholder nobody can read (`Harness::why_drawn_as_a_placeholder`,
/// ADR 0061 amended 2026-09-27). A chat is typed its harness's own start of the skill, with
/// [`Builtin::job`] as its arguments, and the [`Builtin::template`] sentence where that harness
/// has none (ADR 0061 amended 2026-11-05).
pub const BUILTINS: [Builtin; 5] = [
    Builtin {
        id: "safe-remove",
        label: "Safe remove",
        skill: "purlis-safe-remove",
        on: &[Kind::Workspace, Kind::Persona],
        at_plane_root: true,
        template: "Use the purlis-safe-remove skill to remove the {subject.kind} {subject.name}.",
        job: "remove the {subject.kind} {subject.name}",
    },
    Builtin {
        id: "compact",
        label: "Compact & improve",
        skill: "purlis-tidy-memory",
        on: &[Kind::Workspace, Kind::Persona],
        at_plane_root: false,
        template: "Use the purlis-tidy-memory skill to compact and improve the {subject.kind} {subject.name}.",
        job: "compact and improve the {subject.kind} {subject.name}",
    },
    Builtin {
        id: "add-curation-action",
        label: "Add curation action",
        skill: "purlis-curation-action",
        on: &[Kind::Persona],
        at_plane_root: false,
        template: "Use the purlis-curation-action skill to add a curation action to the persona \
                   {subject.name}.",
        job: "add a curation action to the persona {subject.name}",
    },
    // The first of purlis's own on the plane (spec #2313, #2333): a chat at the plane root makes
    // the project's theme, one in a workspace that workspace's.
    Builtin {
        id: CREATE_THEME,
        label: "Create a theme",
        skill: "purlis-theme",
        on: &[Kind::Workspace, Kind::Plane],
        at_plane_root: false,
        template: "Use the purlis-theme skill to create a theme for the {subject.kind} {subject.name}.",
        job: "create a theme for the {subject.kind} {subject.name}",
    },
    // A tour of a repo (#616). Offered per clone, and after every persona's actions, so it moves
    // no row that was there: [`explain_rows`], not the loop over the rest.
    Builtin {
        id: EXPLAIN_REPO,
        label: "Explain this repo",
        skill: "purlis-explain-repo",
        on: &[Kind::Workspace],
        at_plane_root: false,
        template: "Use the purlis-explain-repo skill to explain the repo <repo> in the workspace {subject.name}.",
        job: "explain the repo <repo> in the workspace {subject.name}",
    },
];

/// The id of purlis's own "Explain this repo" (#616).
pub const EXPLAIN_REPO: &str = "explain-repo";

/// What stands under its row. It says what the chat is asked, and promises nothing purlis does
/// not enforce: the chat runs at the project's sandbox level and can write its workspace.
pub const EXPLAIN_SAYS: &str = "A tour in the chat. It is asked to change nothing, and asks you \
                                before it saves what it learned.";

/// The id of purlis's own "Create a theme" (#2333), which Settings › Theme's New theme opens too.
pub const CREATE_THEME: &str = "create-theme";

/// The subject name `charter persona lint` renders a persona's prompt with, to ask whether it
/// would still be read whole: long, as a real workspace's name can be.
pub const LONG_SUBJECT_NAME: &str = "customer-onboarding-platform-migration-2026";

/// The text inside the one paste a prompt is typed as: what the harness is handed, and draws.
///
/// **Nothing in it can submit.** Line breaks are line feeds, which a harness reads inside a
/// paste as newlines in its input. Every other control character is taken out — an `ESC [201~`
/// in a persona's prompt would otherwise end the paste early and leave the rest to be read as
/// keys, and a carriage return there is Enter — and so is the trailing white space a file's
/// last line leaves, so the operator's cursor ends on the prompt's last word.
pub fn pasted(prompt: &str) -> String {
    let lines = prompt.replace("\r\n", "\n").replace('\r', "\n");
    lines
        .trim_end()
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect()
}

/// Where a bracketed paste begins and ends (xterm's `?2004` mode): the one definition, for a
/// curation prompt, a first task and a reference to a file (FM-9) alike.
pub const PASTE_BEGINS: &str = "\x1b[200~";
pub const PASTE_ENDS: &str = "\x1b[201~";

/// `prompt` as ONE bracketed paste with nothing after it: [`pasted`] inside the markers, so
/// nothing in it can end the paste early or submit.
pub fn bracketed(prompt: &str) -> String {
    format!("{PASTE_BEGINS}{}{PASTE_ENDS}", pasted(prompt))
}

/// [`bracketed`], with one space after the prompt inside the paste: for a reference to a file
/// (FM-9), so the operator's first word does not stick to it — `@README.md what`, never
/// `@README.mdwhat`, which would name another file.
pub fn bracketed_then_a_space(prompt: &str) -> String {
    format!("{PASTE_BEGINS}{} {PASTE_ENDS}", pasted(prompt))
}

/// The frontmatter keys an action file may give.
const KEYS: [&str; 3] = ["label", "on", "runs-in"];

/// The variables a template may use, in the order a refusal lists them.
const VARIABLES: [&str; 4] = ["subject.kind", "subject.name", "subject.path", "plane.root"];

/// What is wrong with one action file's text, and the action when nothing is.
///
/// `persona` and `id` are the file's place (`personas/<persona>/curation/<id>.md`); the text is
/// what it holds. Nothing here reads the disk.
pub fn parse(persona: &str, id: &str, text: &str) -> Parsed {
    let mut issues = Vec::new();
    let error = |issues: &mut Vec<Issue>, message: String| {
        issues.push(Issue {
            level: Level::Error,
            message,
        })
    };
    if let Some(reserved) = crate::personas::reserved_refusal(persona) {
        error(&mut issues, format!("{reserved}. Rename the persona"));
    }
    if !crate::personas::valid_name(id) {
        error(
            &mut issues,
            format!("'{id}' is not an action id — lowercase letters, digits, '.', '_' and '-'"),
        );
    }
    let pairs = crate::personas::frontmatter(text);
    let mut seen = BTreeSet::new();
    for (key, _) in &pairs {
        if !seen.insert(key.as_str()) {
            error(&mut issues, format!("{key}: is given twice"));
        } else if !KEYS.contains(&key.as_str()) {
            issues.push(Issue {
                level: Level::Warn,
                message: format!("unknown key '{key}' — purlis reads label, on and runs-in"),
            });
        }
    }
    let get = |key: &str| {
        pairs
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };

    let label = get("label").unwrap_or_default().to_string();
    if label.is_empty() {
        error(
            &mut issues,
            "no label: — the menu has nothing to show".into(),
        );
    }

    // `None` when the file gives no `on:`; otherwise the kinds it names that charter knows,
    // each once. A word that is not a kind is its own error, so "names nothing" is said only
    // when the list was empty to begin with.
    const NO_ON: &str = "no on: — name the subjects it is offered on: workspace, persona, plane";
    let words = get("on").map(|raw| crate::personagrant::csv_list(Some(raw)));
    if words.as_ref().is_none_or(Vec::is_empty) {
        error(&mut issues, NO_ON.into());
    }
    let on = words.map(|words| {
        let mut kinds = Vec::new();
        for word in words {
            match Kind::parse(&word) {
                Some(kind) if !kinds.contains(&kind) => kinds.push(kind),
                Some(_) => {}
                None => error(
                    &mut issues,
                    format!("on: '{word}' is not a kind of subject — workspace, persona, plane"),
                ),
            }
        }
        kinds
    });

    let runs_in = match get("runs-in") {
        None => None,
        Some(word) => match RunsIn::parse(word) {
            Some(r) => Some(r),
            None => {
                error(
                    &mut issues,
                    format!("runs-in: '{word}' is neither subject nor plane"),
                );
                None
            }
        },
    };

    if let Some(builtin) = BUILTINS.iter().find(|b| b.id == id) {
        error(
            &mut issues,
            format!(
                "the id '{id}' is purlis's own ({}), which a persona cannot override — \
                 rename the file",
                crate::names::own_id(builtin.id)
            ),
        );
    }
    if let Some(builtin) = BUILTINS
        .iter()
        .find(|b| !label.is_empty() && b.label.to_lowercase() == label.to_lowercase())
    {
        error(
            &mut issues,
            format!(
                "the label '{label}' is purlis's own ({}), which a persona cannot \
                 take — choose another",
                crate::names::own_id(builtin.id)
            ),
        );
    } else if first_word_reads_as(&label, "explain")
        && on
            .as_ref()
            .is_some_and(|kinds| kinds.contains(&Kind::Workspace))
    {
        // Purlis's own rows there read "Explain this repo" or "Explain <repo>" (`explain_rows`),
        // so any label that starts so could pass for one (#9770).
        error(
            &mut issues,
            format!(
                "the label '{label}' starts with Explain, which on a workspace is purlis's own \
                 ({}) — choose another",
                crate::names::own_id(EXPLAIN_REPO)
            ),
        );
    }

    let template = crate::personas::charter_body(text);
    if template.is_empty() {
        error(
            &mut issues,
            "the prompt is empty — write it below the frontmatter".into(),
        );
    }
    for unknown in template_problems(&template) {
        error(
            &mut issues,
            format!(
                "the prompt uses {{{unknown}}}, which is not a variable — only {{subject.kind}}, \
                 {{subject.name}}, {{subject.path}} and {{plane.root}} are; write {{{{ and }}}} \
                 for a literal brace"
            ),
        );
    }

    let failed = issues.iter().any(|i| i.level == Level::Error);
    let action = (!failed).then(|| Declared {
        persona: persona.to_string(),
        id: id.to_string(),
        label: label.clone(),
        on: on.clone().unwrap_or_default(),
        runs_in,
        template: template.clone(),
    });
    Parsed {
        id: id.to_string(),
        on,
        action,
        issues,
    }
}

/// One piece of a template, as [`pieces`] reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    /// Text typed as it is.
    Text(&'a str),
    /// A `{word}`: braces around one or more letters, digits, `_`, `.` or `-`.
    Variable(&'a str),
}

/// A template, left to right, in one pass: `{{` is a literal `{` and `}}` a literal `}` (as in
/// Rust's `format!` and Python's `str.format`), `{word}` is a variable, and every other brace
/// is text.
fn pieces(template: &str) -> impl Iterator<Item = Piece<'_>> {
    let bytes = template.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= bytes.len() {
            return None;
        }
        let rest = &template[at..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            at += 2;
            return Some(Piece::Text(&rest[..1]));
        }
        if let Some(inside) = rest.strip_prefix('{') {
            let word_len = inside
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
                .count();
            if word_len > 0 && inside.as_bytes().get(word_len) == Some(&b'}') {
                at += word_len + 2;
                return Some(Piece::Variable(&inside[..word_len]));
            }
        }
        // Text runs to the next brace, and a brace that is none of the above is text by itself.
        let first = rest.chars().next().map_or(1, char::len_utf8);
        let len = rest[first..]
            .find(['{', '}'])
            .map_or(rest.len(), |i| i + first);
        at += len;
        Some(Piece::Text(&rest[..len]))
    })
}

/// Every `{word}` in `template` that is not one of the four variables, each once, in order.
/// A word in doubled braces, `{{word}}`, is text and not asked about.
pub fn template_problems(template: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in pieces(template) {
        if let Piece::Variable(word) = piece
            && !VARIABLES.contains(&word)
            && !out.iter().any(|w| w == word)
        {
            out.push(word.to_string());
        }
    }
    out
}

/// `template` with the four variables substituted and `{{` `}}` unescaped, in one pass, or
/// the unknown variables.
pub fn render(template: &str, vars: &Vars) -> Result<String, Vec<String>> {
    let unknown = template_problems(template);
    if !unknown.is_empty() {
        return Err(unknown);
    }
    let mut out = String::with_capacity(template.len());
    for piece in pieces(template) {
        out.push_str(match piece {
            Piece::Text(text) => text,
            Piece::Variable("subject.kind") => vars.kind.as_str(),
            Piece::Variable("subject.name") => &vars.name,
            Piece::Variable("subject.path") => &vars.path,
            Piece::Variable(_) => &vars.plane_root,
        });
    }
    Ok(out)
}

/// `personas/<persona>/curation/`.
fn dir_of(root: &Path, persona: &str) -> PathBuf {
    root.join("personas").join(persona).join("curation")
}

/// Every action file a persona declares, read and judged, sorted by id. A persona with no
/// `curation/`, or a name that is not a persona's, declares none.
pub fn declared(root: &Path, persona: &str) -> Vec<Parsed> {
    if !crate::personas::valid_name(persona) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir_of(root, persona)) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".md")?.to_string();
            if name.starts_with('.') {
                return None;
            }
            let path = entry.path();
            // A directory named `x.md` is not an action; a link is judged by what it reaches,
            // and one that reaches nothing is reported as unreadable below.
            if std::fs::metadata(&path).is_ok_and(|m| m.is_dir()) {
                return None;
            }
            Some((id, path))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(id, path)| {
            let text = crate::memstore::readable_file(root, &path)
                .then(|| crate::memstore::read_text(&path))
                .flatten();
            match text {
                Some(text) => parse(persona, &id, &text),
                None => Parsed {
                    id,
                    on: None,
                    action: None,
                    issues: vec![Issue {
                        level: Level::Error,
                        message: "purlis will not read it (outside the plane, not a regular \
                                  file, too large, or not UTF-8)"
                            .into(),
                    }],
                },
            }
        })
        .collect()
}

/// `charter persona lint`'s findings for a persona's curation actions, each under its file.
pub fn lint(root: &Path, persona: &str) -> Vec<Issue> {
    declared(root, persona)
        .into_iter()
        .flat_map(|parsed| {
            let id = parsed.id.clone();
            let unreadable = parsed
                .action
                .as_ref()
                .map(|action| {
                    let mut issues = old_skill_names(action);
                    issues.extend(drawn_as_a_placeholder(root, action));
                    issues
                })
                .unwrap_or_default();
            parsed
                .issues
                .into_iter()
                .chain(unreadable)
                .map(move |issue| Issue {
                    level: issue.level,
                    message: format!("curation/{id}.md: {}", issue.message),
                })
        })
        .collect()
}

/// **A warning for each built-in skill `action`'s prompt names by a name it had before a
/// rename** (#5724): its chat would ask for a skill no harness knows by that name, as the old
/// names have no stubs.
/// One for each retired built-in skill it names, too (#5725), which no harness has at all.
fn old_skill_names(action: &Declared) -> Vec<Issue> {
    let renamed = purlis_skills::old_names_in(&action.template)
        .into_iter()
        .map(|(old, new)| {
            format!(
                "the prompt names {old}, which is {new} now; no harness knows the old name, so \
                 write the new one"
            )
        });
    let retired = purlis_skills::retired_names_in(&action.template)
        .into_iter()
        .map(|(skill, now)| {
            format!(
                "the prompt names `{skill}`, which purlis removed: {now}. Take it out of the prompt"
            )
        });
    renamed
        .chain(retired)
        .map(|message| Issue {
            level: Level::Warn,
            message,
        })
        .collect()
}

/// A warning for each kind of subject `action` is offered on where its prompt, rendered for a
/// subject with a long name ([`LONG_SUBJECT_NAME`]), would be drawn as a placeholder by a
/// harness a curation chat can be typed into — naming the harness. `curate` refuses such a
/// prompt when it is chosen; this says so before anyone chooses it.
fn drawn_as_a_placeholder(root: &Path, action: &Declared) -> Vec<Issue> {
    let mut out = Vec::new();
    for kind in &action.on {
        let (name, path) = match kind {
            Kind::Workspace => (
                LONG_SUBJECT_NAME.to_owned(),
                root.join("workspaces").join(LONG_SUBJECT_NAME),
            ),
            Kind::Persona => (
                LONG_SUBJECT_NAME.to_owned(),
                root.join("personas").join(LONG_SUBJECT_NAME),
            ),
            Kind::Plane => (
                root.file_name().map_or_else(
                    || root.display().to_string(),
                    |n| n.to_string_lossy().into(),
                ),
                root.to_path_buf(),
            ),
        };
        let vars = Vars {
            kind: *kind,
            name,
            path: path.display().to_string(),
            plane_root: root.display().to_string(),
        };
        let Ok(prompt) = render(&action.template, &vars) else {
            continue;
        };
        let text = pasted(&prompt);
        let why: Vec<String> = crate::harness::Harness::ALL
            .into_iter()
            .filter(|harness| harness.ready_to_type().is_some())
            .filter_map(|harness| harness.why_drawn_as_a_placeholder(&text))
            .collect();
        if !why.is_empty() {
            out.push(Issue {
                level: Level::Warn,
                message: format!(
                    "on a {} with a long name the prompt is drawn as a placeholder the operator \
                     cannot read before pressing Enter, so it is not typed: {}. Make it one \
                     short line that names a skill, and let the skill hold the steps",
                    kind.as_str(),
                    why.join("; ")
                ),
            });
        }
    }
    out
}

/// The directory an action on `kind` starts in when it does not say: a workspace's own, and
/// the plane root for a persona or the plane.
fn cwd(root: &Path, kind: Kind, subject_dir: &Path, runs_in: Option<RunsIn>) -> PathBuf {
    let runs_in = runs_in.unwrap_or(match kind {
        Kind::Workspace => RunsIn::Subject,
        Kind::Persona | Kind::Plane => RunsIn::Plane,
    });
    match runs_in {
        RunsIn::Subject => subject_dir.to_path_buf(),
        RunsIn::Plane => root.to_path_buf(),
    }
}

/// Every action `subject` is offered, in the order a menu shows them: charter's own first,
/// then each persona's, by persona and then by id. An action with an error is left out, and
/// named in [`Resolution::warnings`] whenever it was, or may have been, meant for this kind.
///
/// A subject that is not there is refused, in the words the plane's own lookups use.
///
/// For more than one subject, read the project once with [`Offers::read`] and ask it for each:
/// this reads every workspace, persona and declared action again.
pub fn resolve(root: &Path, subject: &Subject) -> Result<Resolution, String> {
    Offers::read(root).resolve(subject)
}

/// What every subject of one project is resolved against, read once (#5486): its workspaces,
/// its personas, each persona's declared actions, and the persona that runs charter's own.
///
/// The window asks for every workspace's and every persona's actions at once, and reading the
/// project again for each of a thousand subjects took seconds.
pub struct Offers {
    root: PathBuf,
    workspaces: BTreeSet<String>,
    personas: BTreeSet<String>,
    /// Each persona's declared actions, in the order the plane lists its personas.
    declared: Vec<(String, Vec<Parsed>)>,
    builtin_runner: Option<String>,
}

impl Offers {
    /// The project at `root`, as it is on disk now.
    pub fn read(root: &Path) -> Self {
        let plane = crate::workspaces::Plane::open(root);
        let personas = plane.personas().unwrap_or_default();
        Self {
            root: root.to_path_buf(),
            workspaces: plane.workspaces().unwrap_or_default().into_iter().collect(),
            declared: personas
                .iter()
                .map(|persona| (persona.clone(), declared(root, persona)))
                .collect(),
            personas: personas.into_iter().collect(),
            builtin_runner: crate::active::plane_default_persona(root),
        }
    }

    /// [`resolve`]'s answer for `subject`, from what was read.
    pub fn resolve(&self, subject: &Subject) -> Result<Resolution, String> {
        resolved(self, subject)
    }
}

fn resolved(offers: &Offers, subject: &Subject) -> Result<Resolution, String> {
    let root = offers.root.as_path();
    let (name, dir) = match (subject.kind, subject.name.as_deref()) {
        (Kind::Workspace, Some(name)) => {
            let known = crate::contain::workspace_name_ok(name) && offers.workspaces.contains(name);
            if !known {
                return Err(format!("no workspace '{name}'"));
            }
            (name.to_string(), root.join("workspaces").join(name))
        }
        (Kind::Persona, Some(name)) => {
            let known = crate::personas::valid_name(name) && offers.personas.contains(name);
            if !known {
                return Err(format!("no persona '{name}'"));
            }
            (name.to_string(), root.join("personas").join(name))
        }
        (Kind::Plane, None) => (
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.display().to_string()),
            root.to_path_buf(),
        ),
        (kind, _) => {
            return Err(format!(
                "a {} subject {} a name",
                kind.as_str(),
                if kind == Kind::Plane {
                    "takes no"
                } else {
                    "needs"
                }
            ));
        }
    };
    let vars = Vars {
        kind: subject.kind,
        name: name.clone(),
        path: dir.display().to_string(),
        plane_root: root.display().to_string(),
    };
    let render = |template: &str| {
        render(template, &vars)
            .map_err(|unknown| format!("the prompt uses unknown variables: {}", unknown.join(", ")))
    };

    let mut actions = Vec::new();
    // Who runs charter's own: the persona being curated curates itself; anything else is run
    // by the persona this plane puts first, or by no persona. charter has no persona of its
    // own to name here (ADR 0061).
    let builtin_runner = match subject.kind {
        Kind::Persona => Some(name.clone()),
        _ => offers.builtin_runner.clone(),
    };
    for builtin in BUILTINS
        .iter()
        .filter(|b| b.on.contains(&subject.kind) && b.id != EXPLAIN_REPO)
    {
        let cwd = if builtin.at_plane_root {
            root.to_path_buf()
        } else {
            cwd(root, subject.kind, &dir, None)
        };
        actions.push(Resolved {
            id: crate::names::own_id(builtin.id),
            label: builtin.label.to_string(),
            source: Source::Charter,
            runner: builtin_runner.clone(),
            cwd,
            prompt: render(builtin.template)?,
            skill: Some(crate::skillprompt::SkillPrompt::built_in(
                builtin.skill,
                render(builtin.job)?,
                render(builtin.template)?,
            )),
            says: None,
            repo: None,
        });
    }

    let mut warnings = Vec::new();
    for (persona, declared) in &offers.declared {
        for parsed in declared {
            match &parsed.action {
                Some(action) if action.on.contains(&subject.kind) => {
                    actions.push(Resolved {
                        id: format!("{persona}/{}", action.id),
                        label: action.label.clone(),
                        source: Source::Persona(persona.clone()),
                        runner: Some(persona.clone()),
                        cwd: cwd(root, subject.kind, &dir, action.runs_in),
                        prompt: render(&action.template)?,
                        skill: None,
                        says: None,
                        repo: None,
                    });
                }
                Some(_) => {}
                None => {
                    let meant_here = parsed
                        .on
                        .as_ref()
                        .is_none_or(|on| on.contains(&subject.kind));
                    if meant_here {
                        warnings.push(format!(
                            "personas/{persona}/curation/{}.md is not offered: {}. \
                             `purlis persona lint {persona}` lists every problem",
                            parsed.id,
                            parsed.errors().collect::<Vec<_>>().join("; ")
                        ));
                    }
                }
            }
        }
    }
    if subject.kind == Kind::Workspace {
        actions.extend(explain_rows(
            root,
            &name,
            &dir,
            builtin_runner.as_deref(),
            &render,
        )?);
    }
    Ok(Resolution { actions, warnings })
}

/// **Whether `label`'s first word reads as `word` to a person** (#9813): what they do not see
/// left out, case and accents folded, a letter written in another script taken for the one it
/// looks like, and the marks around the word (`Explain:`, `«Explain»`, `Explain…`) not part of
/// it. Only the whole word: `Explainer` is a word of its own. A character that draws as an empty
/// cell without being a space ([`draws_blank`]) may be read as a gap inside the word or as the
/// space that ends it, so both readings are tried and either one is enough (#9960):
/// `Explain\u{2800}web` draws as "Explain web", and `Ex\u{2800}plain` as the word with a gap.
fn first_word_reads_as(label: &str, word: &str) -> bool {
    reads_as(label, word, false) || reads_as(label, word, true)
}

/// [`first_word_reads_as`] for one reading of the blank-drawing characters: as the space that ends
/// a word when `blank_ends_word`, otherwise left out.
fn reads_as(label: &str, word: &str, blank_ends_word: bool) -> bool {
    use unicode_normalization::char::is_combining_mark;
    let seen: String = label
        .chars()
        .filter_map(|c| {
            if draws_blank(c) {
                return blank_ends_word.then_some(' ');
            }
            // A space or a tab still ends the word: what takes no room, or draws nothing, goes.
            let unseen = purlis_unicode::invisible(c) || purlis_unicode::default_ignorable(c);
            (c.is_whitespace() || !unseen).then_some(c)
        })
        .collect();
    let folded: String = crate::casefold::folded(&seen)
        .chars()
        .filter(|c| !is_combining_mark(*c))
        .collect();
    let first: String = folded
        .chars()
        .skip_while(|c| !c.is_alphanumeric())
        .take_while(|c| c.is_alphanumeric())
        .collect();
    let skeleton = |text: &str| unicode_security::skeleton(text).collect::<String>();
    !first.is_empty() && skeleton(&first) == skeleton(word)
}

/// **Whether `c` draws as an empty cell yet is no space** (#9960): U+2800 BRAILLE PATTERN BLANK,
/// whose glyph is blank, and the Hangul fillers (U+115F, U+1160, U+3164, U+FFA0), which many
/// fonts draw as a blank with width although they are default-ignorable. Every other blank is
/// whitespace, which ends a word, and a zero-width character draws nothing, so it is left out.
fn draws_blank(c: char) -> bool {
    matches!(
        c,
        '\u{2800}' | '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}'
    )
}

/// **"Explain this repo"** (#616) for workspace `ws`: none where it holds no clone, one row for
/// one, and a row per repo for several, so the chat does not open with a question. Each row's id
/// is `charter/explain-repo`, with `:<repo>` where there are several.
fn explain_rows(
    root: &Path,
    ws: &str,
    dir: &Path,
    runner: Option<&str>,
    render: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Vec<Resolved>, String> {
    let Some(builtin) = BUILTINS.iter().find(|b| b.id == EXPLAIN_REPO) else {
        return Ok(Vec::new());
    };
    // A workspace whose clones cannot be listed offers no tour; the Explorer says why.
    let repos = crate::repos::clones(root, ws)
        .map(|found| found.repos)
        .unwrap_or_default();
    let several = repos.len() > 1;
    repos
        .iter()
        .map(|repo| {
            let repo = repo.name.clone();
            // The repo's name goes in after the render, so braces in a folder's name are text.
            let template = render(builtin.template)?.replace("<repo>", &repo);
            let job = render(builtin.job)?.replace("<repo>", &repo);
            let id = crate::names::own_id(builtin.id);
            Ok(Resolved {
                id: if several { format!("{id}:{repo}") } else { id },
                label: if several {
                    format!("Explain {repo}")
                } else {
                    builtin.label.to_string()
                },
                source: Source::Charter,
                runner: runner.map(str::to_owned),
                cwd: cwd(root, Kind::Workspace, dir, None),
                prompt: template.clone(),
                skill: Some(crate::skillprompt::SkillPrompt::built_in(
                    builtin.skill,
                    job,
                    template,
                )),
                says: Some(EXPLAIN_SAYS.to_string()),
                repo: Some(repo),
            })
        })
        .collect()
}

/// A new action for [`add`].
pub struct New<'a> {
    pub persona: &'a str,
    pub id: &'a str,
    pub label: &'a str,
    pub on: &'a [Kind],
    pub runs_in: Option<RunsIn>,
    pub prompt: &'a str,
}

/// The persona's own directory, when `persona` is one this plane has in the directory layout.
fn persona_dir(root: &Path, persona: &str) -> Result<PathBuf, String> {
    let plane = crate::workspaces::Plane::open(root);
    let known = crate::personas::valid_name(persona)
        && plane
            .personas()
            .unwrap_or_default()
            .iter()
            .any(|p| p == persona);
    if !known {
        return Err(format!("no persona '{persona}'"));
    }
    let definition = crate::personas::def_path(root, persona);
    if definition.file_name().is_none_or(|f| f != "persona.md") {
        return Err(format!(
            "persona '{persona}' is the legacy flat file personas/{persona}.md, which has no \
             directory to hold curation actions"
        ));
    }
    Ok(root.join("personas").join(persona))
}

/// `charter persona curation add`: write `personas/<persona>/curation/<id>.md`, only when it
/// would read back with no error, and never over a file that is there. The path written.
pub fn add(root: &Path, new: &New) -> Result<PathBuf, String> {
    persona_dir(root, new.persona)?;
    if new.label.contains(['\n', '\r']) {
        return Err("a label is one line".into());
    }
    let on: Vec<&str> = new.on.iter().map(|k| k.as_str()).collect();
    let mut text = format!("---\nlabel: {}\non: {}\n", new.label.trim(), on.join(", "));
    if let Some(runs_in) = new.runs_in {
        text.push_str(&format!("runs-in: {}\n", runs_in.as_str()));
    }
    text.push_str(&format!("---\n\n{}\n", new.prompt.trim()));
    let parsed = parse(new.persona, new.id, &text);
    let errors: Vec<&str> = parsed.errors().collect();
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let dir = dir_of(root, new.persona);
    let path = dir.join(format!("{}.md", new.id));
    let shown = format!("personas/{}/curation/{}.md", new.persona, new.id);
    if std::fs::symlink_metadata(&path).is_ok() {
        return Err(format!(
            "{shown} already exists — remove it first: purlis persona curation remove {} {}",
            new.persona, new.id
        ));
    }
    crate::contain::writable(root, &dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {shown}: {e}"))?;
    crate::contain::writable(root, &path).map_err(|e| e.to_string())?;
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("could not write {shown}: {e}"))?;
    Ok(path)
}

/// `charter persona curation remove`: delete one action file. The path removed.
pub fn remove(root: &Path, persona: &str, id: &str) -> Result<PathBuf, String> {
    persona_dir(root, persona)?;
    if !crate::personas::valid_name(id) {
        return Err(format!(
            "'{id}' is not an action id — lowercase letters, digits, '.', '_' and '-'"
        ));
    }
    let path = dir_of(root, persona).join(format!("{id}.md"));
    if std::fs::symlink_metadata(&path).is_err() {
        return Err(format!("{persona} has no curation action '{id}'"));
    }
    crate::contain::writable(root, &path).map_err(|e| e.to_string())?;
    std::fs::remove_file(&path)
        .map_err(|e| format!("could not remove personas/{persona}/curation/{id}.md: {e}"))?;
    Ok(path)
}

#[cfg(test)]
#[path = "curation_tests.rs"]
mod tests;
