// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use super::*;

const ADA: u32 = 501;
const BOB: u32 = 502;
const WHEEL: u32 = 0;
const STAFF: u32 = 20;

/// A disk as a test lays it out: every place, no link followed.
#[derive(Default)]
struct Layout {
    places: BTreeMap<PathBuf, (Seen, PathBuf)>,
    /// The entries of a place's access list, as `ls -e` prints them.
    lists: BTreeMap<PathBuf, Vec<&'static str>>,
}

impl Layout {
    fn with(mut self, place: &str, kind: Kind, uid: u32, gid: u32, mode: u32) -> Layout {
        let seen = Seen {
            kind,
            uid,
            gid,
            mode,
        };
        self.places
            .insert(PathBuf::from(place), (seen, PathBuf::new()));
        self
    }

    fn folder(self, place: &str, uid: u32, gid: u32, mode: u32) -> Layout {
        self.with(place, Kind::Folder, uid, gid, mode)
    }

    fn file(self, place: &str, uid: u32, gid: u32, mode: u32) -> Layout {
        self.with(place, Kind::File, uid, gid, mode)
    }

    fn link(mut self, place: &str, uid: u32, target: &str) -> Layout {
        self = self.with(place, Kind::Link, uid, STAFF, 0o777);
        self.places.get_mut(Path::new(place)).unwrap().1 = PathBuf::from(target);
        self
    }

    fn list(mut self, place: &str, entries: &[&'static str]) -> Layout {
        self.lists.insert(PathBuf::from(place), entries.to_vec());
        self
    }

    fn judged(&self, program: &str, macos: bool) -> Result<(), String> {
        let rules = Rules {
            me: ADA,
            macos,
            stand_in: None,
            to: To::Run,
        };
        judge(&[Path::new(program)], self, rules)
    }
}

impl Look for Layout {
    fn seen(&self, place: &Path) -> io::Result<Seen> {
        self.places
            .get(place)
            .map(|(seen, _)| *seen)
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn target(&self, link: &Path) -> io::Result<PathBuf> {
        Ok(self.places[link].1.clone())
    }

    fn lists(&self, places: &[PathBuf]) -> io::Result<String> {
        let mut printed = String::new();
        for place in places {
            printed.push_str(&format!(
                "drwxr-xr-x+ 2 ada staff 64 Dec 31 12:40 {}\n",
                place.display()
            ));
            for (at, entry) in self.lists.get(place).into_iter().flatten().enumerate() {
                printed.push_str(&format!(" {at}: {entry}\n"));
            }
        }
        Ok(printed)
    }

    fn me(&self) -> io::Result<String> {
        Ok("ada".to_owned())
    }
}

const KUBECTL: &str = "/opt/homebrew/bin/kubectl";
const KEG: &str = "/opt/homebrew/Cellar/kubernetes-cli/1.37.2/bin";

/// Homebrew's own layout on a Mac: its folders are the person's and the admin group writes them,
/// and `kubectl` is a link into the Cellar.
fn homebrew() -> Layout {
    let keg = format!("{KEG}/kubectl");
    Layout::default()
        .folder("/", 0, WHEEL, 0o755)
        .folder("/opt", 0, WHEEL, 0o755)
        .folder("/opt/homebrew", ADA, ADMIN, 0o775)
        .folder("/opt/homebrew/bin", ADA, ADMIN, 0o775)
        .link(KUBECTL, ADA, "../Cellar/kubernetes-cli/1.37.2/bin/kubectl")
        .folder("/opt/homebrew/Cellar", ADA, ADMIN, 0o775)
        .folder("/opt/homebrew/Cellar/kubernetes-cli", ADA, ADMIN, 0o755)
        .folder(
            "/opt/homebrew/Cellar/kubernetes-cli/1.37.2",
            ADA,
            ADMIN,
            0o755,
        )
        .folder(KEG, ADA, ADMIN, 0o755)
        .file(&keg, ADA, ADMIN, 0o555)
}

/// The refusal of `program`, which names `place` and ends with the command `fix`.
fn refuses(layout: &Layout, macos: bool, place: &str, fix: &str) {
    let why = layout.judged(KUBECTL, macos).unwrap_err();
    assert!(why.contains(&format!("and {place} ")), "{why}");
    assert!(why.ends_with(&format!("check again: {fix}")), "{why}");
}

#[test]
fn homebrews_kubectl_is_trusted_on_a_mac() {
    assert_eq!(homebrew().judged(KUBECTL, true), Ok(()));
}

#[test]
fn a_group_other_than_admin_that_can_write_a_folder_is_refused_on_a_mac() {
    let layout = homebrew().folder("/opt/homebrew/bin", ADA, STAFF, 0o775);
    refuses(
        &layout,
        true,
        "/opt/homebrew/bin",
        "chmod g-w /opt/homebrew/bin",
    );
}

#[test]
fn every_group_that_can_write_a_folder_is_refused_on_linux() {
    for gid in [ADMIN, STAFF, WHEEL] {
        let layout = homebrew().folder("/opt/homebrew", ADA, gid, 0o755).folder(
            "/opt/homebrew/bin",
            ADA,
            gid,
            0o775,
        );
        refuses(
            &layout,
            false,
            "/opt/homebrew/bin",
            "chmod g-w /opt/homebrew/bin",
        );
    }
}

#[test]
fn a_place_everyone_can_write_is_refused_wherever_it_is_on_the_way() {
    let real = format!("{KEG}/kubectl");
    for (place, layout, fix) in [
        (
            "/opt",
            homebrew().folder("/opt", 0, WHEEL, 0o757),
            "sudo chmod o-w /opt",
        ),
        (
            "/opt/homebrew/Cellar",
            homebrew().folder("/opt/homebrew/Cellar", ADA, ADMIN, 0o777),
            "chmod o-w /opt/homebrew/Cellar",
        ),
        (
            real.as_str(),
            homebrew().file(&real, ADA, STAFF, 0o777),
            "chmod go-w /opt/homebrew/Cellar/kubernetes-cli/1.37.2/bin/kubectl",
        ),
    ] {
        refuses(&layout, true, place, fix);
    }
}

#[test]
fn a_program_in_a_folder_everyone_shares_is_refused_and_the_folder_is_left_as_it_is() {
    let layout = Layout::default()
        .folder("/", 0, 0, 0o755)
        .folder("/tmp", 0, 0, 0o1777)
        .file("/tmp/kubectl", ADA, STAFF, 0o755);
    let why = layout.judged("/tmp/kubectl", false).unwrap_err();
    assert!(why.contains("/tmp is a folder everyone"), "{why}");
    assert!(!why.contains("chmod"), "{why}");
}

#[test]
fn a_place_of_someone_elses_is_refused_a_link_among_them() {
    refuses(
        &homebrew().folder("/opt/homebrew", BOB, ADMIN, 0o755),
        true,
        "/opt/homebrew",
        "sudo chown root /opt/homebrew",
    );
    refuses(
        &homebrew().link(KUBECTL, BOB, "../Cellar/kubernetes-cli/1.37.2/bin/kubectl"),
        true,
        KUBECTL,
        "sudo chown -h root /opt/homebrew/bin/kubectl",
    );
}

#[test]
fn every_folder_a_link_leads_through_is_judged_one_reached_by_another_link_too() {
    // bin/kubectl, then opt/current, a linked folder, then the file.
    let layout = homebrew()
        .link(KUBECTL, ADA, "/srv/tools/current/kubectl")
        .folder("/srv", 0, WHEEL, 0o755)
        .folder("/srv/tools", ADA, STAFF, 0o755)
        .link("/srv/tools/current", ADA, "../shared")
        .folder("/srv/shared", ADA, STAFF, 0o775)
        .file("/srv/shared/kubectl", ADA, STAFF, 0o755);
    refuses(&layout, true, "/srv/shared", "chmod g-w /srv/shared");
}

#[test]
fn an_access_list_that_lets_someone_else_write_is_refused_on_a_mac() {
    for entry in [
        "group:everyone allow add_file,delete_child",
        "user:bob inherited allow list,write",
        "group:Domain Users allow append",
    ] {
        let layout = homebrew().list("/opt/homebrew/Cellar", &["user:ada allow write", entry]);
        refuses(
            &layout,
            true,
            "/opt/homebrew/Cellar",
            "chmod -N /opt/homebrew/Cellar",
        );
    }
}

#[test]
fn an_access_list_that_only_denies_or_reads_or_is_the_persons_is_trusted() {
    let layout = homebrew()
        .list("/opt", &["group:everyone deny delete"])
        .list(
            "/opt/homebrew",
            &[
                "user:ada allow add_file",
                "user:root allow write",
                "group:admin inherited allow add_file,delete_child",
                "group:everyone allow list,search,readattr",
            ],
        );
    assert_eq!(layout.judged(KUBECTL, true), Ok(()));
}

#[test]
fn a_list_that_was_not_shown_for_every_place_is_refused() {
    struct Short(Layout);
    impl Look for Short {
        fn seen(&self, place: &Path) -> io::Result<Seen> {
            self.0.seen(place)
        }
        fn target(&self, link: &Path) -> io::Result<PathBuf> {
            self.0.target(link)
        }
        fn lists(&self, places: &[PathBuf]) -> io::Result<String> {
            self.0.lists(&places[1..])
        }
        fn me(&self) -> io::Result<String> {
            self.0.me()
        }
    }
    let rules = Rules {
        me: ADA,
        macos: true,
        stand_in: None,
        to: To::Run,
    };
    assert!(judge(&[Path::new(KUBECTL)], &Short(homebrew()), rules).is_err());
}

#[test]
fn links_that_never_end_and_a_folder_in_a_programs_place_are_refused() {
    let looping = homebrew().link(KUBECTL, ADA, "kubectl");
    assert!(looping.judged(KUBECTL, true).is_err());
    assert!(homebrew().judged("/opt/homebrew/bin", true).is_err());
    assert!(homebrew().judged("bin/kubectl", true).is_err());
}

#[test]
fn a_program_that_is_missing_is_left_to_whoever_runs_it() {
    assert_eq!(homebrew().judged("/opt/homebrew/bin/oci", true), Ok(()));
}

/// The real thing, on this machine's own disk: a stand-in is judged below the temporary folder.
#[test]
fn a_real_program_is_refused_once_everyone_can_write_its_folder() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("bin");
    std::fs::create_dir(&folder).unwrap();
    let mode = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    mode(0o755).unwrap();
    let program = folder.join("kubectl");
    std::fs::write(&program, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(trusted_in_a_test(&[&program]), Ok(()));
    mode(0o757).unwrap();
    let why = trusted_in_a_test(&[&program]).unwrap_err();
    assert!(why.contains("everyone"), "{why}");
}

/// macOS's own `chmod +a` and `ls`, so the words read are the ones it prints.
#[cfg(target_os = "macos")]
#[test]
fn a_real_access_list_that_lets_everyone_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("kubectl");
    std::fs::write(&program, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let allow = |entry: &str| {
        said("/bin/chmod", |command| {
            command.args(["+a", entry]).arg(&program)
        })
        .unwrap();
    };
    allow("everyone deny delete");
    allow("everyone allow read");
    assert_eq!(trusted_in_a_test(&[&program]), Ok(()));
    allow("everyone allow write");
    let why = trusted_in_a_test(&[&program]).unwrap_err();
    assert!(why.contains("lets group:everyone write it"), "{why}");
    assert!(why.contains("chmod -N "), "{why}");
}

/// A file purlis reads is judged as a program is, in words that say it is read.
#[test]
fn a_file_that_everyone_can_change_is_refused_as_one_purlis_reads() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config");
    std::fs::write(&file, "apiVersion: v1\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(trusted_to_read_in_a_test(&file), Ok(()));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o602)).unwrap();
    let why = trusted_to_read_in_a_test(&file).unwrap_err();
    assert!(why.starts_with("purlis reads "), "{why}");
    assert!(why.contains("chmod o-w "), "{why}");
    assert!(!why.contains("with your sign-in"), "{why}");
    assert_eq!(trusted_to_read_in_a_test(&dir.path().join("gone")), Ok(()));
}
