// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The one loader of the dispatch records that name a chat and those above it (#10639).

use super::*;

/// A project whose chat `CHILD` was `PARENT`'s task, ended.
fn an_ended_child() -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = project();
    an_ended_task(&root, |_| {});
    (dir, root)
}

/// `record` as its file, whatever it says.
fn stored(root: &Path, record: &Record) {
    std::fs::write(
        dir(root).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(record).unwrap(),
    )
    .unwrap();
}

/// `many` more ended dispatches, of other chats, and the store's summary of them written.
fn seeded(root: &Path, many: usize) {
    let model = list(root).remove(0);
    for _ in 0..many {
        let mut other = model.clone();
        other.id = mint();
        other.asker.chat.id = Some(mint());
        other.worker.chat.id = Some(mint());
        other.ended = Some(other.started.clone());
        stored(root, &other);
    }
    let _ = ledger(root);
}

#[test]
fn an_ended_tasks_branch_is_taken_up_by_its_own_record_alone_however_many_there_are() {
    let (_d, root) = an_ended_child();
    seeded(&root, 300);
    let _ = reads::taken();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT));
    assert_eq!(reads::taken(), 1);
}

/// S7: a file of the store that cannot be opened may be the child's still running task, and says
/// nothing of it. So nothing is a link while one stands.
#[test]
fn a_record_file_that_cannot_be_opened_is_no_lineage() {
    let (_d, root) = an_ended_child();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT), "as it stands");
    let unopenable = dir(&root).join(format!("{}.json", mint()));
    std::fs::create_dir(&unopenable).unwrap();
    assert!(!lineage_allows(&root, PARENT, CHILD, CUT), "a folder");
    std::fs::remove_dir(&unopenable).unwrap();
    assert!(lineage_allows(&root, PARENT, CHILD, CUT), "gone again");

    #[cfg(unix)]
    {
        let elsewhere = root.join("elsewhere.json");
        std::fs::write(&elsewhere, "{}").unwrap();
        for to in [elsewhere, root.join("nowhere.json")] {
            std::os::unix::fs::symlink(&to, &unopenable).unwrap();
            assert!(!lineage_allows(&root, PARENT, CHILD, CUT), "{to:?}");
            std::fs::remove_file(&unopenable).unwrap();
        }
    }
}
