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
}

/// The files the standing says are held back, for the window: `None` when there is none.
pub fn shown(held: &[planegit::HeldFile]) -> Option<Vec<SecretAt>> {
    (!held.is_empty()).then(|| {
        held.iter()
            .map(|one| SecretAt {
                path: one.path.clone(),
                reason: one.reason.word().to_owned(),
                why: one.reason.said().to_owned(),
                was: one.was.clone(),
                findings: one
                    .found
                    .iter()
                    .map(|found| SecretFound {
                        line: found.line.and_then(|line| u32::try_from(line).ok()),
                        kind: found.kind.to_owned(),
                        certainty: found.certainty.word().to_owned(),
                        shown: found.shown.clone(),
                    })
                    .collect(),
            })
            .collect()
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(path: &str, line: Option<usize>) -> planegit::HeldFile {
        planegit::HeldFile {
            path: path.to_owned(),
            reason: planegit::HeldFor::Value,
            found: vec![planegit::Finding {
                line,
                kind: "credential assignment",
                certainty: purlis_core::secretshape::Certainty::Guess,
                shown: Some("token = ********".to_owned()),
                mark: String::new(),
            }],
            was: None,
        }
    }

    fn no_var(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn the_window_gets_each_finding_and_nothing_when_there_is_none() {
        assert_eq!(shown(&[]), None);
        let of = |path: &str, line: Option<u32>| SecretAt {
            path: path.into(),
            reason: "value".into(),
            why: "it looks like it holds a secret".into(),
            was: None,
            findings: vec![SecretFound {
                line,
                kind: "credential assignment".into(),
                certainty: "guess".into(),
                shown: Some("token = ********".into()),
            }],
        };
        assert_eq!(
            shown(&[finding("notes/a.md", Some(5)), finding("b.json", None)]),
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
