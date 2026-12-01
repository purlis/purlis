// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The Windows half's guarantees, each asked of Windows' own tools where one can answer
//! (`whoami`, `Get-Acl`, `icacls`, `Get-CimInstance`), so none is this crate's word about itself.

use super::*;
use crate::{
    A_PRIVATE_FILE_IS_AT_MOST, NotThisUser, Parents, admit_peer, inside_a_chat, private_directory,
    read_private_file, session_of,
};

fn ours() -> Uid {
    Uid::effective()
}

/// `BUILTIN\Users`: a real SID that is not this user.
fn other() -> Uid {
    Uid::parse("S-1-5-32-545").expect("a SID")
}

/// What a program printed, which must have exited 0.
fn ran(program: &str, args: &[&str]) -> String {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|err| panic!("{program} starts: {err}"));
    assert!(
        out.status.success(),
        "{program} {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn powershell(script: &str) -> String {
    ran(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

/// What Windows says of `path`'s security: its owner's SID, whether its DACL is protected from
/// its parent's, and each access rule as `Allow <SID>` or `Deny <SID>`.
#[derive(Debug, PartialEq)]
struct Acl {
    owner: String,
    protected: bool,
    rules: Vec<String>,
}

fn acl_of(path: &Path) -> Acl {
    let sid = "[System.Security.Principal.SecurityIdentifier]";
    let said = powershell(&format!(
        "$a = Get-Acl -LiteralPath {}; $a.GetOwner({sid}).Value; $a.AreAccessRulesProtected; \
         $a.GetAccessRules($true, $true, {sid}) | ForEach-Object {{ \"$($_.AccessControlType) $($_.IdentityReference.Value)\" }}",
        quoted(path)
    ));
    let mut lines = said.lines().map(str::trim).filter(|line| !line.is_empty());
    Acl {
        owner: lines.next().expect("an owner").to_owned(),
        protected: lines.next().expect("protected or not") == "True",
        rules: lines.map(str::to_owned).collect(),
    }
}

/// This user alone: owner, a protected DACL, and one rule, this user's.
fn alone() -> Acl {
    Acl {
        owner: ours().to_string(),
        protected: true,
        rules: vec![format!("Allow {}", ours())],
    }
}

fn grant(path: &Path, sid: &str, right: &str) {
    ran(
        "icacls",
        &[
            &path.display().to_string(),
            "/grant",
            &format!("*{sid}:{right}"),
        ],
    );
}

fn deny(path: &Path, sid: &str, right: &str) {
    ran(
        "icacls",
        &[
            &path.display().to_string(),
            "/deny",
            &format!("*{sid}:{right}"),
        ],
    );
}

/// `Everyone`.
const EVERYONE: &str = "S-1-1-0";

/// A file of this user's alone, written as purlis writes one.
fn private_file(dir: &Path, text: &str) -> PathBuf {
    let held = PrivateDirectory::open(&dir.join("held")).expect("a private directory");
    let _ = std::fs::remove_file(dir.join("held").join("secret"));
    held.create_file("secret", text.as_bytes()).expect("made");
    dir.join("held").join("secret")
}

// -- A user is a SID ------------------------------------------------------------------------

#[test]
fn this_process_s_user_is_the_sid_whoami_names() {
    let said = ran("whoami", &["/user", "/fo", "csv", "/nh"]);
    let sid = said
        .trim()
        .rsplit(',')
        .next()
        .expect("a SID column")
        .trim_matches('"');
    assert_eq!(ours().to_string(), sid);
    assert!(!ours().is_unmapped());
}

#[test]
fn a_sid_reads_and_writes_as_windows_spells_it() {
    for text in [
        "S-1-5-18",
        "S-1-5-32-544",
        "S-1-5-21-3623811015-3361044348-30300820-1013",
        "S-1-0-0",
        "S-1-0x123456789ABC-1",
    ] {
        let sid = Uid::parse(text).unwrap_or_else(|| panic!("{text} is a SID"));
        assert_eq!(sid.to_string(), text);
        assert_eq!(Uid::from_sid(sid.as_sid()), Some(sid));
    }
    for not in [
        "",
        "S-1",
        "S-1-x",
        "1-5-18",
        "S-1-5-18-",
        "S-1-5-1-2-3-4-5-6-7-8-9-10-11-12-13-14-15-16",
    ] {
        assert_eq!(Uid::parse(not), None, "{not:?}");
    }
    // Bytes that are not exactly one SID are no user.
    let sid = other();
    assert_eq!(Uid::from_sid(&sid.as_sid()[..sid.as_sid().len() - 1]), None);
    assert_eq!(Uid::from_sid(&[sid.as_sid(), &[0]].concat()), None);
    assert_eq!(Uid::from_sid(&[2, 0, 0, 0, 0, 0, 0, 5]), None);
}

#[test]
fn a_sid_that_names_nobody_in_particular_is_unmapped() {
    for nobody in ["S-1-0-0", "S-1-1-0", "S-1-3-0", "S-1-3-4", "S-1-5-7"] {
        assert!(Uid::parse(nobody).unwrap().is_unmapped(), "{nobody}");
    }
    for someone in ["S-1-5-18", "S-1-5-32-545", "S-1-5-7-1"] {
        assert!(!Uid::parse(someone).unwrap().is_unmapped(), "{someone}");
    }
    assert!(Uid::NOBODY.is_unmapped());
}

#[test]
fn a_peer_of_this_user_is_admitted_and_one_of_another_sid_refused() {
    assert!(admit_peer(Ok(ours()), ours()).is_ok());
    assert!(matches!(
        admit_peer(Ok(other()), ours()),
        Err(NotThisUser::OtherUid { .. })
    ));
    assert!(matches!(
        admit_peer(Err(io::Error::other("no")), ours()),
        Err(NotThisUser::Unidentified(_))
    ));
}

#[test]
fn an_unmapped_sid_is_refused_even_when_both_ends_are_it() {
    for nobody in [Uid::NOBODY, Uid::parse(EVERYONE).unwrap()] {
        assert!(matches!(
            admit_peer(Ok(nobody), nobody),
            Err(NotThisUser::Unmapped { .. })
        ));
        assert!(matches!(
            admit_peer(Ok(nobody), ours()),
            Err(NotThisUser::Unmapped { .. })
        ));
    }
}

// -- A private directory ---------------------------------------------------------------------

#[test]
fn a_private_directory_is_this_user_s_and_granted_to_this_user_alone() {
    let home = tempfile::tempdir().unwrap();
    let made = home.path().join("deep").join("made");
    private_directory(&made).unwrap();
    assert_eq!(acl_of(&made), alone());
}

#[test]
fn a_directory_open_to_others_is_closed_again() {
    let home = tempfile::tempdir().unwrap();
    let open = home.path().join("open");
    std::fs::create_dir(&open).unwrap();
    grant(&open, EVERYONE, "(OI)(CI)F");
    assert!(acl_of(&open).rules.contains(&format!("Allow {EVERYONE}")));

    private_directory(&open).unwrap();

    assert_eq!(acl_of(&open), alone());
}

#[test]
fn a_link_standing_in_for_a_private_directory_is_refused_and_its_target_untouched() {
    let home = tempfile::tempdir().unwrap();
    let target = home.path().join("target");
    std::fs::create_dir(&target).unwrap();
    grant(&target, EVERYONE, "(OI)(CI)F");
    let before = acl_of(&target);
    let junction = home.path().join("junction");
    ran(
        "cmd",
        &[
            "/c",
            "mklink",
            "/J",
            &junction.display().to_string(),
            &target.display().to_string(),
        ],
    );
    let symlink = home.path().join("symlink");
    std::os::windows::fs::symlink_dir(&target, &symlink).expect("a directory symlink");

    for link in [&junction, &symlink] {
        let refused = private_directory(link).unwrap_err();
        assert!(refused.to_string().contains("is a link"), "{refused}");
    }
    assert_eq!(acl_of(&target), before, "the target was changed");
}

#[test]
fn a_directory_another_sid_owns_is_refused_before_anything_is_changed() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("theirs");
    std::fs::create_dir(&dir).unwrap();
    grant(&dir, EVERYONE, "(OI)(CI)F");
    let before = acl_of(&dir);

    let refused = PrivateDirectory::open_of(&dir, other()).unwrap_err();

    assert!(refused.to_string().contains("is owned by"), "{refused}");
    assert_eq!(acl_of(&dir), before, "it was changed before it was refused");
    let refused = PrivateDirectory::open_of(&dir, Uid::NOBODY).unwrap_err();
    assert!(refused.to_string().contains("unmapped"), "{refused}");
}

#[test]
fn a_file_in_its_place_is_refused_as_a_private_directory() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("file");
    std::fs::write(&file, "").unwrap();
    assert!(private_directory(&file).is_err());
}

/// #992 on Windows: the directory that was checked stays where it was checked while it is held,
/// so what is written into it lands in it.
#[test]
fn a_held_directory_cannot_be_moved_aside_and_what_is_written_lands_in_it() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("credentials");
    let held = PrivateDirectory::open(&dir).unwrap();

    assert!(std::fs::rename(&dir, home.path().join("moved")).is_err());
    assert!(std::fs::remove_dir(&dir).is_err());
    held.replace_file("operator", b"held").unwrap();

    assert_eq!(std::fs::read(dir.join("operator")).unwrap(), b"held");
    drop(held);
    std::fs::rename(&dir, home.path().join("moved")).expect("free once let go");
}

#[test]
fn a_held_directory_s_parent_cannot_be_moved_either() {
    let home = tempfile::tempdir().unwrap();
    let parent = home.path().join("parent");
    let held = PrivateDirectory::open(&parent.join("credentials")).unwrap();

    assert!(std::fs::rename(&parent, home.path().join("moved")).is_err());

    drop(held);
}

#[test]
fn a_file_replaced_through_a_held_directory_is_replaced_whole_and_is_this_user_s_alone() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("credentials");
    let held = PrivateDirectory::open(&dir).unwrap();
    std::fs::write(dir.join("operator"), "old").unwrap();
    grant(&dir.join("operator"), EVERYONE, "F");

    held.replace_file("operator", b"new").unwrap();

    assert_eq!(std::fs::read(dir.join("operator")).unwrap(), b"new");
    assert_eq!(acl_of(&dir.join("operator")), alone());
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["operator"]);
    assert_eq!(held.path(), dir);
    assert_eq!(read_private_file(&dir.join("operator")).unwrap(), "new");
}

#[test]
fn a_file_made_once_is_never_made_again_or_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let held = PrivateDirectory::open(&dir.path().join("held")).unwrap();
    held.create_file("once", b"first").unwrap();
    let again = held.create_file("once", b"second").unwrap_err();
    assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
    let path = dir.path().join("held").join("once");
    assert_eq!(std::fs::read(&path).unwrap(), b"first");
    assert_eq!(acl_of(&path), alone());
}

#[test]
fn a_held_directory_writes_one_plain_name_only() {
    let home = tempfile::tempdir().unwrap();
    let held = PrivateDirectory::open(&home.path().join("credentials")).unwrap();
    for name in [
        "",
        ".",
        "..",
        "../out",
        "..\\out",
        "a/b",
        "a\\b",
        "nul\0",
        "C:out",
        "file:stream",
        "CON",
        "con",
        "NUL.txt",
        "aux.tar.gz",
        "COM1",
        "lpt9.log",
        "COM0",
        "lpt0.txt",
        "COM¹",
        "CONIN$",
        "a.",
        "a ",
        "a*",
        "a?",
        "a|b",
        "a<b",
        "a\"b",
        "tab\t",
    ] {
        assert!(held.replace_file(name, b"x").is_err(), "{name:?}");
        assert!(held.create_file(name, b"x").is_err(), "{name:?}");
    }
    assert!(!home.path().join("out").exists());
    assert_eq!(
        std::fs::read_dir(home.path().join("credentials"))
            .unwrap()
            .count(),
        0
    );
    for plain in [
        "operator",
        "my-repo.v2",
        "CONSOLE",
        "COM10",
        ".hidden",
        "a b",
    ] {
        assert_eq!(plain_name(plain).unwrap(), plain);
    }
}

#[test]
fn only_a_directory_this_call_made_for_this_user_is_taken_from_its_token_s_default_owner() {
    let admins = Uid::parse("S-1-5-32-544").unwrap();
    // Made just now, for this process's user, owned by what its token makes owner: taken.
    assert!(may_take(true, ours(), ours(), Some(admins), Some(admins)));
    // There already, whoever owns it: never.
    assert!(!may_take(false, ours(), ours(), Some(admins), Some(admins)));
    // For another user than this process's, owned by someone else, or by no one: never.
    assert!(!may_take(true, other(), ours(), Some(admins), Some(admins)));
    assert!(!may_take(true, ours(), ours(), Some(other()), Some(admins)));
    assert!(!may_take(true, ours(), ours(), None, None));
    assert!(!may_take(true, ours(), ours(), Some(admins), None));
}

#[test]
fn a_directory_already_there_owned_by_administrators_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("theirs");
    std::fs::create_dir(&dir).unwrap();
    ran(
        "icacls",
        &[&dir.display().to_string(), "/setowner", "*S-1-5-32-544"],
    );
    assert_eq!(acl_of(&dir).owner, "S-1-5-32-544");
    let refused = private_directory(&dir).unwrap_err();
    assert!(
        refused.to_string().contains("is owned by S-1-5-32-544"),
        "{refused}"
    );
}

#[test]
fn a_directory_another_handle_holds_cannot_be_opened_sharing_nothing() {
    // What keeps a directory this call made from being held by someone else from the moment it
    // was made until its access list is set: its first open shares nothing, and is refused
    // while any other handle reads, writes or deletes it.
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("made");
    std::fs::create_dir(&dir).unwrap();
    let theirs = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(BACKUP_SEMANTICS)
        .open(&dir)
        .unwrap();
    let alone = std::fs::OpenOptions::new()
        .access_mode(DIRECTORY_ACCESS)
        .share_mode(0)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(&dir);
    assert_eq!(alone.unwrap_err().raw_os_error(), Some(SHARING_VIOLATION));
    drop(theirs);
}

// -- A private file ---------------------------------------------------------------------------

#[test]
fn a_private_file_of_this_user_is_read() {
    let home = tempfile::tempdir().unwrap();
    let path = private_file(home.path(), "abc");
    assert_eq!(read_private_file(&path).unwrap(), "abc");
}

#[test]
fn a_file_made_the_ordinary_way_is_not_private() {
    // It takes its folder's access list, which lets the system and administrators in.
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("plain");
    std::fs::write(&path, "abc").unwrap();
    let refused = read_private_file(&path).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
}

#[test]
fn a_file_others_may_open_is_refused() {
    for (sid, right) in [
        (EVERYONE, "R"),
        (EVERYONE, "W"),
        ("S-1-5-32-545", "R"),
        ("S-1-5-11", "RX"),
        ("S-1-5-18", "F"),
    ] {
        let home = tempfile::tempdir().unwrap();
        let path = private_file(home.path(), "abc");
        grant(&path, sid, right);
        let refused = read_private_file(&path).unwrap_err();
        assert!(
            refused.to_string().contains(sid),
            "{sid}:{right} was read: {refused}"
        );
    }
}

#[test]
fn a_rule_that_denies_others_takes_nothing_from_a_private_file() {
    let home = tempfile::tempdir().unwrap();
    let path = private_file(home.path(), "abc");
    // Guests, which this user is not one of: a rule denying Everyone would deny this user too.
    deny(&path, "S-1-5-32-546", "W");
    assert_eq!(read_private_file(&path).unwrap(), "abc");
}

#[test]
fn a_private_file_longer_than_the_cap_is_refused_and_one_at_the_cap_is_read() {
    let home = tempfile::tempdir().unwrap();
    let cap = usize::try_from(A_PRIVATE_FILE_IS_AT_MOST).unwrap();
    let path = private_file(home.path(), &"a".repeat(cap));
    assert_eq!(read_private_file(&path).unwrap().len(), cap);

    let path = private_file(home.path(), &"a".repeat(cap + 1));
    let refused = read_private_file(&path).unwrap_err();
    assert!(refused.to_string().contains("longer than"), "{refused}");
}

#[test]
fn a_link_to_a_private_file_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let path = private_file(home.path(), "abc");
    let link = home.path().join("held").join("link");
    std::os::windows::fs::symlink_file(&path, &link).expect("a file symlink");
    let refused = read_private_file(&link).unwrap_err();
    assert!(refused.to_string().contains("is a link"), "{refused}");
}

#[test]
fn a_file_another_sid_owns_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let path = private_file(home.path(), "abc");
    let refused = read_private_file_of(&path, other(), A_PRIVATE_FILE_IS_AT_MOST).unwrap_err();
    assert!(refused.to_string().contains("is owned by"), "{refused}");
    assert!(read_private_file_of(&path, Uid::NOBODY, A_PRIVATE_FILE_IS_AT_MOST).is_err());
    assert!(
        read_private_file_of(
            &path,
            Uid::parse(EVERYONE).unwrap(),
            A_PRIVATE_FILE_IS_AT_MOST
        )
        .is_err()
    );
}

#[test]
fn a_directory_or_a_missing_path_is_not_a_private_file() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("held");
    PrivateDirectory::open(&dir).unwrap();
    assert!(read_private_file(&dir).is_err());
    assert!(read_private_file(&home.path().join("missing")).is_err());
    assert!(read_private_file(Path::new("NUL")).is_err());
}

// -- An access list, read as bytes -------------------------------------------------------------

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_ne_bytes()).collect()
}

/// An access list of `entries`, each `(kind, flags, mask, sid)`.
fn acl(entries: &[(u8, u8, u32, Uid)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, flags, mask, sid) in entries {
        body.extend_from_slice(&[*kind, *flags]);
        body.extend_from_slice(&((8 + sid.as_sid().len()) as u16).to_le_bytes());
        body.extend_from_slice(&mask.to_le_bytes());
        body.extend_from_slice(sid.as_sid());
    }
    let mut list = vec![ACL_REVISION, 0];
    list.extend_from_slice(&((8 + body.len()) as u16).to_le_bytes());
    list.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    list.extend_from_slice(&[0, 0]);
    list.extend(body);
    list
}

#[test]
fn the_access_list_made_for_this_user_grants_this_user_alone() {
    for inherited in [true, false] {
        let made = bytes(&private_acl(ours(), inherited));
        assert_eq!(
            made,
            acl(&[(ALLOWED, if inherited { 3 } else { 0 }, ALL_ACCESS, ours())])
        );
        assert_eq!(grants_only(Some(&made), ours()), Ok(()));
        assert!(grants_only(Some(&made), other()).is_err());
    }
}

#[test]
fn an_access_list_is_refused_for_what_it_grants_others_or_what_cannot_be_read() {
    // No list at all grants everyone everything.
    assert!(grants_only(None, ours()).unwrap_err().contains("everyone"));
    // Another SID allowed in, beside this user.
    let both = acl(&[(ALLOWED, 0, ALL_ACCESS, ours()), (ALLOWED, 0, 1, other())]);
    assert!(
        grants_only(Some(&both), ours())
            .unwrap_err()
            .contains("S-1-5-32-545")
    );
    // A kind of entry this check does not read (an allowed callback entry, 9).
    let callback = acl(&[(9, 0, ALL_ACCESS, other())]);
    assert!(grants_only(Some(&callback), ours()).is_err());
    // A list cut short, a count past its entries, an entry past the list.
    let whole = acl(&[(ALLOWED, 0, ALL_ACCESS, ours())]);
    assert!(grants_only(Some(&whole[..whole.len() - 1]), ours()).is_err());
    let mut counted = whole.clone();
    counted[4] = 2;
    assert!(grants_only(Some(&counted), ours()).is_err());
    let mut long = whole.clone();
    long[10] = 200;
    assert!(grants_only(Some(&long), ours()).is_err());
    assert!(grants_only(Some(&[]), ours()).is_err());
}

#[test]
fn an_entry_that_only_passes_down_denies_or_grants_nothing_is_passed_over() {
    let list = acl(&[
        (ALLOWED, 0, ALL_ACCESS, ours()),
        (
            ALLOWED,
            INHERIT_ONLY | INHERITED_BY_ALL_BELOW,
            ALL_ACCESS,
            other(),
        ),
        (DENIED, 0, ALL_ACCESS, other()),
        (ALLOWED, 0, 0, other()),
    ]);
    assert_eq!(grants_only(Some(&list), ours()), Ok(()));
    // An empty list lets nobody in, this user included: private, if useless.
    assert_eq!(grants_only(Some(&acl(&[])), ours()), Ok(()));
}

// -- A file's change time ----------------------------------------------------------------------

#[test]
fn a_file_s_change_time_moves_when_its_metadata_changes_though_its_data_does_not() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("tracked");
    std::fs::write(&path, "abc").unwrap();
    let first = change_time(&path).expect("a change time");
    assert_eq!(change_time(&path).unwrap(), first, "read twice, unchanged");
    // A change time is after 2020 and before the far future, in FILETIME ticks.
    assert!(time_of_filetime(first).is_some_and(
        |at| at > std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_577_836_800)
    ));
    std::thread::sleep(std::time::Duration::from_millis(50));
    // Only an attribute: the data and the write time stay as they were.
    let written = std::fs::metadata(&path).unwrap().modified().unwrap();
    grant(&path, EVERYONE, "R");
    let changed = change_time(&path).unwrap();
    assert!(changed > first, "{changed} after {first}");
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        written
    );
    assert!(change_time(home.path()).is_ok(), "a directory has one too");
    assert!(change_time(&home.path().join("missing")).is_err());
}

// -- Parents -------------------------------------------------------------------------------------

#[test]
fn this_process_s_parent_is_the_one_windows_names() {
    let said = powershell(&format!(
        "(Get-CimInstance Win32_Process -Filter 'ProcessId={}').ParentProcessId",
        std::process::id()
    ));
    let parent: u32 = said.trim().parse().expect("a pid");
    assert_eq!(Parents::of(std::process::id()), Some(parent));
    let chain = Parents::chain(std::process::id());
    assert_eq!(chain.first(), Some(&parent));
    assert!(!chain.contains(&std::process::id()));
}

#[test]
fn this_process_s_start_is_read_the_same_each_time_and_is_in_the_past() {
    let me = std::process::id();
    let started = Parents::started(me).expect("a start");
    assert!(started.parse::<u64>().is_ok(), "{started}");
    assert_eq!(Parents::started(me), Some(started));
    let at = Parents::started_at(me).expect("a time of day");
    let now = std::time::SystemTime::now();
    assert!(at <= now);
    assert!(now.duration_since(at).unwrap() < std::time::Duration::from_secs(24 * 3600));
}

#[test]
fn this_process_runs_as_this_user() {
    assert_eq!(Parents::owner(std::process::id()), Some(ours()));
}

#[test]
fn a_parent_created_after_its_child_is_not_its_parent() {
    assert!(still_its_parent(100, 99));
    assert!(still_its_parent(100, 100));
    assert!(!still_its_parent(100, 101));
}

#[test]
fn a_pid_no_process_has_has_no_parent_start_or_user() {
    // Windows pids are multiples of four, so this one is never a process's.
    let none = 0xFFFF_FFF3;
    assert_eq!(Parents::of(none), None);
    assert_eq!(Parents::started(none), None);
    assert_eq!(Parents::started_at(none), None);
    assert_eq!(Parents::owner(none), None);
    assert!(user_of(0).is_err());
}

#[test]
fn a_filetime_is_its_time_of_day() {
    assert_eq!(
        time_of_filetime(116_444_736_000_000_000),
        Some(std::time::UNIX_EPOCH)
    );
    assert_eq!(
        time_of_filetime(116_444_736_000_000_000 + 15_000_000),
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(1500))
    );
    assert_eq!(time_of_filetime(1), None);
}

#[test]
fn no_process_is_vouched_for_as_outside_a_chat_where_there_is_no_session() {
    assert!(session_of(std::process::id()).is_err());
    let refused = inside_a_chat(std::process::id(), &[1], Parents::of, session_of);
    assert!(refused.is_err(), "{refused:?}");
}
