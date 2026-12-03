// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-120, B-2: the Explorer's Remove of a folder set aside says where it is** (design §7.1):
//! with the trash path on, a write between M0 and M1 and a rename back that fails leave the
//! folder set aside in the trash. Until F2.1 gives the Explorer a set-aside row, its error line
//! carries the set-aside sentence for the why, with the entry's path, word for word.

use super::super::manifest::plane_and_folder;
use super::the_explorer_s_remove_says_why_it_could_not_remove::removed_from_the_explorer;
use super::{Bench, Scripted};

#[test]
fn the_explorer_s_remove_of_a_set_aside_folder_says_where_it_is() {
    purlis_core::unsteered!();
    let (f, done) = plane_and_folder("done");
    let rename = Scripted::default()
        .after(|entry| std::fs::write(entry.join("late.md"), "new work\n").unwrap())
        .back_fails();
    let bench = Bench::new(&f, rename);

    let said = removed_from_the_explorer(&f, "done", &bench);

    let marks: Vec<_> = std::fs::read_dir(bench.state.join("trash"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.path())
        .collect();
    assert_eq!(marks.len(), 1, "one mark folder in the trash: {said:?}");
    let entry = marks[0].join("done");
    assert!(entry.join("late.md").is_file(), "the entry stands");
    assert!(!done.exists());
    assert_eq!(
        said,
        Err(format!(
            "purlis moved this folder aside and could not finish: purlis may not change it: \
             Permission denied (os error 13). It is at `{}`.",
            entry.display()
        ))
    );
}
