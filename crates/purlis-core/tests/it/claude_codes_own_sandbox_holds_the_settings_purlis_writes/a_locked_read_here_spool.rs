// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat at the floor can lock of the read-here spool, and the app's repair of it** (#10395):
//! the locks themselves, put on by this user, with no Claude Code run. Here, and not with the spool's
//! own tests, since the merge queue runs this module on macOS, which alone has such flags and access
//! lists, and runs none of the core's unit tests there.

use std::path::{Path, PathBuf};

use purlis_core::hookwire::{ChatToken, VaultReadHereAsk, spool};
use purlis_core::secrets::readherespool::{self, Heard};
use purlis_core::skillspan::PromptSalt;

/// The lasting ids of two chats.
const SEVEN: &str = "01J9CHAT000000000000000007";
const EIGHT: &str = "01J9CHAT000000000000000008";

fn salt(of: &str) -> PromptSalt {
    PromptSalt::of_key(&of.repeat(32)).unwrap()
}

/// A project with a chat, its key issued and its folder made as its start makes it.
struct Project {
    /// The project's root, with the spool below it.
    dir: tempfile::TempDir,
    spool: PathBuf,
    /// The project's folder of the spool.
    project: PathBuf,
    /// The hook spool.
    keys: PathBuf,
    seven: ChatToken,
    sevens: PathBuf,
}

impl Project {
    fn new() -> Project {
        let dir = tempfile::tempdir().unwrap();
        let spool = dir.path().join("data/read-here");
        let keys = dir.path().join(".purlis/app/spool");
        std::fs::create_dir_all(dir.path().join(".purlis/app")).unwrap();
        let seven = ChatToken::from("7".repeat(64).as_str());
        spool::remember(&keys, 7, &seven).unwrap();
        let sevens = readherespool::ready(&spool, dir.path(), SEVEN, &salt("7a")).unwrap();
        readherespool::keep_started_as(&keys, &sevens, &salt("7a"), None, Some(7)).unwrap();
        Project {
            project: readherespool::project_in(&spool, dir.path()),
            dir,
            spool,
            keys,
            seven,
            sevens,
        }
    }

    /// The chat keeps a line in its folder.
    fn a_line_is_kept(&self) {
        let read = VaultReadHereAsk {
            chat: 7,
            vault: "team".into(),
            keys: vec!["TOKEN".into()],
        };
        readherespool::append(&self.sevens, &self.seven, &salt("7a"), &read).unwrap();
    }

    /// What the app's read finds.
    fn heard(&self) -> Vec<Heard> {
        let mut heard = Vec::new();
        readherespool::drain(&self.project, &self.keys, &mut |item| heard.push(item)).unwrap();
        heard
    }
}

/// Puts the access list entry `list` on `folder`, as a chat's own `chmod` does.
fn listed(folder: &Path, list: &str) {
    let mut chmod = std::process::Command::new("/bin/chmod");
    chmod.args(["+a", list]).arg(folder);
    let status = purlis_core::forklock::status(&mut chmod).unwrap();
    assert!(status.success(), "{list}");
}

/// #10395: a Claude Code chat at the sandbox's floor can shut the spool and the project's folder by
/// their mode, their flags and an access list, each alone and all at once. The app opens them again as
/// it next reads and as it next makes a chat's folder: the line kept there is read, and the new folder
/// opens.
#[test]
fn the_apps_own_folders_a_chat_locked_are_opened_again_by_the_next_read_and_the_next_start() {
    use nix::sys::stat::FileFlag;
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::fs::PermissionsExt;
    let no_look = "everyone deny list,search,add_file,add_subdirectory,delete_child,readattr,\
                   writeattr,readsecurity,writesecurity";
    let what_is_made = "everyone deny list,search,add_file,readattr,file_inherit,\
                        directory_inherit,only_inherit";
    let no_line_made = "everyone deny add_file,directory_inherit,only_inherit";
    let (none, held, appended) = (
        FileFlag::empty(),
        FileFlag::UF_IMMUTABLE,
        FileFlag::UF_APPEND,
    );
    let locks = [
        ("", 0o000, none),
        ("", 0o700, held),
        ("", 0o700, appended),
        ("everyone deny list", 0o700, none),
        (no_look, 0o700, none),
        (what_is_made, 0o700, none),
        (no_line_made, 0o700, none),
        (no_look, 0o000, held),
    ];
    // The list first, since a folder held by a flag takes none; and then by calls, since the system's
    // own programs look at the folder first, which a list may deny them.
    let lock = |folder: &Path, (list, mode, flags): (&str, u32, FileFlag)| {
        if !list.is_empty() {
            listed(folder, list);
        }
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
        nix::unistd::chflags(folder, flags).unwrap();
    };
    let project = Project::new();
    let mut start = 0_u8;
    for folder in [&project.project, &project.spool] {
        for with in locks {
            let what = format!("{} locked with {with:?}", folder.display());
            project.a_line_is_kept();
            lock(folder, with);
            let read = readherespool::drain(&project.project, &project.keys, &mut |_| {});
            assert_eq!(read.map(|read| read.claims).ok(), Some(1), "{what}");

            start += 1;
            lock(folder, with);
            let made = readherespool::ready(
                &project.spool,
                project.dir.path(),
                EIGHT,
                &salt(&format!("{start:02x}")),
            )
            .unwrap_or_else(|why| panic!("{what}: no later start's folder: {why}"));
            std::fs::write(made.join("x"), b"").unwrap_or_else(|why| panic!("{what}: {why}"));
            assert_eq!(std::fs::read_dir(&made).unwrap().count(), 1, "{what}");
            let now = std::fs::metadata(folder).unwrap();
            assert_eq!(now.permissions().mode() & 0o777, 0o700, "{what}");
            let flags = now.st_flags();
            assert_eq!(flags & (held | appended).bits(), 0, "{what}: still held");
        }
    }
}

/// #10395: an access list that denies only removing what the project's folder holds shuts no read, so
/// nothing shows it until a removal fails: it is taken off then, and both what is no chat's and an
/// ended chat's folder go.
#[test]
fn a_list_that_denies_only_removals_keeps_no_ended_chats_folder() {
    let project = Project::new();
    std::fs::write(project.project.join("planted"), b"").unwrap();
    listed(&project.project, "everyone deny delete_child");
    let heard = project.heard();
    assert_eq!(heard, [Heard::NoChats { count: 1, left: 0 }]);
    assert!(!project.project.join("planted").exists());

    listed(&project.project, "everyone deny delete_child");
    let sevens = readherespool::folders_of(&project.project, &project.keys, SEVEN).unwrap();
    readherespool::ended(&project.project, &project.keys, &sevens, &mut |_| {}).unwrap();
    assert!(!project.sevens.exists());
}

/// #10395: a name that can't be removed, one its owner flagged, is counted apart, so the log can say it
/// is the person's to remove.
#[test]
fn a_name_that_cannot_be_removed_is_counted_as_left() {
    use nix::sys::stat::FileFlag;
    let project = Project::new();
    let (held, plain) = (project.project.join("held"), project.project.join("plain"));
    for name in [&held, &plain] {
        std::fs::write(name, b"").unwrap();
    }
    nix::unistd::chflags(&held, FileFlag::UF_IMMUTABLE).unwrap();
    let heard = project.heard();
    nix::unistd::chflags(&held, FileFlag::empty()).unwrap();
    assert_eq!(heard, [Heard::NoChats { count: 2, left: 1 }]);
    assert!(held.exists() && !plain.exists());
}

/// The project's folder held locked, through each way macOS opens a folder, holds up neither a read nor
/// a clean-up: the app's own lock is on a file of its own.
#[test]
fn a_held_project_folder_holds_up_no_read_however_it_was_opened() {
    use rustix::fs::{FlockOperation, Mode, OFlags};
    // To read, for events alone (`O_EVTONLY`), and to search (`O_SEARCH`).
    for flags in [0, 0x8000, 0x4010_0000] {
        let project = Project::new();
        project.a_line_is_kept();
        let flags = OFlags::from_bits_retain(flags) | OFlags::CLOEXEC;
        let folder = rustix::fs::open(&project.project, flags, Mode::empty()).unwrap();
        rustix::fs::flock(&folder, FlockOperation::NonBlockingLockExclusive).unwrap();
        let read = readherespool::drain(&project.project, &project.keys, &mut |_| {});
        assert_eq!(read.unwrap().claims, 1, "{flags:?}");
        let sevens = readherespool::folders_of(&project.project, &project.keys, SEVEN).unwrap();
        readherespool::ended(&project.project, &project.keys, &sevens, &mut |_| {}).unwrap();
        assert!(!project.sevens.exists(), "{flags:?}");
        readherespool::left_behind(&project.project, &project.keys, &|_, _| true).unwrap();
    }
}
