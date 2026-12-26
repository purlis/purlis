// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge's quarantine on a runner** (#9362, D6 of the code-to-runners effort #9337, ADR 0068
//! as amended 2026-12-15): where a runner's host fetches commits from a forge before anything of
//! them reaches a project's clone.
//!
//! **Where.** One bare repository per forge repository, under the code store's
//! [`super::store::QUARANTINE`], named from the address's parsed parts ([`name_of`]): its host in
//! lower case (and its port, where it names one), then each part of its path, the last with
//! `.git` once. No chat reaches any of it ([`super::store`]), and the host makes every folder
//! itself, never through a link ([`super::store::made`]).
//!
//! **Nothing in it is trusted between fetches.** Before each, its `config` is written back to
//! [`CONFIG`]'s bytes, and a repository that holds what purlis never writes there (a hook, an
//! attributes file, an alternate, a graft, another repository's pointer, a link) or that
//! a fetch left unfinished (a lock, a temporary pack, [`FETCHING`]) is removed and made again from
//! nothing ([`readied`]). A lock is never broken in place.
//!
//! **How git runs** (D6 "How git runs"): through [`git::run_quarantined`], with no config file but
//! the repository's own, an empty home, no variable of the host's that names a credential, a proxy
//! or a certificate authority, and [`FETCHES`] on its command line: no hook, every object checked,
//! no redirect, https alone, no tag, no submodule, no `FETCH_HEAD`, no automatic garbage
//! collection, and no credential but the one helper (none, until a pool names a token).
//!
//! **What is fetched.** Each want by its exact commit, on its own, so one the forge no longer
//! serves costs only itself ([`fetch`]). Each at depth 1 (#9929): the tip and its files, none of
//! its history, so a pool's code size measures what a chat needs, and a want whose history parts
//! from what is held brings none of it either. git keeps that cut in the repository's `shallow`
//! file, the one file of its kind a quarantine keeps; a cut commit whose parents are held is
//! dropped from it after each fetch, and the clone records what is left as its own
//! ([`super::shallow`]). Only the quarantine's own fetches cut it: a base the clone holds cut is
//! not taken from the clone. A want an already held one reaches is held with no
//! fetch; the quarantine keeps `refs/purlis/held/<oid>` for each it holds, from which the next
//! fetch negotiates, and lets go of each that a newer one reaches. The clone's named bases the
//! quarantine lacks are taken from the clone first, so the forge sends only what neither has.
//!
//! **What reaches the clone.** Only the ancestry of the wants it holds, as
//! `refs/purlis/forge/<role>`, through a bundle the host alone takes ([`super::receive_forge`]):
//! a send over the link that names such a ref is still refused ([`super::carried`]).
//!
//! **Its ends** ([`sweep`]): a repository no project the host keeps has fetched into, or that no
//! fetch has used for [`KEPT_UNUSED`], is removed when the host starts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use purlis_host::protocol::session::{FetchPhase, ForgeRole, ForgeWant};

use super::{FETCHES_WITH, Ref, Refused, an_oid, git_failed, git_missing, holds_with_history};
use crate::forge::fetchaddress::FetchAddress;
use crate::worktree::git;

/// Where the quarantine keeps each want it holds, by its commit.
pub const HELD: &str = "refs/purlis/held/";

/// Where a clone keeps a want it took from the quarantine, by its role.
pub const FORGE: &str = "refs/purlis/forge/";

/// **How long a repository no fetch has used is kept** (D6 "End and repair"): a project that
/// starts on this runner again within it fetches only what is new.
pub const KEPT_UNUSED: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// **How often a running fetch is looked at** for its bytes, its time and a drop.
pub const WATCHED_EVERY: Duration = Duration::from_millis(50);

/// The most parts a repository's path may have: `owner/name` on most forges, a few groups deep
/// on GitLab.
pub const MOST_PARTS: usize = 8;

/// **A quarantine repository's config, written before each fetch** (D6): nothing but what a bare
/// repository needs, so nothing a chat or an older host left there is read.
pub const CONFIG: &str = "[core]\n\
                          \trepositoryformatversion = 0\n\
                          \tfilemode = true\n\
                          \tbare = true\n\
                          \tlogallrefupdates = false\n\
                          [gc]\n\
                          \tauto = 0\n\
                          [maintenance]\n\
                          \tauto = false\n";

/// **The most files one fetch may add under a repository's `objects/`**: an honest fetch writes a
/// pack and its index, or a handful of temporary files; past this it ends, with what it wrote
/// removed, whatever the bytes it counts.
pub const MOST_NEW_FILES: usize = 10_000;

/// What each file under `objects/` is counted as at least: a disk gives a file a block however
/// few bytes it holds, so a fetch of tiny files meets its bytes as it would on the disk.
pub const FILE_CHARGE: u64 = 4096;

/// The mark a fetch leaves in its repository until it ends cleanly: one there at the next makes
/// the repository again from nothing (D6 "End and repair").
pub const FETCHING: &str = "purlis-fetching";

/// The file a repository keeps the ids of the projects that fetched into it in, one a line, and
/// whose time says when a fetch last used it.
pub const USED_BY: &str = "purlis-used-by";

/// **What every git a forge fetch runs is told** (D6 "How git runs"), after the one-credential
/// rule: no hook, every object checked as it arrives, no automatic garbage collection, no helper
/// of anyone's, the path a credential is asked for, no credential in an address, no redirect,
/// no transport but https, no submodule, protocol v2 (a want by its exact commit), each pack kept
/// whole so its bytes can be watched, and no commit graph written on the way.
pub const FETCHES: [&str; 18] = [
    "core.hooksPath=/dev/null",
    "fetch.fsckObjects=true",
    "transfer.fsckObjects=true",
    "gc.auto=0",
    "maintenance.auto=false",
    "credential.helper=",
    "credential.useHttpPath=true",
    "transfer.credentialsInUrl=die",
    "http.followRedirects=false",
    "protocol.allow=never",
    "protocol.https.allow=always",
    "submodule.recurse=false",
    "protocol.version=2",
    "fetch.unpackLimit=1",
    "transfer.unpackLimit=1",
    "fetch.writeCommitGraph=false",
    "fetch.prune=false",
    "fetch.pruneTags=false",
];

/// **Why a forge fetch ended without an answer** of the wants it holds.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Ended {
    /// Refused before it began, or git failed where no want could cost only itself.
    #[error("{0}")]
    Refused(#[from] Refused),
    /// What the forge sent passed the bytes it was given, and was removed.
    #[error(
        "the forge sent more than {most} bytes, so the fetch was ended and what it brought removed"
    )]
    OverSize { most: u64 },
    /// It ran past the time it was given.
    #[error("the fetch from the forge ran past its time, so it was ended")]
    OutOfTime,
    /// A `code_drop` named its send.
    #[error("the fetch from the forge was cancelled, so nothing more was taken")]
    Dropped,
}

/// **One forge fetch**, as the host asks for it.
pub struct Fetch<'a> {
    /// The forge repository's address, checked.
    pub address: &'a FetchAddress,
    /// The commits wanted, each proven by the window, with the role it plays.
    pub wants: &'a [ForgeWant],
    /// The commits the window says the clone holds that the wants stand on.
    pub bases: &'a [String],
    /// The most bytes the forge may send, all wants together.
    pub most_bytes: u64,
    /// When it is out of time.
    pub until: Instant,
    /// Raised by a `code_drop` naming it.
    pub dropped: &'a AtomicBool,
    /// Told how far it has come: bytes brought, and its phase. Numbers and a word alone.
    pub told: &'a (dyn Fn(u64, FetchPhase) + Sync),
    /// The project's id, kept beside the repository so its end can tell it is still used.
    pub project: &'a str,
}

/// **The folder of a forge repository in the quarantine**, relative to it, from `address`'s
/// parsed parts (D6.1): its host in lower case, `_<port>` after it where the address names one,
/// then each part of its path, the last with `.git` once. Refused where a part is not a plain
/// name: empty, with a leading dot, `..`, a character but letters, digits, `.`, `_` and `-`, an
/// end in `.lock`, or a name that is `.git` twice.
pub fn name_of(address: &FetchAddress) -> Result<PathBuf, Refused> {
    let refused = |why: &str| {
        Refused::NotAllowed(format!(
            "the forge repository's address {why}, so nothing was fetched from it"
        ))
    };
    let url = url::Url::parse(address.url()).map_err(|_| refused("is not one"))?;
    let host = url.host_str().ok_or_else(|| refused("names no host"))?;
    let host = host.to_ascii_lowercase();
    if !a_plain_part(&host)
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    {
        return Err(refused("names a host that is not a plain name"));
    }
    let mut name = PathBuf::from(match url.port() {
        Some(port) => format!("{host}_{port}"),
        None => host,
    });
    let parts: Vec<&str> = url
        .path_segments()
        .map(|parts| parts.filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    if parts.len() < 2 || parts.len() > MOST_PARTS {
        return Err(refused("is not an owner and a repository"));
    }
    let (last, owners) = parts.split_last().expect("two parts at least");
    for owner in owners {
        if !a_plain_part(owner) {
            return Err(refused("has a part that is not a plain name"));
        }
        name.push(owner);
    }
    let bare = last.strip_suffix(".git").unwrap_or(last);
    if bare.ends_with(".git") {
        return Err(refused("ends in .git twice"));
    }
    if !a_plain_part(bare) {
        return Err(refused("names a repository that is not a plain name"));
    }
    name.push(format!("{bare}.git"));
    Ok(name)
}

/// Whether `part` is a plain name a folder may have: letters, digits, `.`, `_` and `-`, no
/// leading dot, no `..`, and no end in `.lock`.
fn a_plain_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && !part.contains("..")
        && !part.ends_with(".lock")
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// **Where `address`'s repository is** in the quarantine of the code store at `store`: what a
/// host orders fetches of it by. Nothing is made.
pub fn repository_of(store: &Path, address: &FetchAddress) -> Result<PathBuf, Refused> {
    Ok(store.join(super::store::QUARANTINE).join(name_of(address)?))
}

/// **Fetch `fetch`'s wants into the quarantine of the code store at `store`, then into `clone`**
/// (D6): answers the wants `clone` holds after it, each at `refs/purlis/forge/<role>`. A want the
/// forge does not serve, or that comes without all of its history, is left out of the answer and
/// costs nothing else. Ended past its bytes, its time, or a drop, with what it was bringing
/// removed.
pub fn fetch(store: &Path, clone: &Path, fetch: &Fetch<'_>) -> Result<Vec<ForgeWant>, Ended> {
    checked(fetch)?;
    let name = name_of(fetch.address)?;
    let quarantine = super::store::made(store, super::store::QUARANTINE)
        .map_err(|why| not_made("the quarantine", &why))?;
    let repo = made_within(&quarantine, &name).map_err(|why| not_made("its repository", &why))?;
    let scratch = tempfile::Builder::new()
        .prefix(".fetch-")
        .tempdir_in(store)
        .map_err(|why| not_made("a scratch folder", &why))?;
    readied(&repo, scratch.path())?;
    used_by(&repo, fetch.project);
    let at = Quarantine::open(&repo, scratch.path(), fetch)?;
    // A drop that came while this waited for its turns ends it before it touches the shared
    // repository, so it does not leave a mark that makes the repository again.
    at.ended()?;
    std::fs::write(repo.join(FETCHING), b"").map_err(|why| not_made("its fetching mark", &why))?;
    let held = at.fetch_each(clone);
    at.leave(held.is_ok());
    let held = held?;
    entered(&at, clone, fetch, &held)
}

/// The wants and bases of `fetch` as they may be asked: each a full commit name, no role twice.
fn checked(fetch: &Fetch<'_>) -> Result<(), Refused> {
    let mut roles: Vec<ForgeRole> = Vec::new();
    for want in fetch.wants {
        if !an_oid(&want.oid) {
            return Err(Refused::NotAllowed(format!(
                "`{}` is not a commit's full name, so nothing was fetched",
                want.oid
            )));
        }
        if roles.contains(&want.role) {
            return Err(Refused::NotAllowed(format!(
                "`{}` is wanted twice, so nothing was fetched",
                want.role.word()
            )));
        }
        roles.push(want.role);
    }
    if let Some(base) = fetch.bases.iter().find(|base| !an_oid(base)) {
        return Err(Refused::NotAllowed(format!(
            "`{base}` is not a commit's full name, so nothing was fetched"
        )));
    }
    Ok(())
}

fn not_made(what: &str, why: &std::io::Error) -> Refused {
    Refused::Git(format!("{what} could not be made: {why}"))
}

/// **`name`'s folder under `root`, made by the host itself** (ADR 0078 as amended 2026-12-15):
/// each folder on the way made with `create_dir`, which never follows a link, and one there
/// already used only where it is a folder and no link. A link or a file in its place is removed
/// first.
fn made_within(root: &Path, name: &Path) -> std::io::Result<PathBuf> {
    let mut at = root.to_path_buf();
    for part in name.components() {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(found) if found.is_dir() => continue,
            Ok(_) => std::fs::remove_file(&at)?,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => return Err(why),
        }
        std::fs::create_dir(&at)?;
    }
    Ok(at)
}

/// **`repo`, ready for a fetch** (D6.3, D6.16): made from nothing where it is not there, holds
/// what purlis never writes, or a fetch left unfinished; and its config written back to
/// [`CONFIG`] whatever it held.
fn readied(repo: &Path, scratch: &Path) -> Result<(), Refused> {
    if std::fs::symlink_metadata(repo.join("HEAD")).is_err() || planted(repo) || unfinished(repo) {
        std::fs::remove_dir_all(repo)
            .and_then(|()| std::fs::create_dir(repo))
            .map_err(|why| not_made("its repository", &why))?;
        let stop = AtomicBool::new(false);
        // In the fetch's own scratch folder, which the host's start sweeps, and not the system's.
        let home = scratch.join("made-home");
        std::fs::create_dir(&home).map_err(|why| not_made("a home for git", &why))?;
        let ran = git::run_quarantined(
            repo,
            &home,
            &[],
            &["init", "--bare", "--quiet", "--template="],
            git::READ,
            &stop,
        )
        .map_err(git_missing)?;
        if !ran.ok() {
            return Err(git_failed("make the quarantine's repository", &ran));
        }
    }
    std::fs::write(repo.join("config"), CONFIG).map_err(|why| not_made("its config", &why))
}

/// Whether `repo` holds anything purlis never writes into a quarantine repository: a hook, an
/// attributes file, an alternate, a graft, another repository's pointer, or anything that is a
/// link. Any one of them remakes it from nothing. The `shallow` file a fetch at depth 1 writes is
/// git's own (#9929), and kept while it is a file.
pub fn planted(repo: &Path) -> bool {
    const NEVER: [&str; 8] = [
        "hooks",
        "info/attributes",
        "info/grafts",
        "objects/info/alternates",
        "objects/info/http-alternates",
        "commondir",
        "gitdir",
        "worktrees",
    ];
    NEVER
        .iter()
        .any(|name| std::fs::symlink_metadata(repo.join(name)).is_ok())
        || holds_a_link(repo)
}

/// Whether any entry under `folder` is a link.
fn holds_a_link(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| match entry.file_type() {
        Ok(kind) if kind.is_symlink() => true,
        Ok(kind) if kind.is_dir() => holds_a_link(&entry.path()),
        Ok(_) => false,
        Err(_) => true,
    })
}

/// Whether a fetch into `repo` did not end cleanly (D6.16): its mark, a lock, or a temporary
/// pack or object folder is there.
pub fn unfinished(repo: &Path) -> bool {
    std::fs::symlink_metadata(repo.join(FETCHING)).is_ok() || leftovers(repo, 0)
}

/// Whether `folder`, at `depth` below the repository, holds a lock or git's temporary files.
fn leftovers(folder: &Path, depth: u8) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".lock")
            || name.starts_with("tmp_")
            || name.starts_with("incoming-")
            || name.starts_with(".tmp-")
        {
            return true;
        }
        depth < 8 && entry.file_type().is_ok_and(|kind| kind.is_dir()) && {
            leftovers(&entry.path(), depth + 1)
        }
    })
}

/// Keeps `project` among those that fetched into `repo`, and the time it was last used.
fn used_by(repo: &Path, project: &str) {
    let file = repo.join(USED_BY);
    let mut ids: Vec<String> = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    if !ids.iter().any(|id| id == project) {
        ids.push(project.to_owned());
    }
    // Rewritten each time, so its time is the last use's.
    let _ = std::fs::write(&file, ids.join("\n") + "\n");
}

/// A repository of the quarantine, open for one fetch.
struct Quarantine<'a> {
    repo: &'a Path,
    scratch: &'a Path,
    home: PathBuf,
    /// `-c` settings every git of this fetch runs with: [`FETCHES`], and the fixture forge's
    /// authority where its address carries one.
    config: Vec<String>,
    fetch: &'a Fetch<'a>,
}

impl<'a> Quarantine<'a> {
    fn open(repo: &'a Path, scratch: &'a Path, fetch: &'a Fetch<'a>) -> Result<Self, Refused> {
        let home = scratch.join("home");
        std::fs::create_dir(&home).map_err(|why| not_made("a home for git", &why))?;
        let mut config: Vec<String> = FETCHES.iter().map(|one| (*one).to_owned()).collect();
        // The one authority beside the image's store: the fixture forge's, which only a test
        // build's address carries (`FetchAddress::fixture`).
        if let Some(ca) = fetch.address.ca() {
            let file = scratch.join("authority.pem");
            std::fs::write(&file, ca).map_err(|why| not_made("its authority", &why))?;
            config.push(format!("http.sslCAInfo={}", file.display()));
        }
        Ok(Quarantine {
            repo,
            scratch,
            home,
            config,
            fetch,
        })
    }

    /// Runs git with `args` here, with `extra` settings after [`FETCHES`], ended at the fetch's
    /// time or a raise of `off`.
    fn git(&self, extra: &[&str], args: &[&str], off: &AtomicBool) -> Result<git::Run, Ended> {
        let left = self.fetch.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Ended::OutOfTime);
        }
        let mut config = self.config.clone();
        config.extend(extra.iter().map(|one| (*one).to_owned()));
        git::run_quarantined(self.repo, &self.home, &config, args, left, off)
            .map_err(|why| Ended::Refused(git_missing(why)))
    }

    /// Runs git with `args` here, to its end or the fetch's.
    fn run(&self, args: &[&str]) -> Result<git::Run, Ended> {
        self.ended()?;
        self.git(&[], args, self.fetch.dropped)
    }

    /// Why the fetch has to end now, if it does.
    fn ended(&self) -> Result<(), Ended> {
        if self.fetch.dropped.load(Ordering::Relaxed) {
            return Err(Ended::Dropped);
        }
        if Instant::now() >= self.fetch.until {
            return Err(Ended::OutOfTime);
        }
        Ok(())
    }

    /// The commits of the wants this repository holds a ref for.
    fn held(&self) -> Result<Vec<String>, Ended> {
        let ran = self.run(&["for-each-ref", "--format=%(objectname)", HELD])?;
        if !ran.ok() {
            return Err(Ended::Refused(git_failed(
                "read the quarantine's refs",
                &ran,
            )));
        }
        Ok(ran.out.lines().map(str::to_owned).collect())
    }

    /// Whether `older` is `newer` or an ancestor of it: git's exit status alone.
    fn reaches(&self, newer: &str, older: &str) -> Result<bool, Ended> {
        Ok(self
            .run(&["merge-base", "--is-ancestor", older, newer])?
            .ok())
    }

    /// Whether this repository holds `oid` and all of its history.
    fn holds_whole(&self, oid: &str) -> Result<bool, Ended> {
        Ok(self.run(&["rev-list", "--objects", "--quiet", oid])?.ok())
    }

    /// **Each want, fetched on its own** (D6.8, D6.9): the clone's named bases the quarantine
    /// lacks first, then each want an already held one does not reach. Answers the wants held.
    fn fetch_each(&self, clone: &Path) -> Result<Vec<ForgeWant>, Ended> {
        (self.fetch.told)(0, FetchPhase::Waiting);
        self.take_bases(clone)?;
        let mut brought = 0;
        let mut held = Vec::new();
        for want in self.fetch.wants {
            self.ended()?;
            let already = self.held()?;
            let mut have = false;
            for one in &already {
                if self.reaches(one, &want.oid)? {
                    have = true;
                    break;
                }
            }
            if !have {
                have = self.fetch_one(&want.oid, &mut brought)?;
            }
            if have {
                self.prune_under(&want.oid)?;
                held.push(want.clone());
            }
        }
        Ok(held)
    }

    /// **Takes each of the clone's named bases the quarantine lacks** from `clone` (D6, r3 ruling
    /// 6), by a local fetch held as every bundle's is ([`FETCHES_WITH`]), so the forge's
    /// negotiation starts from them. One the clone does not hold is passed over.
    fn take_bases(&self, clone: &Path) -> Result<(), Ended> {
        let lacking: Vec<&String> = self
            .fetch
            .bases
            .iter()
            .filter(|base| !holds_commit_in(self, base) && stands_in(clone, base))
            .collect();
        if lacking.is_empty() {
            return Ok(());
        }
        let Some(from) = clone.to_str() else {
            return Ok(());
        };
        // Never `--update-shallow` (#9929): a base the clone holds cut is not taken, so the
        // quarantine records only the cuts its own fetches made, and the forge sends that base.
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            from,
        ];
        let refspecs: Vec<String> = lacking
            .iter()
            .map(|base| format!("+{base}:{HELD}{base}"))
            .collect();
        args.extend(refspecs.iter().map(String::as_str));
        let local: Vec<&str> = FETCHES_WITH.iter().skip(1).step_by(2).copied().collect();
        let objects = self.repo.join("objects");
        let before_files = files_of(&objects);
        self.ended()?;
        let ran = self.git(&local, &args, self.fetch.dropped)?;
        if !ran.ok() {
            // The forge sends them instead: a base the clone could not give costs only speed.
            // git writes what it was sent before it refuses a ref (one the clone holds cut,
            // #9929), so none of it stays: no ref, and no commit without its history.
            for base in &lacking {
                let _ = self.run(&["update-ref", "-d", &format!("{HELD}{base}")]);
            }
            forget_new(&objects, &before_files);
            tracing::info!("purlis: a forge fetch could not take its bases from the clone");
        }
        Ok(())
    }

    /// **Fetches `oid` from the forge** by its exact commit, watching what it brings: ended past
    /// the fetch's bytes (`brought` counting every want's), its time, or a drop. Whether the
    /// quarantine holds it whole after.
    fn fetch_one(&self, oid: &str, brought: &mut u64) -> Result<bool, Ended> {
        let refspec = format!("+{oid}:{HELD}{oid}");
        // The tip alone, whatever is held (#9929): a want whose history parts from a held one's
        // brings none of it. What is held still bounds what the forge sends.
        let args = [
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--no-auto-maintenance",
            "--depth=1",
            self.fetch.address.url(),
            refspec.as_str(),
        ];
        let objects = self.repo.join("objects");
        let before_files = files_of(&objects);
        let before = measure(&objects, usize::MAX);
        let file_stop = before.files.saturating_add(MOST_NEW_FILES);
        let off = AtomicBool::new(false);
        let over = AtomicBool::new(false);
        let done = AtomicBool::new(false);
        let most = self.fetch.most_bytes.saturating_sub(*brought);
        let ran = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut phase = FetchPhase::Waiting;
                while !done.load(Ordering::Relaxed) {
                    let seen = measure(&objects, file_stop);
                    let now = seen.bytes.saturating_sub(before.bytes);
                    if now > 0 {
                        phase = FetchPhase::Fetching;
                    }
                    (self.fetch.told)(*brought + now, phase);
                    if now > most || seen.files > file_stop {
                        over.store(true, Ordering::Relaxed);
                        off.store(true, Ordering::Relaxed);
                    }
                    if self.fetch.dropped.load(Ordering::Relaxed) {
                        off.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(WATCHED_EVERY);
                }
            });
            let ran = self.git(&[], &args, &off);
            done.store(true, Ordering::Relaxed);
            ran
        });
        let ran = match ran {
            Ok(ran) => ran,
            Err(ended) => {
                forget_new(&objects, &before_files);
                return Err(ended);
            }
        };
        // What the fetch wrote anywhere under `objects/`, counted once it has ended too, so a
        // fetch that outran the watching still meets its bound.
        let seen = measure(&objects, file_stop);
        let now = seen.bytes.saturating_sub(before.bytes);
        if over.load(Ordering::Relaxed) || now > most || seen.files > file_stop {
            forget_new(&objects, &before_files);
            return Err(Ended::OverSize {
                most: self.fetch.most_bytes,
            });
        }
        if off.load(Ordering::Relaxed) || ran.code.is_none() {
            forget_new(&objects, &before_files);
            self.ended()?;
            return Err(Ended::OutOfTime);
        }
        *brought += now;
        if !ran.ok() {
            // Not served, or not reached: this want alone is not held, and keeps nothing.
            forget_new(&objects, &before_files);
            return Ok(false);
        }
        (self.fetch.told)(*brought, FetchPhase::Checking);
        // git cut the tip even where its parents are held: it stands on them again.
        self.uncut()?;
        if self.holds_whole(oid)? {
            return Ok(true);
        }
        // Not whole: the ref goes, and so does everything this fetch wrote.
        let _ = self.run(&["update-ref", "-d", &format!("{HELD}{oid}")]);
        forget_new(&objects, &before_files);
        Ok(false)
    }

    /// **Drops each cut commit whose parents this repository holds** from its `shallow` file
    /// (#9929), each read by git run as every git of this fetch is.
    fn uncut(&self) -> Result<(), Ended> {
        let cuts_nothing = |oid: &str| {
            if !an_oid(oid) || !holds_commit_in(self, oid) {
                return true;
            }
            match self.run(&["cat-file", "commit", oid]) {
                // A parent stands only where its own history does, to a cut or to its root.
                Ok(ran) if ran.ok() => super::shallow::parents_of(&ran.out).all(|parent| {
                    holds_commit_in(self, parent)
                        && self
                            .run(&["rev-list", "--quiet", parent])
                            .is_ok_and(|ran| ran.ok())
                }),
                _ => false,
            }
        };
        super::shallow::uncut(self.repo, cuts_nothing).map_err(|why| {
            Ended::Refused(Refused::Git(format!(
                "the quarantine's shallow history could not be kept: {why}"
            )))
        })
    }

    /// **Lets go of each held ref that `oid` reaches** but its own (D6.7, r3 B8), so held refs
    /// do not only grow.
    fn prune_under(&self, oid: &str) -> Result<(), Ended> {
        for one in self.held()? {
            if one != oid && self.reaches(oid, &one)? {
                let ran = self.run(&["update-ref", "-d", &format!("{HELD}{one}")])?;
                if !ran.ok() {
                    return Err(Ended::Refused(git_failed("let go of a held ref", &ran)));
                }
            }
        }
        Ok(())
    }

    /// Ends the fetch's time here: its mark taken off where it ended cleanly, so the next fetch
    /// builds on it; kept where it did not, so the next makes the repository again from nothing.
    fn leave(&self, clean: bool) {
        if clean {
            let _ = std::fs::remove_file(self.repo.join(FETCHING));
        }
    }
}

/// Whether `clone` holds commit `oid` with its history, not as a refused bundle left it (#10463).
fn stands_in(clone: &Path, oid: &str) -> bool {
    holds_with_history(clone, &[oid]).unwrap_or(false)
}

/// Whether the quarantine of `at` holds commit `oid`.
fn holds_commit_in(at: &Quarantine<'_>, oid: &str) -> bool {
    at.run(&["cat-file", "-e", &format!("{oid}^{{commit}}")])
        .is_ok_and(|ran| ran.ok())
}

/// **Hands `clone` the ancestry of `held`** (D6.6, D6.10): a bundle of their held refs, leaving
/// out the named bases the quarantine holds, taken by the host-only entry
/// [`super::receive_forge`]. Answers the wants the clone holds at their forge refs after.
fn entered(
    at: &Quarantine<'_>,
    clone: &Path,
    fetch: &Fetch<'_>,
    held: &[ForgeWant],
) -> Result<Vec<ForgeWant>, Ended> {
    if held.is_empty() {
        return Ok(Vec::new());
    }
    at.ended()?;
    (fetch.told)(0, FetchPhase::Entering);
    let lacking: Vec<&ForgeWant> = held
        .iter()
        .filter(|want| !stands_in(clone, &want.oid))
        .collect();
    let bundle = at.scratch.join("forge.bundle");
    let bundled = if lacking.is_empty() {
        None
    } else {
        let mut args: Vec<String> = vec!["bundle".into(), "create".into(), "--quiet".into()];
        args.push(bundle.to_string_lossy().into_owned());
        args.extend(lacking.iter().map(|want| format!("{HELD}{}", want.oid)));
        let bases: Vec<&String> = fetch
            .bases
            .iter()
            .filter(|base| holds_commit_in(at, base) && stands_in(clone, base))
            .collect();
        if !bases.is_empty() {
            args.push("--not".into());
            args.extend(bases.iter().map(|base| (*base).clone()));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = at.run(&args)?;
        if !ran.ok() {
            return Err(Ended::Refused(git_failed(
                "bundle what the forge sent",
                &ran,
            )));
        }
        Some(bundle.as_path())
    };
    let refs: Vec<(Ref, String)> = held
        .iter()
        .map(|want| {
            (
                Ref {
                    name: format!("{FORGE}{}", want.role.word()),
                    oid: want.oid.clone(),
                },
                format!("{HELD}{}", want.oid),
            )
        })
        .collect();
    let cut = cut_of(at, &lacking)?;
    let taken = super::receive_forge(clone, bundled, &refs, &cut)?;
    Ok(held
        .iter()
        .filter(|want| {
            taken.iter().any(|one| {
                one.name == format!("{FORGE}{}", want.role.word()) && one.oid == want.oid
            })
        })
        .cloned()
        .collect())
}

/// **The commits the quarantine holds without their parents that a bundle of `lacking` carries**
/// (#9929): each line of the `shallow` file git wrote there that one of them reaches, for the clone
/// to record before it takes the bundle.
fn cut_of(at: &Quarantine<'_>, lacking: &[&ForgeWant]) -> Result<Vec<String>, Ended> {
    let Ok(file) = std::fs::symlink_metadata(at.repo.join("shallow")) else {
        return Ok(Vec::new());
    };
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let written = std::fs::read_to_string(at.repo.join("shallow")).unwrap_or_default();
    let mut cut = Vec::new();
    for oid in written.lines().filter(|oid| an_oid(oid)) {
        for want in lacking {
            if at.reaches(&want.oid, oid)? {
                cut.push(oid.to_owned());
                break;
            }
        }
    }
    Ok(cut)
}

/// What lies under a folder: its files and the bytes they are charged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Measured {
    files: usize,
    bytes: u64,
}

/// What every file under `folder`, however deep, comes to: git writes loose objects in folders of
/// their own and temporary files beside packs, and all of it counts against a fetch. Each file
/// is charged at least [`FILE_CHARGE`], a link counts as a file and is never followed, and the
/// walk stops once the files pass `stop_past`, keeping no list, so what a forge writes cannot
/// make a look at it cost more than that.
fn measure(folder: &Path, stop_past: usize) -> Measured {
    fn walk(folder: &Path, into: &mut Measured, stop_past: usize) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            if into.files > stop_past {
                return;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&entry.path(), into, stop_past),
                Ok(_) => {
                    let len = entry.metadata().map_or(0, |meta| meta.len());
                    into.files += 1;
                    into.bytes = into.bytes.saturating_add(len.max(FILE_CHARGE));
                }
                Err(_) => {}
            }
        }
    }
    let mut found = Measured::default();
    walk(folder, &mut found, stop_past);
    found
}

/// The bytes [`measure`] charges for `folder`.
#[cfg(test)]
fn size_of(folder: &Path) -> u64 {
    measure(folder, usize::MAX).bytes
}

/// Every file under `folder` (a link is a file here, never followed), however deep: what a fetch
/// is about to start from, taken once before it, so it is only ever as large as the repository.
fn files_of(folder: &Path) -> std::collections::BTreeSet<PathBuf> {
    fn walk(folder: &Path, into: &mut std::collections::BTreeSet<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&entry.path(), into),
                Ok(_) => {
                    into.insert(entry.path());
                }
                Err(_) => {}
            }
        }
    }
    let mut found = std::collections::BTreeSet::new();
    walk(folder, &mut found);
    found
}

/// Removes every file under `objects` that `before` did not hold: what a fetch that did not end
/// in a held want wrote, whether a temporary file, a loose object or a finished pack. It removes
/// as it walks and keeps no list of what it removes.
fn forget_new(objects: &Path, before: &std::collections::BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(objects) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => forget_new(&path, before),
            Ok(_) if !before.contains(&path) => {
                let _ = std::fs::remove_file(&path);
            }
            _ => {}
        }
    }
}

/// **The quarantine's ends** (D6.16), checked as the host starts: each repository of the code
/// store at `store` that no project kept in `projects` has fetched into, or that no fetch has
/// used for [`KEPT_UNUSED`] by `now`, is removed, and so is anything there that is not a
/// repository the host made: a file, a link, a folder with no use recorded. Answers how many
/// repositories it removed.
pub fn sweep(store: &Path, projects: &Path, now: SystemTime) -> usize {
    // A scratch folder of a fetch the host's end cut off: one older than the longest a fetch may
    // run is no fetch's, and a younger one may be a host that is serving still.
    let longest = Duration::from_secs(purlis_session_protocol::code::LONGEST_TRANSFER_SECS);
    if let Ok(entries) = std::fs::read_dir(store) {
        for entry in entries.flatten() {
            let stale = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|made| now.duration_since(made).is_ok_and(|age| age >= longest));
            if stale
                && entry.file_name().to_string_lossy().starts_with(".fetch-")
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let root = store.join(super::store::QUARANTINE);
    let Ok(found) = std::fs::symlink_metadata(&root) else {
        return 0;
    };
    if !found.is_dir() {
        return 0;
    }
    sweep_under(&root, projects, now, 0)
}

fn sweep_under(folder: &Path, projects: &Path, now: SystemTime, depth: usize) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() == super::store::MADE {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_dir() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if entry.file_name().to_string_lossy().ends_with(".git") {
            if !still_used(&path, projects, now) {
                let _ = std::fs::remove_dir_all(&path);
                removed += 1;
            }
        } else if depth <= MOST_PARTS {
            removed += sweep_under(&path, projects, now, depth + 1);
            // An owner's folder that holds nothing more goes with its last repository.
            let _ = std::fs::remove_dir(&path);
        } else {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
    removed
}

/// Whether the repository at `repo` was used within [`KEPT_UNUSED`] of `now` by a project kept
/// in `projects`.
fn still_used(repo: &Path, projects: &Path, now: SystemTime) -> bool {
    let file = repo.join(USED_BY);
    let Ok(meta) = std::fs::symlink_metadata(&file) else {
        return false;
    };
    let recent = meta
        .modified()
        .ok()
        .and_then(|at| now.duration_since(at).ok())
        .is_some_and(|age| age < KEPT_UNUSED)
        || meta.modified().is_ok_and(|at| at > now);
    recent
        && std::fs::read_to_string(&file).is_ok_and(|ids| {
            ids.lines()
                .any(|id| a_plain_part(id) && std::fs::symlink_metadata(projects.join(id)).is_ok())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarantine repository's `objects/` folder, holding one finished pack.
    fn objects_with_a_pack() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let objects = home.path().join("objects");
        std::fs::create_dir_all(objects.join("pack")).unwrap();
        std::fs::write(objects.join("pack").join("pack-old.pack"), vec![0; 100]).unwrap();
        (home, objects)
    }

    /// Loose objects, as git writes them in a folder of their own: `count` files of `bytes` each.
    fn write_loose_objects(objects: &Path, count: usize, bytes: usize) {
        let folder = objects.join("ab");
        std::fs::create_dir_all(&folder).unwrap();
        for at in 0..count {
            std::fs::write(folder.join(format!("{at:038x}")), vec![1; bytes]).unwrap();
        }
    }

    #[test]
    fn a_size_counts_loose_objects_in_their_own_folders_and_not_the_packs_alone() {
        let (_home, objects) = objects_with_a_pack();
        let before = size_of(&objects);
        assert_eq!(before, FILE_CHARGE);

        write_loose_objects(&objects, 4, 10_000);

        let brought = size_of(&objects).saturating_sub(before);
        assert_eq!(brought, 40_000);
        // The watcher's test, against a bound of 1,000 bytes: past it.
        assert!(brought > 1_000);
        // The packs alone saw none of it.
        assert_eq!(size_of(&objects.join("pack")), FILE_CHARGE);
    }

    #[test]
    fn a_file_of_a_few_bytes_is_charged_a_block() {
        let (_home, objects) = objects_with_a_pack();
        let before = size_of(&objects);

        write_loose_objects(&objects, 10, 3);

        assert_eq!(size_of(&objects) - before, 10 * FILE_CHARGE);
    }

    #[test]
    fn a_look_stops_once_the_files_pass_the_cap_and_does_not_count_them_all() {
        let (_home, objects) = objects_with_a_pack();
        write_loose_objects(&objects, 50, 1);

        let seen = measure(&objects, 10);

        assert!(seen.files > 10);
        assert!(seen.files < 51);
        assert_eq!(measure(&objects, usize::MAX).files, 51);
    }

    #[test]
    fn what_a_fetch_wrote_anywhere_under_objects_is_removed_and_what_was_there_stays() {
        let (_home, objects) = objects_with_a_pack();
        let before = files_of(&objects);
        write_loose_objects(&objects, 4, 1_000);
        std::fs::write(objects.join("pack").join("pack-new.pack"), vec![2; 50]).unwrap();
        std::fs::write(objects.join("pack").join("tmp_pack_x"), vec![3; 50]).unwrap();

        forget_new(&objects, &before);

        assert_eq!(files_of(&objects), before);
        assert_eq!(size_of(&objects), FILE_CHARGE);
    }

    #[test]
    fn a_link_under_objects_is_a_file_and_is_never_followed() {
        let (home, objects) = objects_with_a_pack();
        let outside = home.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("big"), vec![0; 100_000]).unwrap();
        std::os::unix::fs::symlink(&outside, objects.join("ab")).unwrap();

        assert!(size_of(&objects) < 100_000);
        assert!(
            files_of(&objects)
                .iter()
                .all(|file| !file.starts_with(&outside))
        );
    }

    #[test]
    fn a_scratch_folder_is_swept_only_once_it_is_older_than_the_longest_fetch() {
        let store = tempfile::tempdir().unwrap();
        let scratch = store.path().join(".fetch-abc");
        std::fs::create_dir(&scratch).unwrap();
        let projects = store.path().join("projects");
        let longest = Duration::from_secs(purlis_session_protocol::code::LONGEST_TRANSFER_SECS);

        sweep(store.path(), &projects, SystemTime::now());
        assert!(
            scratch.exists(),
            "a young scratch may be a host serving still"
        );

        sweep(
            store.path(),
            &projects,
            SystemTime::now() + longest + Duration::from_secs(60),
        );
        assert!(!scratch.exists());
    }
}
