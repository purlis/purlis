// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A walk held to what an `openat2` asks of it (#10408). What each case ends in is what
//! openat2(2) says; the tests under the wrap hold the same to the kernel's own answers.

use std::os::fd::IntoRawFd;
use std::os::unix::fs::symlink;
use std::path::Path;

use super::*;

const FREE: Resolve = Resolve {
    beneath: false,
    in_root: false,
    no_symlinks: false,
    no_magic_links: false,
    no_xdev: false,
};
const BENEATH: Resolve = Resolve {
    beneath: true,
    ..FREE
};
const IN_ROOT: Resolve = Resolve {
    in_root: true,
    ..FREE
};

/// `outside`, and beside it `top` with a folder, a file and links out of it and within it.
fn laid_out() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a folder");
    let base = dir.path().canonicalize().expect("its real path");
    let top = base.join("top");
    std::fs::create_dir_all(top.join("a/b")).expect("folders");
    std::fs::create_dir_all(top.join("outside")).expect("a folder");
    std::fs::write(base.join("outside"), "outside").expect("a file");
    std::fs::write(top.join("a/f"), "inside").expect("a file");
    symlink("../../outside", top.join("a/up")).expect("a link");
    symlink(base.join("outside"), top.join("a/absolute")).expect("a link");
    symlink("../a/f", top.join("a/within")).expect("a link");
    symlink("/a/f", top.join("a/from-root")).expect("a link");
    (dir, top)
}

/// Where a walk of `path` from the folder `from` ends, as its path below `from`'s parent, or why
/// it did not get there.
fn walked(from: &Path, path: &str, resolve: Resolve) -> Result<PathBuf, Errno> {
    let world = World::new().expect("the world");
    let me = nix::unistd::getpid().as_raw();
    let chat = Chat {
        tid: me,
        tgid: me,
        world: &world,
        resolve,
    };
    let folder = std::fs::File::open(from).expect("the folder").into_raw_fd();
    let found = chat.walk(folder, path.as_bytes(), true);
    let _ = nix::unistd::close(folder);
    let at = match found? {
        Found::There { fd, .. } => named(fd)?,
        Found::Missing { folder, name } => named_in(folder, &name)?,
    };
    let base = from.parent().unwrap_or(from);
    Ok(at.strip_prefix(base).unwrap_or(&at).to_path_buf())
}

#[test]
fn a_walk_held_beneath_its_start_never_leaves_it() {
    let (_dir, top) = laid_out();
    let absolute = top.join("a/f").display().to_string();
    for path in [
        "..",
        "../outside",
        "a/../../outside",
        "a/b/../../../outside",
        "a/up",
        "a/absolute",
        "a/from-root",
        absolute.as_str(),
        "/",
    ] {
        assert_eq!(walked(&top, path, BENEATH), Err(Errno::EXDEV), "{path}");
    }
    for (path, at) in [
        ("a/f", "top/a/f"),
        ("a/", "top/a"),
        ("a/b/..", "top/a"),
        ("a/b/../../a/f", "top/a/f"),
        ("a/within", "top/a/f"),
        ("a/new", "top/a/new"),
        (".", "top"),
    ] {
        assert_eq!(walked(&top, path, BENEATH), Ok(at.into()), "{path}");
    }
}

#[test]
fn a_walk_in_a_root_of_its_own_takes_its_start_for_the_root() {
    let (_dir, top) = laid_out();
    for (path, at) in [
        ("..", "top"),
        ("../../../a/f", "top/a/f"),
        ("/a/f", "top/a/f"),
        ("/", "top"),
        ("a/from-root", "top/a/f"),
        ("a/b/../../../../outside", "top/outside"),
        ("a/up", "top/outside"),
    ] {
        assert_eq!(walked(&top, path, IN_ROOT), Ok(at.into()), "{path}");
    }
}

/// Each folder a scoped walk came down through is a descriptor of the supervisor's, which serves
/// the whole chat with those it has.
#[test]
fn a_scoped_walk_goes_down_only_so_far_and_any_other_as_far_as_before() {
    let (_dir, top) = laid_out();
    let deep = "d/".repeat(MOST_ABOVE + 1);
    std::fs::create_dir_all(top.join(&deep)).expect("folders");
    let most = "d/".repeat(MOST_ABOVE - 1);
    for held in [BENEATH, IN_ROOT] {
        assert!(walked(&top, &most, held).is_ok());
        let too_deep = walked(&top, &format!("{deep}f"), held);
        assert_eq!(too_deep, Err(Errno::ENAMETOOLONG));
    }
    assert!(walked(&top, &format!("{deep}f"), FREE).is_ok());
}

#[test]
fn a_walk_that_takes_no_links_follows_none() {
    let (_dir, top) = laid_out();
    let none = Resolve {
        no_symlinks: true,
        ..FREE
    };
    assert_eq!(walked(&top, "a/within", none), Err(Errno::ELOOP));
    assert_eq!(walked(&top, "/proc/self/stat", none), Err(Errno::ELOOP));
    assert_eq!(walked(&top, "a/b/../f", none), Ok("top/a/f".into()));
}

/// A process's own working folder in `/proc`, which only the kernel follows.
#[test]
fn a_link_the_kernel_makes_is_not_followed_where_the_walk_forbids_it() {
    let (_dir, top) = laid_out();
    let none = Resolve {
        no_magic_links: true,
        ..FREE
    };
    assert_eq!(walked(&top, "a/within", none), Ok("top/a/f".into()));
    let world = World::new().expect("the world");
    let me = nix::unistd::getpid().as_raw();
    let own = std::fs::File::open(format!("/proc/{me}")).expect("this process's own folder");
    for (resolve, why) in [(none, Errno::ELOOP), (BENEATH, Errno::EXDEV)] {
        // Inside the sandbox as far as the walk can tell: the test's own parent stands for the
        // supervisor.
        let chat = Chat {
            tid: me,
            tgid: me,
            world: &World {
                root: nix::unistd::dup(&world.root).expect("the root"),
                supervisor: nix::unistd::getppid().as_raw(),
            },
            resolve,
        };
        let ended = chat.walk(own.as_raw_fd(), b"cwd", true).err();
        assert_eq!(ended, Some(why), "{resolve:?}");
    }
}

#[test]
fn a_walk_that_crosses_no_mount_stops_at_one() {
    let none = Resolve {
        no_xdev: true,
        ..FREE
    };
    let (_dir, top) = laid_out();
    assert_eq!(walked(&top, "a/f", none), Ok("top/a/f".into()));
    // Even where `/` is on the mount the walk started on: Linux 7.0 answers it so.
    assert_eq!(walked(&top, "a/from-root", none), Err(Errno::EXDEV));
    assert_eq!(
        walked(Path::new("/"), "proc/version", none),
        Err(Errno::EXDEV)
    );
    assert!(walked(Path::new("/"), "proc/version", FREE).is_ok());
}
