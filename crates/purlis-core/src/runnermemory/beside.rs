// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The chats of every host on one machine, each host saying its own (#10429).
//!
//! A native SSH host updates side by side: the old version's host serves on beside the new one
//! until its last chat ends, and both share one machine's memory. Each writes which chats it runs
//! to a file of its own, in the folder its socket is in, which no chat may write. A chat counts
//! only while its program runs, so a file a killed host left makes no share smaller.

use std::collections::HashSet;
use std::path::PathBuf;

use super::{Leader, System};

/// The folder, beside the hosts' sockets.
pub const FOLDER: &str = "memory-shares";

/// The most of a file that is read: some two thousand chats.
const MOST: u64 = 64 * 1024;

/// **Where the hosts of a machine say which chats they run.**
#[derive(Debug, Clone)]
pub struct Beside {
    folder: PathBuf,
    /// This host's own file: its pid and when it started.
    own: String,
    system: System,
}

impl Beside {
    /// The hosts that say so in `folder`, of which this is the one whose process is `host`. What
    /// hosts that have gone left there is removed.
    pub fn at(folder: PathBuf, system: System, host: Leader) -> std::io::Result<Beside> {
        purlis_same_user::private_directory(&folder)?;
        let beside = Beside {
            folder,
            own: said(host),
            system,
        };
        for (name, chats) in beside.files() {
            let host_runs = read(&name).is_some_and(|host| beside.system.leads(host));
            if !host_runs && !chats.iter().any(|one| beside.system.leads(*one)) {
                let _ = std::fs::remove_file(beside.folder.join(name));
            }
        }
        Ok(beside)
    }

    /// This host runs `chats`, and no others.
    pub fn runs(&self, chats: impl Iterator<Item = Leader>) {
        let text: String = chats.map(|one| said(one) + "\n").collect();
        let new = self.folder.join(format!("{}.new", self.own));
        let written = std::fs::write(&new, text)
            .and_then(|()| std::fs::rename(&new, self.folder.join(&self.own)));
        if let Err(why) = written {
            tracing::warn!("purlis: this host's chats were not said to the others here ({why})");
        }
    }

    /// How many chats the other hosts run now.
    pub fn others(&self) -> usize {
        let files = self.files();
        let theirs: HashSet<Leader> = files
            .into_iter()
            .filter(|(name, _)| *name != self.own)
            .flat_map(|(_, chats)| chats)
            .collect();
        theirs
            .into_iter()
            .filter(|one| self.system.leads(*one))
            .count()
    }

    /// Each host's file, by its name, and the chats it says.
    fn files(&self) -> Vec<(String, Vec<Leader>)> {
        let listed = std::fs::read_dir(&self.folder).into_iter().flatten();
        listed
            .flatten()
            .filter_map(|one| {
                use std::io::Read as _;
                let name = one.file_name().into_string().ok()?;
                let mut text = String::new();
                let file = std::fs::File::open(one.path()).ok()?;
                file.take(MOST).read_to_string(&mut text).ok()?;
                Some((name, text.lines().filter_map(read).collect()))
            })
            .filter(|(name, _)| !name.ends_with(".new"))
            .collect()
    }
}

fn said(one: Leader) -> String {
    format!("{}-{}", one.pid, one.started)
}

fn read(said: &str) -> Option<Leader> {
    let (pid, started) = said.split_once('-')?;
    Some(Leader {
        pid: pid.parse().ok()?,
        started: started.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine whose processes a test starts and ends.
    struct Machine(tempfile::TempDir);

    impl Machine {
        fn runs(&self, pid: u32) -> Leader {
            let at = self.0.path().join(format!("proc/{pid}"));
            std::fs::create_dir_all(&at).unwrap();
            let stat = format!("{pid} (purlis) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {pid}7 0\n");
            std::fs::write(at.join("stat"), stat).unwrap();
            Leader {
                pid,
                started: u64::from(pid) * 10 + 7,
            }
        }

        fn ends(&self, one: Leader) {
            std::fs::remove_dir_all(self.0.path().join(format!("proc/{}", one.pid))).unwrap();
        }

        fn host(&self, pid: u32) -> Beside {
            let system = System::at(self.0.path().join("proc"), self.0.path().join("cgroup"));
            Beside::at(self.0.path().join(FOLDER), system, self.runs(pid)).unwrap()
        }
    }

    #[test]
    fn each_host_counts_the_chats_the_others_run_and_not_its_own() {
        let machine = Machine(tempfile::tempdir().unwrap());
        let (old, new) = (machine.host(10), machine.host(20));
        let chats = [100, 101, 200].map(|pid| machine.runs(pid));
        old.runs(chats[..2].iter().copied());
        new.runs(chats[2..].iter().copied());
        assert_eq!((old.others(), new.others()), (1, 2));

        machine.ends(chats[0]);
        assert_eq!(new.others(), 1, "one whose program has gone");
        old.runs(std::iter::empty());
        assert_eq!(new.others(), 0);
    }

    #[test]
    fn what_a_host_that_has_gone_left_counts_nothing_and_is_removed() {
        let machine = Machine(tempfile::tempdir().unwrap());
        let killed = machine.host(10);
        let chat = machine.runs(100);
        killed.runs(std::iter::once(chat));
        machine.ends(Leader {
            pid: 10,
            started: 107,
        });

        // Its chat runs on: it is counted, and its file kept.
        assert_eq!(machine.host(20).others(), 1);

        machine.ends(chat);
        // Another program has the chat's number since.
        let stat = "100 (vim) S 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 5555 0\n";
        std::fs::create_dir_all(machine.0.path().join("proc/100")).unwrap();
        std::fs::write(machine.0.path().join("proc/100/stat"), stat).unwrap();
        assert_eq!(machine.host(30).others(), 0);
        assert!(!machine.0.path().join(FOLDER).join("10-107").exists());
    }
}
