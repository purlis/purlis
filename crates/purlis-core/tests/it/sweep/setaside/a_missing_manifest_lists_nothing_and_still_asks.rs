// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-111: a missing manifest lists nothing, and the question still asks** (design §3.4): with
//! `<mark>.manifest` gone, and with one that is not the one its mark names, **Delete it…** says
//! it cannot tell, and deletes only on the yes to what it showed.

use purlis_core::sweep::SetAsideWhy;
use purlis_core::sweep::setaside::Stop;

use super::{aside_in, on_disk};

#[test]
fn a_missing_manifest_lists_nothing_and_still_asks() {
    purlis_core::unsteered!();
    for corrupted in [false, true] {
        let at = aside_in(SetAsideWhy::ChangedAfterRemoval, on_disk);
        std::fs::write(at.entry().join("late.md"), "new work\n").unwrap();
        let trash = at.bench.state.join("trash");
        let manifest = trash.join(format!("{}.manifest", at.mark.id));
        assert!(manifest.is_file());
        if corrupted {
            let mut text = std::fs::read_to_string(&manifest).unwrap();
            text.push_str(
                "{\"p\":\"late.md\",\"k\":\"f\",\"s\":1,\"i\":1,\"c\":\"1\",\"m\":\"1\"}\n",
            );
            std::fs::write(&manifest, text).unwrap();
        } else {
            std::fs::remove_file(&manifest).unwrap();
        }

        let asked = at.asked();

        assert_eq!(asked.changed, [] as [String; 0], "corrupted {corrupted}");
        assert_eq!(asked.more, 0, "corrupted {corrupted}");
        assert_eq!(asked.said, Some("purlis cannot tell what changed in it"));

        // Without what the question gave, nothing is deleted.
        for seen in ["", "sha256:0"] {
            assert_eq!(at.delete(seen), Err(Stop::Changed), "{seen:?}");
        }
        assert!(at.entry().join("README.md").is_file());
        assert!(at.entry().join("late.md").is_file());

        // With it, the person's yes deletes it.
        assert_eq!(at.delete(&asked.seen), Ok(()), "corrupted {corrupted}");
        assert!(!at.entry().exists());
    }
}
