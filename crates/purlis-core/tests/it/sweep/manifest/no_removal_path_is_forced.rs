// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-577: no removal purlis makes by itself, and no bulk removal, is forced; nothing removed
//! is archived** (design §3.4, §8.1; D2.8, D2.11): no sweep, tidy, prune or Remove N path hands
//! git `--force` or asks `worktree::remove` to force; a folder with one uncommitted file
//! survives every trigger in `Mode::Auto`; and once a removal ends, neither trash place nor
//! anywhere else holds its folder's files.

use std::path::Path;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::sweep::{Memory, Mode, Scope, Trigger};

use super::super::{How, swept_as};
use super::{every_path, folder, plane_and_folder};

/// The source of the crate's `src/<path>`.
fn source(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(path)).unwrap()
}

/// Every `fn` of `text` whose name starts with `prefix`, whole, up to its closing line.
fn functions(text: &str, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(&format!("fn {prefix}")) {
        let end = text[at..].find("\n}\n").map_or(text.len(), |end| at + end);
        found.push(text[at..end].to_owned());
    }
    found
}

/// Each call of `worktree::remove(` in `text` whose force argument (its fifth) is not `false`.
fn forced_calls(text: &str) -> Vec<String> {
    let mut forced = Vec::new();
    for (at, call) in text.match_indices("worktree::remove(") {
        let args = &text[at + call.len()..];
        let mut depth = 0;
        let end = args
            .char_indices()
            .find(|(_, c)| {
                match c {
                    '(' => depth += 1,
                    ')' if depth == 0 => return true,
                    ')' => depth -= 1,
                    _ => {}
                }
                false
            })
            .map_or(args.len(), |(end, _)| end);
        let parts: Vec<&str> = args[..end].split(',').map(str::trim).collect();
        if parts.get(4) != Some(&"false") {
            forced.push(args[..end].to_owned());
        }
    }
    forced
}

#[test]
fn no_removal_path_is_forced() {
    purlis_core::unsteered!();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sweep");
    let mut paths: Vec<String> = vec!["sweep.rs".into(), "prune.rs".into()];
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".rs") {
            paths.push(format!("sweep/{name}"));
        }
    }
    let mut texts: Vec<(String, String)> = paths.iter().map(|p| (p.clone(), source(p))).collect();
    // The tidies: at a chat's close, a task's Merge and a project's open.
    let place = source("dispatchplace.rs");
    for tidy in functions(&place, "tidy") {
        texts.push(("dispatchplace.rs's tidy".into(), tidy));
    }
    assert!(texts.len() > 10, "{paths:?}");
    let mut wrong = Vec::new();
    for (path, text) in &texts {
        for flag in [
            "\"--force\"",
            "\"-f\"",
            "\"-ff\"",
            "\"--force=",
            "force: true",
        ] {
            if text.contains(flag) {
                wrong.push(format!("{path} names {flag}"));
            }
        }
        for call in forced_calls(text) {
            wrong.push(format!("{path} forces worktree::remove({call})"));
        }
    }
    // The check sees a forced call where there is one.
    assert_eq!(
        forced_calls("worktree::remove(a, b, c, d, true, false)").len(),
        1
    );
    assert!(forced_calls("worktree::remove(a, b, c, d, false, true)").is_empty());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_uncommitted_file_survives_every_trigger() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    std::fs::write(done.join("draft.md"), "the person's own, not committed\n").unwrap();
    let mut wrong = Vec::new();
    // The control: the same run removes a clean folder beside it, so Auto does remove here.
    let clean = super::super::cut(&f.plane, &f.ws, &f.repo, "clean");
    let records = Memory::new().unwrap();
    let how = How {
        trigger: Trigger::Timer,
        mounts: None,
        trash: None,
    };
    let scope = Scope::Folders(vec![folder(&f, "clean")]);
    let (swept, said) = swept_as(
        &f.plane,
        scope,
        Mode::Auto,
        &records,
        &OpenChats::nobody,
        &how,
    );
    assert!(
        !clean.exists(),
        "Auto removed nothing here: {said:?}\n{swept:?}"
    );
    for trigger in [
        Trigger::PrMergeSeen(7),
        Trigger::ChatClosed,
        Trigger::ProjectOpened,
        Trigger::Timer,
        Trigger::You,
        Trigger::Prune,
        Trigger::FirstSweep,
        Trigger::SettingChanged,
        Trigger::DiskWait,
    ] {
        let records = Memory::new().unwrap();
        let how = How {
            trigger,
            mounts: None,
            trash: None,
        };
        let scope = Scope::Folders(vec![folder(&f, "done")]);
        let (swept, said) = swept_as(
            &f.plane,
            scope,
            Mode::Auto,
            &records,
            &OpenChats::nobody,
            &how,
        );
        if !done.join("draft.md").is_file() || !swept.removed.is_empty() {
            wrong.push(format!("{trigger:?}: {said:?}\n{swept:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_removed_folder_s_files_exist_nowhere() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    // Disposable output only: the folder is finished, and goes.
    std::fs::create_dir_all(done.join("__pycache__")).unwrap();
    std::fs::write(done.join("__pycache__/only-here-7f3a"), "built\n").unwrap();
    let now = "2026-11-29T09:00:00Z".parse().unwrap();
    purlis_core::prune::records_for(&f.plane, false, false, now).expect("the state is made");
    let state = purlis_core::appstate::dir(&f.plane).expect("made");
    let records = purlis_core::sweep::intent::StateRecords::at(&state);
    let how = How {
        trigger: Trigger::You,
        mounts: None,
        trash: None,
    };
    let scope = Scope::Folders(vec![folder(&f, "done")]);
    let (swept, said) = swept_as(
        &f.plane,
        scope,
        super::super::removal::you(),
        &records,
        &OpenChats::nobody,
        &how,
    );
    assert!(!done.exists(), "{said:?}\n{swept:?}");
    assert_eq!(swept.removed.len(), 1, "{said:?}\n{swept:?}");
    // Nowhere: not in either trash place, not anywhere under the project or its app state.
    let project_trash = purlis_core::names::STATE_DIR
        .dir_in(&f.plane)
        .path()
        .join("trash");
    for root in [
        state.join("trash"),
        project_trash,
        f.plane.clone(),
        state.clone(),
    ] {
        let held: Vec<String> = every_path(&root)
            .into_iter()
            .filter(|path| {
                path.ends_with("only-here-7f3a")
                    || (path.ends_with("README.md") && path.contains("done"))
            })
            .collect();
        assert!(held.is_empty(), "{} holds {held:?}", root.display());
    }
}
