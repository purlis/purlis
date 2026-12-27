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
//! **Not a secret and Remove the entry are the person's alone** (ADR 0141, #10580), and so the
//! window's: no chat's tool, command or link has a way to either, which
//! `no_chat_has_a_way_to_not_a_secret` holds. The press names the value the window drew by its
//! mark, never by its place, so a value that changed since is not the one let through.

use std::path::Path;

use purlis_core::planegit;
use purlis_core::youreditor::{Checked, Launch};

use crate::piecefiles::YourEditor;
use crate::planes::{PlaneId, Planes};

/// One changed file the next save would hold back, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretAt {
    /// From the top of the project.
    pub path: String,
    /// `value`, `allowlist`, `link`, `outside` or `unreadable`: which way out it has.
    pub reason: String,
    /// The reason, as a clause.
    pub why: String,
    /// The name it is still saved under, where it was moved or renamed.
    pub was: Option<String>,
    /// Since when it is held back, in seconds since the epoch; `null` where no save met it yet.
    pub since: Option<u32>,
    /// Every value in it that looks like a secret; empty for any reason but `value`.
    pub findings: Vec<SecretFound>,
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

/// A value marked *Not a secret* from this machine, whose entry still stands.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretMarked {
    /// The file it is in, from the top of the project.
    pub path: String,
    /// What names it to *Remove the entry*.
    pub id: String,
    /// When it was marked, in seconds since the epoch.
    pub at: u32,
}

/// What *Not a secret* or *Remove the entry* came to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretSettled {
    /// `saved`: the file is saved. `more`: the value is marked, and another still holds the file
    /// back. `changed`: the file holds another value now, and nothing was marked. `clean`: it
    /// holds none now, and nothing was marked. `removed`: the entry is gone. `unsaved`: it was
    /// marked or removed, and the save or its push then failed. `refused`: nothing was marked or
    /// removed. For those two `lines` say why.
    pub outcome: String,
    /// What the save said, in order. Never a value.
    pub lines: Vec<String>,
}

/// The files the standing says are held back, for the window: `None` when there is none.
pub fn shown(
    held: &[planegit::HeldFile],
    since: &std::collections::HashMap<String, f64>,
) -> Option<Vec<SecretAt>> {
    (!held.is_empty()).then(|| {
        held.iter()
            .map(|one| SecretAt {
                path: one.path.clone(),
                reason: one.reason.word().to_owned(),
                why: one.reason.said().to_owned(),
                was: one.was.clone(),
                since: since.get(&one.path).map(|at| seconds(*at)),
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

/// The values marked from this machine, for the window: `None` when there is none.
pub fn marked(root: &Path) -> Option<Vec<SecretMarked>> {
    let all = planegit::heldacts::marked_here(root);
    (!all.is_empty()).then(|| {
        all.into_iter()
            .map(|one| SecretMarked {
                path: one.path,
                id: one.id,
                at: u32::try_from(one.at).unwrap_or(u32::MAX),
            })
            .collect()
    })
}

/// [`mark_not_a_secret`], without a runtime.
pub fn mark(root: &Path, path: &str, mark: &str) -> SecretSettled {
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
    let code = crate::forgeaccounts::window_git(|| {
        planegit::heldacts::not_a_secret(root, path, mark, &mut |line| lines.push(line.to_string()))
    });
    planegit::touch(root);
    // A save that ends on another value of the file has marked this one all the same.
    match has(&planegit::standing(root).held) {
        Some(true) => answer("refused", lines),
        Some(false) => answer("more", lines),
        None if code == 0 => answer("saved", lines),
        // Marked, and the save or its push then failed: the lines say what did.
        None => answer("unsaved", lines),
    }
}

/// [`remove_not_a_secret`], without a runtime.
pub fn take_back(root: &Path, id: &str) -> SecretSettled {
    let mut lines = Vec::new();
    let code = crate::forgeaccounts::window_git(|| {
        planegit::heldacts::take_back(root, id, &mut |line| lines.push(line.to_string()))
    });
    planegit::touch(root);
    let gone = !planegit::heldacts::marked_here(root)
        .iter()
        .any(|one| one.id == id);
    let outcome = match (code, gone) {
        (0, _) => "removed",
        (_, true) => "unsaved",
        _ => "refused",
    };
    SecretSettled {
        outcome: outcome.to_owned(),
        lines,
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
    let done = tauri::async_runtime::spawn_blocking(move || self::mark(&root, &path, &mark))
        .await
        .map_err(|err| format!("it did not finish: {err}"))?;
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
    let done = tauri::async_runtime::spawn_blocking(move || take_back(&root, &id))
        .await
        .map_err(|err| format!("it did not finish: {err}"))?;
    held.tree_moved();
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Ruling 17 of #10573: a chat reaches the project through the CLI, purlis's tools, the hooks
    /// and the broker. None of their code names the acts; this file alone does.
    #[test]
    fn no_chat_has_a_way_to_not_a_secret() {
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
            .filter(|path| {
                let text = std::fs::read_to_string(path).expect("read");
                [
                    "heldacts::not_a_secret(",
                    "heldacts::take_back(",
                    "heldacts::remove_entry(",
                ]
                .iter()
                .any(|act| text.contains(act))
                    || text.contains("planegit::heldacts::{")
            })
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
        assert_eq!(shown(&[], &since), None);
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
        };
        assert_eq!(
            shown(
                &[finding("notes/a.md", Some(5)), finding("b.json", None)],
                &since
            ),
            Some(vec![of("notes/a.md", Some(5)), of("b.json", None)])
        );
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
