// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The files a save holds back, in the Saving view (ADR 0141): where and why, and **Open the
//! file**.
//!
//! The standing names each file the next save would hold back (`planegit::HeldFile`): its path,
//! line and kind, how sure the scan is, and what it matched with the value hidden. This re-shapes
//! them for the window and opens one in the person's editor. The value itself is never read here:
//! the core sends none.
//!
//! **Open the file is the window's alone** (`purlis_session_protocol::ui::WINDOW_ONLY`): it
//! starts a program of the person's. It opens only a file the project's own standing names,
//! at the line the standing gives, so nothing the window sends chooses what is opened.
//!
//! **Not a secret, Remove the entry, Include and Ignore are the person's alone** (ADR 0141,
//! #10580), and so the window's: no chat's tool, command or link has a way to either, which
//! `no_chat_has_a_way_to_an_answer_on_a_held_file` holds. The press names the value the window drew by its
//! mark, never by its place, so a value that changed since is not the one let through.

use std::path::Path;

use purlis_core::forge::gitcredential;
use purlis_core::planegit;
use purlis_core::repocmd::Say;
use purlis_core::youreditor::{Checked, Launch};

use crate::piecefiles::YourEditor;
use crate::planes::{PlaneId, Planes};

/// One changed file the next save would hold back, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretAt {
    /// From the top of the project.
    pub path: String,
    /// `value`, `allowlist`, `link`, `outside`, `unreadable` or `large`: which way out it has.
    pub reason: String,
    /// The reason, as a clause.
    pub why: String,
    /// The name it is still saved under, where it was moved or renamed.
    pub was: Option<String>,
    /// Since when it is held back, in seconds since the epoch; `null` where no save met it yet.
    pub since: Option<u32>,
    /// Every value in it that looks like a secret; empty for any reason but `value`.
    pub findings: Vec<SecretFound>,
    /// Its size and whether it can be included, for reason `large`; `null` for any other.
    #[specta(optional)]
    pub large: Option<LargeFile>,
}

/// One value in a held file that looks like a secret. Never the value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretFound {
    /// The line the value starts on; `null` for one read only through the file's escapes.
    pub line: Option<u32>,
    /// The kind of value, in the scan's words.
    pub kind: String,
    /// `definite` for a key's own format, `guess` for a name and a value.
    pub certainty: String,
    /// What the scan matched, with the value hidden (`token = ********`); `null` when there is
    /// nothing to show.
    pub shown: Option<String>,
    /// What names this value to *Not a secret*: good until purlis stops, and never the value.
    pub mark: String,
    /// Whether it looks random, as real keys do: *Not a secret* then asks once more.
    pub random: bool,
}

/// What *Not a secret*, *Remove the entry*, *Include* or *Ignore* came to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretSettled {
    /// `saved`: the file is saved. `more`: the value is marked, and another still holds the file
    /// back. `changed`: the file holds another value now, and nothing was marked. `clean`: it
    /// holds none now, and nothing was marked. `removed`: the entry is gone. `unpushed`: it was
    /// marked or removed and is committed here, and the push did not land. `unsaved`: it was
    /// marked or removed, and the save then failed. `refused`: nothing was marked or removed.
    /// For those three `lines` say why. *Include* has `saved`, `unpushed`, and `refused` or
    /// `unsaved` where nothing was included: `unsaved` once the file is no longer held back.
    /// *Ignore* has those two, `ignored` where the line in `.gitignore` is saved,
    /// `ignored-unsaved` where it waits for the next save, and `ignored-unpushed` where it is
    /// committed and the save after that stopped: `lines` say why.
    pub outcome: String,
    /// What the save said, in order. Never a value.
    pub lines: Vec<String>,
}

/// A new file held back for its size, and what the window says of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LargeFile {
    /// Its size, as a person reads one.
    pub size: String,
    /// Why *Include* is off: the project's forge would refuse the push; `null` where it is on.
    pub include_off: Option<String>,
}

/// The files the standing says are held back, for the window: `None` when there is none.
pub fn shown(
    root: &Path,
    held: &[planegit::HeldFile],
    since: &std::collections::HashMap<String, f64>,
) -> Option<Vec<SecretAt>> {
    (!held.is_empty()).then(|| {
        held.iter()
            .map(|one| SecretAt {
                path: one.path.clone(),
                reason: one.reason.word().to_owned(),
                why: one.reason.said(),
                was: one.was.clone(),
                since: since.get(&one.path).map(|at| seconds(*at)),
                large: match one.reason {
                    planegit::HeldFor::Large(size) => Some(LargeFile {
                        size: purlis_core::browserfiles::bytes_said(size),
                        include_off: planegit::heldacts::include_refused(root, size),
                    }),
                    _ => None,
                },
                findings: one
                    .found
                    .iter()
                    .map(|found| SecretFound {
                        line: found.line.and_then(|line| u32::try_from(line).ok()),
                        kind: found.kind.to_owned(),
                        certainty: found.certainty.word().to_owned(),
                        shown: found.shown.clone(),
                        mark: found.mark.clone(),
                        random: found.random,
                    })
                    .collect(),
            })
            .collect()
    })
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seconds(at: f64) -> u32 {
    at as u32
}

/// Whether what is committed here has not reached the remote it goes to: a push that failed, a
/// conflict, an open resolve. A project whose saves stop at the commit has nothing that waits.
fn stopped_short(standing: &planegit::Standing) -> bool {
    standing.blocked.is_some() || standing.push_failed.is_some()
}

/// [`mark_not_a_secret`], without a runtime.
fn mark(root: &Path, path: &str, mark: &str) -> SecretSettled {
    let has = |held: &[planegit::HeldFile]| {
        held.iter()
            .find(|one| one.path == path)
            .map(|one| one.found.iter().any(|found| found.mark == mark))
    };
    let answer = |outcome: &str, lines: Vec<String>| SecretSettled {
        outcome: outcome.to_owned(),
        lines,
    };
    // The project read now, not the reading the window drew.
    match has(&planegit::standing(root).held) {
        None => return answer("clean", Vec::new()),
        Some(false) => return answer("changed", Vec::new()),
        Some(true) => {}
    }
    let mut lines = Vec::new();
    // The person's own press, so its push confirms the remote, as Save's does.
    let pressed = crate::forgeaccounts::window_git(|| {
        gitcredential::confirmed_if(true, || {
            planegit::heldacts::not_a_secret(root, path, mark, &mut |line| {
                lines.push(line.to_string());
            })
        })
    });
    planegit::touch(root);
    let after = planegit::standing(root);
    answer(
        mark_outcome(pressed, has(&after.held), stopped_short(&after)),
        lines,
    )
}

/// What *Not a secret* came to. `pressed` is the core's answer: `None` where it added no entry,
/// and otherwise the save's code. `held` is the file now: `None` where it is not held back, and
/// otherwise whether it still holds the value pressed.
fn mark_outcome(pressed: Option<u8>, held: Option<bool>, stopped_short: bool) -> &'static str {
    let Some(code) = pressed else {
        return match held {
            Some(true) => "refused",
            Some(false) => "changed",
            None => "clean",
        };
    };
    match held {
        Some(true) => "refused",
        // A save that ends on another value of the file has marked this one all the same.
        Some(false) => "more",
        None if code != 0 => "unsaved",
        // A push that did not land leaves a save's code at 0: only the standing says so.
        None if stopped_short => "unpushed",
        None => "saved",
    }
}

/// [`remove_not_a_secret`], without a runtime.
fn take_back(root: &Path, id: &str) -> SecretSettled {
    let mut lines = Vec::new();
    let code = crate::forgeaccounts::window_git(|| {
        gitcredential::confirmed_if(true, || {
            planegit::heldacts::take_back(root, id, &mut |line| lines.push(line.to_string()))
        })
    });
    planegit::touch(root);
    let gone = !planegit::heldacts::marked_here(root)
        .iter()
        .any(|one| one.id == id);
    let outcome = match (code, gone) {
        (0, _) if stopped_short(&planegit::standing(root)) => "unpushed",
        (0, _) => "removed",
        (_, true) => "unsaved",
        _ => "refused",
    };
    SecretSettled {
        outcome: outcome.to_owned(),
        lines,
    }
}

/// [`include_large_file`], without a runtime.
fn include(root: &Path, path: &str) -> SecretSettled {
    let mut lines = Vec::new();
    // The person's own press, so its push confirms the remote, as Save's does.
    let code = crate::forgeaccounts::window_git(|| {
        gitcredential::confirmed_if(true, || {
            planegit::heldacts::include(root, path, &mut |line| lines.push(line.to_string()))
        })
    });
    planegit::touch(root);
    let after = planegit::standing(root);
    let outcome = match code {
        0 if stopped_short(&after) => "unpushed",
        0 => "saved",
        _ => not_done(&after, path),
    };
    SecretSettled {
        outcome: outcome.to_owned(),
        lines,
    }
}

/// [`ignore_large_file`], without a runtime.
fn ignore(root: &Path, path: &str) -> SecretSettled {
    use planegit::heldacts::IgnoreAnswer;
    let mut lines = Vec::new();
    let mut failed = false;
    let answer = crate::forgeaccounts::window_git(|| {
        gitcredential::confirmed_if(true, || {
            planegit::heldacts::ignore(root, path, &mut |line| {
                failed |= matches!(line, Say::Fail(_));
                lines.push(line.to_string());
            })
        })
    });
    planegit::touch(root);
    let after = planegit::standing(root);
    let outcome = match answer {
        // The line is committed either way: a save that stopped after it says so in `lines`.
        IgnoreAnswer::Saved if failed || stopped_short(&after) => "ignored-unpushed",
        IgnoreAnswer::Saved => "ignored",
        IgnoreAnswer::Unsaved => "ignored-unsaved",
        IgnoreAnswer::Refused => not_done(&after, path),
    };
    SecretSettled {
        outcome: outcome.to_owned(),
        lines,
    }
}

/// How an act on the file at `path` that did nothing ended: `refused` while the file has a Notice
/// to say why on, and `unsaved` where it is held back no more.
fn not_done(after: &planegit::Standing, path: &str) -> &'static str {
    if after.held.iter().any(|one| one.path == path) {
        "refused"
    } else {
        "unsaved"
    }
}

/// What starts your editor on the file `path` names among `held`, at its finding's line.
fn launch_of(
    root: &Path,
    held: &[planegit::HeldFile],
    path: &str,
    editor: YourEditor,
    var: &dyn Fn(&str) -> Option<String>,
) -> Result<Checked, String> {
    let (file, line) = planegit::blocked_file(root, held, path)?;
    // Held as the disk spells it from the project's folder, so what is launched is still the
    // file the finding named (#3185).
    let gone = || format!("{} is not a file of this project now", file.display());
    let within = std::fs::canonicalize(root).map_err(|_| gone())?;
    let resolved = std::fs::canonicalize(&file).map_err(|_| gone())?;
    Checked::new(&within, &resolved, editor.into(), line, var)
        .map_err(|refused| refused.to_string())
}

/// **Open the file** on a file the save holds back, in the Saving view: the file in your editor,
/// at the line it is held back for.
// Placed by the project's own standing, never a path the window made up, and handed to the
// editor as `open_harness_declaration` hands one. Not a doc comment past the first, because
// the generated bindings carry those.
#[tauri::command]
#[specta::specta]
pub async fn open_blocked_file(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
    editor: YourEditor,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt as _;
    let root = planes.held(&plane)?.root().to_path_buf();
    let launch = tauri::async_runtime::spawn_blocking(move || {
        // The standing read now, not the one the view drew: a file mended since is not opened
        // as a finding.
        let held = planegit::standing(&root).held;
        launch_of(&root, &held, &path, editor, &purlis_core::envvar::var)
    })
    .await
    .map_err(|err| format!("opening the file did not finish: {err}"))??;
    // Asked again right before the launch: still the file checked (#3185).
    match launch.launch().map_err(|refused| refused.to_string())? {
        Launch::Url(url) => app
            .opener()
            .open_url(&url, None::<&str>)
            .map_err(|e| format!("the system did not open {url}: {e}")),
        Launch::Program { program, args } => crate::piecefiles::started(program, args).await,
    }
}

/// **Not a secret**: lets one value through in one file, as the person's own act, and saves the
/// file. `mark` names the value the window showed; one that changed since is not marked.
// The window's alone (`WINDOW_ONLY`). On a blocking thread: it commits and pushes.
#[tauri::command]
#[specta::specta]
pub async fn mark_not_a_secret(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
    mark: String,
) -> Result<SecretSettled, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let done = crate::answer("mark_not_a_secret", "saving the file", move || {
        Ok(self::mark(&root, &path, &mark))
    })
    .await?;
    held.tree_moved();
    Ok(done)
}

/// **Include**: saves the new file at `path`, held back for its size, as the person's own act:
/// at once, alone and unchecked.
// The window's alone (`WINDOW_ONLY`). On a blocking thread: it commits and pushes.
#[tauri::command]
#[specta::specta]
pub async fn include_large_file(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
) -> Result<SecretSettled, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let done = crate::answer("include_large_file", "saving the file", move || {
        Ok(include(&root, &path))
    })
    .await?;
    held.tree_moved();
    Ok(done)
}

/// **Ignore**: leaves the new file at `path`, held back for its size, out of every save, by a
/// line in the project's `.gitignore`. The file stays on disk.
// The window's alone (`WINDOW_ONLY`). On a blocking thread: it commits and pushes.
#[tauri::command]
#[specta::specta]
pub async fn ignore_large_file(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    path: String,
) -> Result<SecretSettled, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let done = crate::answer("ignore_large_file", "ignoring the file", move || {
        Ok(ignore(&root, &path))
    })
    .await?;
    held.tree_moved();
    Ok(done)
}

/// **Remove the entry**: takes back a *Not a secret* of this machine's, by its `id`. What was
/// saved meanwhile stays in the project's history.
// The window's alone (`WINDOW_ONLY`). On a blocking thread: it commits and pushes.
#[tauri::command]
#[specta::specta]
pub async fn remove_not_a_secret(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
) -> Result<SecretSettled, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let done = crate::answer("remove_not_a_secret", "removing the entry", move || {
        Ok(take_back(&root, &id))
    })
    .await?;
    held.tree_moved();
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The core's answer says whether an entry was added: a file held for another value since is
    /// not a value marked.
    #[test]
    fn a_press_that_added_no_entry_is_never_reported_as_marked() {
        assert_eq!(mark_outcome(None, Some(false), false), "changed");
        assert_eq!(mark_outcome(None, Some(true), false), "refused");
        assert_eq!(mark_outcome(None, None, false), "clean");
        assert_eq!(mark_outcome(Some(0), Some(false), false), "more");
    }

    /// Every Rust file under `dir`, but for tests' own.
    fn sources(dir: &Path, into: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a folder").flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" && name != "target" {
                    sources(&path, into);
                }
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                into.push(path);
            }
        }
    }

    /// Whether `text`, its comments left out, has a way to one of the core's acts. The app has a
    /// `crate::heldacts` of its own, which is another thing.
    fn names_an_act(text: &str) -> bool {
        // Neither adds nor takes an entry: one reads what was marked, noting under the claim
        // what a commit holds, and one stops offering its way back.
        const HARMLESS: [&str; 2] = ["::marked_here(", "::forget("];
        let code: String = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .flat_map(str::split_whitespace)
            .collect();
        ["planegit::heldacts", "super::heldacts", "self::heldacts"]
            .iter()
            .flat_map(|module| code.split(module).skip(1))
            .any(|rest| !HARMLESS.iter().any(|harmless| rest.starts_with(harmless)))
            || code
                .split("planegit::{")
                .skip(1)
                .any(|rest| rest.split(';').next().unwrap_or(rest).contains("heldacts"))
    }

    #[test]
    fn a_way_to_an_act_is_seen_under_any_name_it_is_brought_in_by() {
        for way in [
            "planegit::heldacts::not_a_secret(root, path, mark, say)",
            "use purlis_core::planegit::heldacts::take_back;",
            "use purlis_core::planegit::heldacts::{self, marked_here};",
            "use purlis_core::planegit::heldacts as acts;",
            "use purlis_core::planegit::heldacts;",
            "use purlis_core::planegit::{Standing, heldacts};",
            "super::heldacts::remove_entry(root, path, fingerprint, say)",
            "planegit::heldacts::include(root, path, say)",
            "planegit::heldacts::ignore(root, path, say)",
        ] {
            assert!(names_an_act(way), "{way}");
        }
        for other in [
            "planegit::heldacts::marked_here(root)",
            "crate::heldacts::HeldActState::default()",
            "/// ([`super::heldacts::not_a_secret`]): opaque",
            "use purlis_core::planegit::{Standing, touch}; mod heldacts;",
        ] {
            assert!(!names_an_act(other), "{other}");
        }
    }

    /// Ruling 17 of #10573: a chat reaches the project through the CLI, purlis's tools, the hooks
    /// and the broker. None of their code names the acts, under any name they could be brought in
    /// by; this file alone does. What it wraps them in is its own, so nothing in the app can call
    /// that either.
    #[test]
    fn no_chat_has_a_way_to_an_answer_on_a_held_file() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .expect("the repo");
        let mut files = Vec::new();
        sources(&repo.join("crates"), &mut files);
        sources(&repo.join("app/src-tauri/src"), &mut files);
        assert!(files.len() > 100, "{} files", files.len());
        let naming: Vec<String> = files
            .iter()
            .filter(|path| names_an_act(&std::fs::read_to_string(path).expect("read")))
            .map(|path| {
                path.strip_prefix(&repo)
                    .expect("in the repo")
                    .display()
                    .to_string()
            })
            .collect();
        assert_eq!(naming, ["app/src-tauri/src/blockedsave.rs"]);
        for command in [
            "mark_not_a_secret",
            "include_large_file",
            "ignore_large_file",
            "remove_not_a_secret",
            "dismiss_not_a_secret",
        ] {
            assert!(
                purlis_session_protocol::ui::window_only(command),
                "{command}"
            );
        }
    }

    fn finding(path: &str, line: Option<usize>) -> planegit::HeldFile {
        planegit::HeldFile {
            path: path.to_owned(),
            reason: planegit::HeldFor::Value,
            found: vec![planegit::Finding {
                line,
                kind: "credential assignment",
                certainty: purlis_core::secretshape::Certainty::Guess,
                shown: Some("token = ********".to_owned()),
                mark: "a-mark".to_owned(),
                random: false,
            }],
            was: None,
        }
    }

    fn no_var(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn the_window_gets_each_finding_and_nothing_when_there_is_none() {
        let since = std::collections::HashMap::from([("notes/a.md".to_owned(), 1_800_000_000.5)]);
        let root = Path::new("/nowhere");
        assert_eq!(shown(root, &[], &since), None);
        let of = |path: &str, line: Option<u32>| SecretAt {
            path: path.into(),
            reason: "value".into(),
            why: "it looks like it holds a secret".into(),
            was: None,
            since: (path == "notes/a.md").then_some(1_800_000_000),
            findings: vec![SecretFound {
                line,
                kind: "credential assignment".into(),
                certainty: "guess".into(),
                shown: Some("token = ********".into()),
                mark: "a-mark".into(),
                random: false,
            }],
            large: None,
        };
        assert_eq!(
            shown(
                root,
                &[finding("notes/a.md", Some(5)), finding("b.json", None)],
                &since
            ),
            Some(vec![of("notes/a.md", Some(5)), of("b.json", None)])
        );
    }

    fn git(root: &Path, args: &[&str]) {
        let mut command = std::process::Command::new("git");
        command
            .arg("-C")
            .arg(root)
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid");
        let ran = purlis_core::forklock::output(&mut command).expect("git runs");
        assert!(ran.status.success(), "{args:?}");
    }

    /// A project of one commit whose saves stop at the commit, with a new file over 10 MB in it.
    fn with_a_large_file() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        // A save commits as the clone's own identity.
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.name", "t"]);
        git(root, &["config", "user.email", "t@example.invalid"]);
        std::fs::write(root.join("purlis.toml"), "[plane]\nmode = \"commit\"\n").expect("written");
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "one"]);
        let large = std::fs::File::create(root.join("dump.bin")).expect("made");
        large.set_len(11 << 20).expect("sized");
        let held = planegit::standing(root).held;
        assert_eq!(held.len(), 1, "the premise: it is held back");
        assert_eq!(held[0].reason, planegit::HeldFor::Large(11 << 20));
        dir
    }

    #[test]
    fn a_large_file_is_shown_with_its_size_and_whether_it_can_be_included() {
        let dir = with_a_large_file();
        let of = |size: u64| {
            let held = [planegit::HeldFile {
                path: "dump.bin".to_owned(),
                reason: planegit::HeldFor::Large(size),
                found: Vec::new(),
                was: None,
            }];
            let all = shown(dir.path(), &held, &std::collections::HashMap::new());
            all.expect("one is held")[0].large.clone().expect("a size")
        };
        assert_eq!(of(11 << 20).size, "11.0 MB");
        assert_eq!(of(212 << 20).include_off, None, "no forge to refuse it");
        git(
            dir.path(),
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/acme/plane.git",
            ],
        );
        assert_eq!(of(11 << 20).include_off, None);
        let off = of(212 << 20).include_off.expect("GitHub refuses it");
        assert!(off.contains("GitHub takes no file over 100 MB"), "{off}");
    }

    #[test]
    fn include_saves_the_file_and_a_second_press_says_why_it_did_nothing() {
        let dir = with_a_large_file();
        let done = include(dir.path(), "dump.bin");
        assert_eq!(done.outcome, "saved", "{:?}", done.lines);
        git(dir.path(), &["cat-file", "-e", "HEAD:dump.bin"]);

        let again = include(dir.path(), "dump.bin");
        assert_eq!(again.outcome, "unsaved");
        assert!(!again.lines.is_empty(), "it says why");
    }

    #[test]
    fn ignore_says_whether_its_line_is_saved_or_waits() {
        let dir = with_a_large_file();
        let done = ignore(dir.path(), "dump.bin");
        assert_eq!(done.outcome, "ignored", "{:?}", done.lines);
        assert!(planegit::standing(dir.path()).held.is_empty());
        assert!(dir.path().join("dump.bin").exists(), "it stays on disk");

        let other = with_a_large_file();
        std::fs::write(other.path().join(".gitignore"), "*.log\n").expect("written");
        let done = ignore(other.path(), "dump.bin");
        assert_eq!(done.outcome, "ignored-unsaved", "{:?}", done.lines);
        assert!(planegit::standing(other.path()).held.is_empty());
    }

    /// A project whose saves push to a remote that refuses every push with the hook `hook`, with a
    /// new file over 10 MB in it.
    #[cfg(unix)]
    fn whose_remote_refuses(hook: &str) -> (tempfile::TempDir, tempfile::TempDir) {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = with_a_large_file();
        let root = dir.path();
        let forge = tempfile::tempdir().expect("a directory");
        let far = forge.path().join("acme/plane.git");
        std::fs::create_dir_all(&far).expect("made");
        git(&far, &["init", "-q", "--bare", "-b", "main"]);
        std::fs::write(root.join("purlis.toml"), "[plane]\nmode = \"push\"\n").expect("written");
        git(root, &["commit", "-q", "-am", "two"]);
        // A save pushes to a forge alone, over HTTPS, which this clone's git takes to the folder.
        let origin = "git@github.com:acme/plane.git";
        git(root, &["remote", "add", "origin", origin]);
        let folder = format!("url.file://{}/acme/.insteadOf", forge.path().display());
        git(root, &["config", &folder, "https://github.com/acme/"]);
        let there = far.to_str().expect("a path");
        git(root, &["push", "-q", there, "HEAD:refs/heads/main"]);
        git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let refuses = far.join("hooks").join(hook);
        std::fs::create_dir_all(far.join("hooks")).expect("made");
        std::fs::write(&refuses, "#!/bin/sh\nexit 1\n").expect("written");
        std::fs::set_permissions(&refuses, std::fs::Permissions::from_mode(0o755)).expect("set");
        (dir, forge)
    }

    /// The line is committed here, and nothing says it is saved.
    #[cfg(unix)]
    #[test]
    fn ignore_whose_push_is_refused_is_not_said_to_be_saved() {
        let (dir, _forge) = whose_remote_refuses("update");
        let root = dir.path();

        let done = ignore(root, "dump.bin");

        assert_eq!(done.outcome, "ignored-unpushed", "{:?}", done.lines);
        git(root, &["cat-file", "-e", "HEAD:.gitignore"]);
        let after = planegit::standing(root);
        assert!(after.held.is_empty());
        assert!(after.push_failed.is_some(), "the premise: it was pushed");
    }

    /// Read as a protected branch, whose own branch the remote refuses too: the standing names no
    /// failed push then, and only what the save said does.
    #[cfg(unix)]
    #[test]
    fn ignore_whose_branch_is_refused_too_is_not_said_to_be_saved() {
        let (dir, _forge) = whose_remote_refuses("pre-receive");
        let root = dir.path();

        let done = ignore(root, "dump.bin");

        assert_eq!(done.outcome, "ignored-unpushed", "{:?}", done.lines);
        git(root, &["cat-file", "-e", "HEAD:.gitignore"]);
        assert!(
            done.lines.iter().any(|line| line.contains("also failed")),
            "the premise: the branch was pushed too: {:?}",
            done.lines
        );
        assert!(planegit::standing(root).push_failed.is_none());
    }

    #[test]
    fn an_answer_refused_while_the_file_is_still_held_is_said_on_it() {
        let dir = with_a_large_file();
        let root = dir.path();
        // Something else is staged, so the file cannot be committed alone.
        std::fs::write(root.join("staged.md"), "x\n").expect("written");
        git(root, &["add", "staged.md"]);
        let done = include(root, "dump.bin");
        assert_eq!(done.outcome, "refused", "{:?}", done.lines);
        assert!(!done.lines.is_empty(), "it says why");
    }

    #[test]
    fn open_the_file_opens_a_finding_at_its_line_and_no_other_path() {
        let dir = tempfile::tempdir().expect("a directory");
        std::fs::create_dir_all(dir.path().join("notes")).expect("a folder");
        std::fs::write(dir.path().join("notes/a.md"), "x\n").expect("written");
        std::fs::write(dir.path().join("notes/other.md"), "x\n").expect("written");
        let secrets = [finding("notes/a.md", Some(5))];

        let launch = launch_of(dir.path(), &secrets, "notes/a.md", YourEditor::Zed, &no_var)
            .and_then(|checked| checked.launch().map_err(|refused| refused.to_string()));
        match launch {
            Ok(Launch::Url(url)) => {
                assert!(url.starts_with("zed://file"), "{url}");
                assert!(url.ends_with("notes/a.md:5:1"), "{url}");
            }
            other => panic!("{other:?}"),
        }
        for not_a_finding in ["notes/other.md", "../outside.md", "/etc/hosts"] {
            let refused = launch_of(
                dir.path(),
                &secrets,
                not_a_finding,
                YourEditor::Zed,
                &no_var,
            )
            .unwrap_err();
            assert!(
                refused.contains("only a file the save holds back"),
                "{refused}"
            );
        }
    }
}
