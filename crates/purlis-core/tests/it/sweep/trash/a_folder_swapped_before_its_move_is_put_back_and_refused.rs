// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **R-136: a folder swapped before its move is put back and refused.** The folder's identity is
//! read through its own descriptor, which is let go before the rename, and the rename goes by
//! name; so what landed in the trash is read again after it, `AT_SYMLINK_NOFOLLOW`, and anything
//! but the same directory (another device or inode, a link, a file) is renamed back where it
//! was, its mark folder taken away, and the move refused with the mismatch named.

use std::io;
use std::path::PathBuf;

use purlis_core::sweep::trash::{self, Refused, Rename};
use purlis_same_user::{HeldDirectory, PrivateDirectory};

use super::{WS, laid, mark, marks_in};

/// What a swap puts in the folder's place.
#[derive(Clone, Copy)]
enum Impostor {
    Folder,
    Link,
    File,
}

/// **A rename that swaps the folder for an impostor first**, as another process could between
/// the identity read and the rename: the folder goes to `aside`, the impostor takes its name.
struct Swaps {
    aside: PathBuf,
    impostor: Impostor,
}

impl Rename for Swaps {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        let at = from.path().join(name);
        std::fs::rename(&at, &self.aside)?;
        match self.impostor {
            Impostor::Folder => {
                std::fs::create_dir(&at)?;
                std::fs::write(at.join("impostor"), "")?;
            }
            Impostor::Link => std::os::unix::fs::symlink(&self.aside, &at)?,
            Impostor::File => std::fs::write(&at, "impostor")?,
        }
        trash::OnDisk.rename(from, name, into, to)
    }
}

#[test]
fn a_folder_swapped_before_its_move_is_put_back_and_refused() {
    purlis_core::unsteered!();

    for (n, impostor) in [Impostor::Folder, Impostor::Link, Impostor::File]
        .into_iter()
        .enumerate()
    {
        let l = laid();
        let folder = l.folder("api", "fix-a");
        let aside = l.plane.join("aside");
        let swaps = Swaps {
            aside: aside.clone(),
            impostor,
        };
        let answer = trash::move_in(&l.places(), WS, &folder, mark(n as u64), &swaps);
        let Err(Refused::Swapped { path, why }) = &answer else {
            panic!("case {n}: {answer:?}");
        };
        assert_eq!(path, &folder.display().to_string(), "case {n}");
        assert!(why.contains("not the folder"), "case {n}: {why}");
        // The impostor is back where it was, and nothing of the move is left in the trash.
        assert!(
            std::fs::symlink_metadata(&folder).is_ok(),
            "case {n}: the impostor was not put back"
        );
        match impostor {
            Impostor::Folder => assert!(folder.join("impostor").is_file(), "case {n}"),
            Impostor::Link => assert!(folder.is_symlink(), "case {n}"),
            Impostor::File => assert_eq!(std::fs::read_to_string(&folder).unwrap(), "impostor"),
        }
        assert!(
            marks_in(&l.state.join("trash")).is_empty(),
            "case {n}: a mark folder was left"
        );
        // The folder itself, moved aside by the swap, is untouched.
        assert_eq!(
            std::fs::read_to_string(aside.join("notes.md")).unwrap(),
            "fix-a\n",
            "case {n}"
        );
    }
}
