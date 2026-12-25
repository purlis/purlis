// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What this host has its service manager keep past its own end** (#10269, ADR 0068 as amended):
//! each running program's terminal, the listeners its confinement answers on, and what else the
//! next host needs to hold it as this one does. systemd keeps descriptors for a service across a
//! restart and a crash (`sd_notify(3)`, `FDSTORE=1`), and hands them to the next process it
//! starts for it (`sd_listen_fds(3)`).
//!
//! **Each is kept as its program starts, never as the host stops**, so a host that is killed
//! outright loses none. A service that is stopped has everything it kept closed, so a stop still
//! ends each program: its terminal hangs up.
//!
//! What is written down for the next host is kept in memory alone ([`written`]): it holds
//! secrets (a chat's hook token, its prompt key), and no file ever has them.

use std::collections::HashMap;
use std::io::{IoSlice, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::{UnixDatagram, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};

use nix::sys::socket::{ControlMessage, MsgFlags, UnixAddr, sendmsg};

/// The first descriptor a service manager hands a service (`SD_LISTEN_FDS_START`).
const FIRST: RawFd = 3;

/// The most of what a last host wrote down for one program that is read.
pub(crate) const READ_AT_MOST: u64 = 16 * 1024 * 1024;

/// How long the service manager is waited on to say it has taken what it was told.
const TAKEN_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// The longest name a descriptor is kept under (`sd_pid_notify_with_fds(3)`).
const LONGEST_NAME: usize = 255;

/// What the service manager says to a service in its environment, never a program's to hear.
pub const SAID_TO_A_SERVICE: [&str; 4] = [
    "NOTIFY_SOCKET",
    "LISTEN_PID",
    "LISTEN_FDS",
    "LISTEN_FDNAMES",
];

/// Who keeps descriptors for this host past its end.
pub trait Keep: Send + Sync + 'static {
    /// Keeps `what` as `name`, until it is let go of or the service is stopped.
    fn keep(&self, name: &str, what: OwnedFd) -> std::io::Result<()>;
    /// Whatever is kept as `name` is kept no more.
    fn let_go(&self, name: &str);
    /// How many it keeps at once: one more is dropped without a word.
    fn most(&self) -> usize;
    /// **Returns once everything said so far has been taken**, or why that is not known. One
    /// that takes each as it is said has nothing to wait for.
    fn has_taken_it(&self) -> std::io::Result<()> {
        Ok(())
    }
    /// `whole`, for [`Self::keep`]: what [`read`] reads back.
    fn written(&self, whole: &[u8]) -> std::io::Result<OwnedFd> {
        written(whole)
    }
}

/// The service manager that started this process, where it takes descriptors to keep.
pub struct ServiceManager {
    from: UnixDatagram,
    /// `$NOTIFY_SOCKET`: a path, or an abstract name after an `@`.
    to: String,
    /// The unit's `FileDescriptorStoreMax=`.
    most: usize,
}

impl ServiceManager {
    /// The one this process was started by: none where it was started by no service manager, or
    /// by a unit that lets its service say nothing (`NotifyAccess=`), as one an older purlis
    /// installed does. `most` is how many descriptors its unit has kept for it.
    pub fn here(most: usize) -> Option<ServiceManager> {
        let to = std::env::var("NOTIFY_SOCKET").ok()?;
        address(&to).ok()?;
        Some(ServiceManager {
            from: UnixDatagram::unbound().ok()?,
            to,
            most,
        })
    }

    fn say(&self, words: &str, with: &[RawFd]) -> std::io::Result<()> {
        let rights = [ControlMessage::ScmRights(with)];
        sendmsg(
            self.from.as_raw_fd(),
            &[IoSlice::new(words.as_bytes())],
            if with.is_empty() { &[] } else { &rights },
            MsgFlags::MSG_NOSIGNAL,
            Some(&address(&self.to)?),
        )?;
        Ok(())
    }
}

fn address(at: &str) -> std::io::Result<UnixAddr> {
    Ok(match at.strip_prefix('@') {
        Some(name) => UnixAddr::new_abstract(name.as_bytes())?,
        None => UnixAddr::new(at)?,
    })
}

impl Keep for ServiceManager {
    fn keep(&self, name: &str, what: OwnedFd) -> std::io::Result<()> {
        self.say(
            &format!("FDSTORE=1\nFDNAME={}", named(name)?),
            &[what.as_raw_fd()],
        )
    }

    fn let_go(&self, name: &str) {
        let said =
            named(name).and_then(|name| self.say(&format!("FDSTOREREMOVE=1\nFDNAME={name}"), &[]));
        if let Err(why) = said {
            crate::say(&format!("{name} could not be let go of: {why}"));
        }
    }

    fn most(&self) -> usize {
        self.most
    }

    /// systemd reads what it is told in order, and lets go of what comes with a `BARRIER=1` as it
    /// reads that (`sd_notify_barrier(3)`), which closes the other end of it here. What a process
    /// said and systemd had not read as it ended may be dropped, as it is no service's any more.
    fn has_taken_it(&self) -> std::io::Result<()> {
        let (mut here, there) = UnixStream::pair()?;
        self.say("BARRIER=1", &[there.as_raw_fd()])?;
        drop(there);
        here.set_read_timeout(Some(TAKEN_WITHIN))?;
        match here.read(&mut [0])? {
            0 => Ok(()),
            _ => Err(std::io::Error::other(
                "its service manager answered a barrier",
            )),
        }
    }
}

/// `name`, where a descriptor may be kept under it: one word, with nothing in it that would say
/// more to the service manager than a name.
fn named(name: &str) -> std::io::Result<&str> {
    let plain = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_');
    if name.is_empty() || name.len() > LONGEST_NAME || !name.bytes().all(plain) {
        return Err(std::io::Error::other(
            "not a name a descriptor is kept under",
        ));
    }
    Ok(name)
}

/// **What the last host of this service had kept**, by its names.
#[derive(Debug, Default)]
pub struct Kept(HashMap<String, OwnedFd>);

impl Kept {
    /// **What the service manager handed this process**, each closed from now on as a program
    /// starts: until this is called, every program started here would hold them all. Called
    /// once, before this process starts any; a second call has nothing.
    pub fn handed_to_this_process() -> Kept {
        static TAKEN: AtomicBool = AtomicBool::new(false);
        if TAKEN.swap(true, Ordering::SeqCst) {
            return Kept::default();
        }
        let mut kept = HashMap::new();
        for (raw, name) in handed(std::process::id(), &|name| std::env::var(name).ok()) {
            match purlis_terminal::session::own_handle_of(raw) {
                Ok(one) => {
                    kept.insert(name, one);
                }
                Err(why) => crate::say(&format!(
                    "{name}, which the last session host had kept, could not be taken: {why}"
                )),
            }
            // The one handed over stays open across an exec; the handle taken of it does not.
            let _ = nix::unistd::close(raw);
        }
        Kept(kept)
    }

    /// `kept`, as if a service manager had handed them over: for a test.
    pub fn of(kept: impl IntoIterator<Item = (String, OwnedFd)>) -> Kept {
        Kept(kept.into_iter().collect())
    }

    /// What was kept as `name`, taken.
    pub fn take(&mut self, name: &str) -> Option<OwnedFd> {
        self.0.remove(name)
    }

    /// Every name something is still kept under, in order.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.0.keys().cloned().collect();
        names.sort();
        names
    }
}

/// Each descriptor the environment `var` reads says was handed to process `this`, by its name.
fn handed(this: u32, var: &dyn Fn(&str) -> Option<String>) -> Vec<(RawFd, String)> {
    if var("LISTEN_PID").and_then(|pid| pid.parse().ok()) != Some(this) {
        return Vec::new();
    }
    let count: usize = var("LISTEN_FDS")
        .and_then(|count| count.parse().ok())
        .unwrap_or(0);
    let names = var("LISTEN_FDNAMES").unwrap_or_default();
    (FIRST..)
        .zip(names.split(':').map(str::to_owned))
        .take(count)
        .collect()
}

/// `whole` in a file of memory alone, for the service manager to keep: it reaches no disk.
pub fn written(whole: &[u8]) -> std::io::Result<OwnedFd> {
    use nix::sys::memfd::{MFdFlags, memfd_create};
    let memory = memfd_create(c"purlis-kept", MFdFlags::MFD_CLOEXEC)?;
    let mut file = std::fs::File::from(memory);
    file.write_all(whole)?;
    Ok(file.into())
}

/// What [`written`] wrote, whole.
pub fn read(kept: OwnedFd) -> std::io::Result<Vec<u8>> {
    let file = std::fs::File::from(kept);
    let long = file.metadata()?.len();
    if long > READ_AT_MOST {
        return Err(std::io::Error::other("it is longer than a host writes"));
    }
    let mut whole = vec![0; usize::try_from(long).map_err(std::io::Error::other)?];
    // From its beginning: the one that wrote it left it at its end.
    file.read_exact_at(&mut whole, 0)?;
    Ok(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(words: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            words
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn only_what_was_handed_to_this_very_process_is_taken() {
        let words = said(&[
            ("LISTEN_PID", "41"),
            ("LISTEN_FDS", "2"),
            ("LISTEN_FDNAMES", "one.terminal:one.http"),
        ]);
        assert_eq!(
            handed(41, &words),
            [(3, "one.terminal".to_owned()), (4, "one.http".to_owned())]
        );
        assert!(handed(42, &words).is_empty(), "another process's");
        assert!(handed(41, &said(&[])).is_empty(), "none were");
    }

    #[test]
    fn a_name_says_nothing_more_to_the_service_manager() {
        assert!(named("01JB0RUNNER0000000000000000.state-1").is_ok());
        for bad in ["", "a\nFDSTOREREMOVE=1", "a:b", "a b", &"a".repeat(256)] {
            assert!(named(bad).is_err(), "{bad:?}");
        }
    }

    /// #10269: a host killed as soon as it answered a change must have had it kept.
    #[test]
    fn it_waits_until_the_service_manager_has_read_what_it_was_told() {
        let folder = tempfile::tempdir().unwrap();
        let at = folder.path().join("notify");
        let manager = UnixDatagram::bind(&at).unwrap();
        let host = ServiceManager {
            from: UnixDatagram::unbound().unwrap(),
            to: at.display().to_string(),
            most: 2,
        };
        let read = std::sync::Arc::new(AtomicBool::new(false));
        let reads = std::sync::Arc::clone(&read);
        let reading = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let mut bytes = [0; 256];
            reads.store(true, Ordering::SeqCst);
            // Read with no room for what came with it, which the system then closes.
            let long = manager.recv(&mut bytes).unwrap();
            bytes[..long].to_vec()
        });

        host.has_taken_it().unwrap();

        assert!(read.load(Ordering::SeqCst), "it did not wait");
        assert_eq!(reading.join().unwrap(), b"BARRIER=1");
    }

    /// Against a socket a test reads as systemd reads its own.
    #[test]
    fn a_descriptor_is_sent_with_its_name_and_let_go_of_by_it() {
        use nix::sys::socket::{ControlMessageOwned, recvmsg};
        use std::io::IoSliceMut;

        let folder = tempfile::tempdir().unwrap();
        let at = folder.path().join("notify");
        let manager = UnixDatagram::bind(&at).unwrap();
        let host = ServiceManager {
            from: UnixDatagram::unbound().unwrap(),
            to: at.display().to_string(),
            most: 2,
        };
        let file = tempfile::tempfile().unwrap();
        file.write_all_at(b"kept", 0).unwrap();
        host.keep("one.state-1", file.into()).unwrap();
        host.let_go("one.state-1");

        let mut heard = Vec::new();
        let mut taken = Vec::new();
        for _ in 0..2 {
            let mut bytes = [0; 256];
            let mut space = nix::cmsg_space!([RawFd; 1]);
            let mut into = [IoSliceMut::new(&mut bytes)];
            let got = recvmsg::<()>(
                manager.as_raw_fd(),
                &mut into,
                Some(&mut space),
                MsgFlags::empty(),
            )
            .unwrap();
            for one in got.cmsgs().unwrap() {
                if let ControlMessageOwned::ScmRights(raw) = one {
                    taken.extend(raw);
                }
            }
            let long = got.bytes;
            heard.push(String::from_utf8(bytes[..long].to_vec()).unwrap());
        }
        assert_eq!(
            heard,
            [
                "FDSTORE=1\nFDNAME=one.state-1",
                "FDSTOREREMOVE=1\nFDNAME=one.state-1"
            ]
        );
        let [raw] = taken[..] else {
            panic!("one descriptor: {taken:?}")
        };
        let kept = purlis_terminal::session::own_handle_of(raw).unwrap();
        assert_eq!(read(kept).unwrap(), b"kept");
    }
}
