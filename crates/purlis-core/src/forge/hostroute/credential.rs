// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The forge credentials a native SSH host holds** (#10267), in [`FILE`] of a folder of their
//! own in purlis's directory of the host's config home ([`FORGE_HOST_DIR`]). **Chats are held out
//! of the whole folder**, so out of the file a write makes beside it too, which a crash could
//! leave there.
//!
//! - **Only a token its owner narrowed is kept** ([`scoped_token`]): a GitHub fine-grained token or
//!   a GitLab access token. A classic token and an OAuth one reach everything their owner can, and
//!   are refused.
//! - **It is served for the repos it was given for alone** ([`HostCredentials`]), each by its path
//!   and the forge's own id for it. The push gate asks the forge for that id again at each push
//!   ([`super::gate`]), so a repo renamed into a confirmed path is sent nothing. A read is not
//!   asked about again.
//! - **Every request reads the file again**, so a revoked credential stops the next request, in a
//!   chat that runs already too.
//! - **It fails closed.** A file that cannot be read safely, or is not as this module writes it,
//!   serves nothing and is never written over; [`revoke`] removes it whole, since what it may
//!   still hold cannot be told.
//! - **No token is in anything said of it**: [`Status`], every refusal and every `Debug` line.
//!
//! **Tier** (ADR 0069): Machine, device-bound. `0600` in a `0700` folder, denied to every
//! chat, reading and writing ([`crate::sandbox`]). Not rebuildable: the person pastes a token again.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use purlis_same_user::PrivateDirectory;
use purlis_session_protocol::session::{ProgramKind, RunSandbox};
use rustix::fs::FlockOperation;
use rustix::io::Errno;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::forge::Kind;
use crate::forge::confirmed::address_of;
use crate::forge::credential::scoped_token;
use crate::forge::proxy::{
    self, AllowedRepo, Credential, CredentialError, CredentialRequest, CredentialSource, TokenKind,
};
use crate::heldact::{InUse, Leave};
use crate::machine::FORGE_HOST_DIR;
use crate::mergehold::Base;
use crate::secrets::keyring::Secret;

/// The file, in [`FORGE_HOST_DIR`].
pub const FILE: &str = "credentials.json";

/// **The record that a program that could read this folder ran on this machine**, in
/// [`FORGE_HOST_DIR`]: while it is there no credential is kept, whichever desktop gives it. Only a
/// person takes it away, on the machine.
pub const RAN_UNHELD: &str = "ran-without-the-sandbox";

/// The folders the push gate reads pushes in ([`super::gate`]), which go with the credentials.
pub(super) const QUARANTINES: &str = "quarantine";
pub(super) const OBJECTS: &str = "objects";

/// The lock each read-modify-write of [`FILE`] takes.
const LOCK: &str = "forge-host-credentials.lock";

/// The lock each git that reads with a token holds a share of, while it runs ([`leave_to_read`]).
const READING: &str = "forge-host-reading.lock";

/// How often a git that reads with a token looks whether the token is still held.
const LOOKS: Duration = Duration::from_millis(250);

/// How long the gits that read with a token are waited for once it is gone: many [`LOOKS`].
const READS_END: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });

const VERSION: u64 = 1;

/// The most repos one credential is given for: a project has a few dozen at most.
pub const MOST_REPOS: usize = 256;

/// The longest a project's id is.
const MOST_PROJECT: usize = 128;

/// A repo a credential is given for, as the person's desktop read it from the forge with that
/// credential: a chat's route is made from it with no forge asked ([`super::route`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostRepo {
    pub path: String,
    /// The forge's own id for it.
    pub repo_id: u64,
    /// Its default branch then, which no push moves. The host's gate reads it again at each push.
    pub default_branch: String,
    /// GitHub's GraphQL id for it, where the forge gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
}

/// A token in a [`Given`]: wiped as it is dropped, and in no `Debug` line.
pub struct Token(Zeroizing<String>);

impl Token {
    pub fn new(token: String) -> Self {
        Self(Zeroizing::new(token))
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(***)")
    }
}

impl Serialize for Token {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Token {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        String::deserialize(from).map(Self::new)
    }
}

/// **A credential as the window gives it to the host**: one line of JSON on the command's standard
/// input, never an argument, which other programs of the machine can read.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// The project's id, as a start names it.
    pub project: String,
    /// `github` or `gitlab`.
    pub kind: String,
    /// The forge's host, with its port where its web address has one.
    pub host: String,
    pub token: Token,
    pub repos: Vec<HostRepo>,
}

/// **What is said of a credential the host holds**: everything but the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub project: String,
    pub kind: String,
    pub host: String,
    pub repos: Vec<HostRepo>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    version: u64,
    credentials: Vec<Given>,
}

impl Kept {
    fn none() -> Self {
        Self {
            version: VERSION,
            credentials: Vec::new(),
        }
    }
}

/// Why `given` is not one this host keeps, or nothing.
fn refused(given: &Given) -> Result<(), String> {
    if given.project.is_empty()
        || given.project.len() > MOST_PROJECT
        || !given.project.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err("the credential names no project purlis knows the shape of".to_owned());
    }
    let kind = Kind::parse(&given.kind)
        .ok_or_else(|| "the credential names no forge purlis knows".to_owned())?;
    if scoped_token(&given.token.0)? != kind {
        return Err(format!(
            "the token is not one of {}'s: paste a token made on that forge",
            given.host
        ));
    }
    if given.repos.is_empty() {
        return Err("the credential is given for no repo".to_owned());
    }
    if given.repos.len() > MOST_REPOS {
        return Err(format!(
            "the credential is given for more than {MOST_REPOS} repos"
        ));
    }
    let (host, port) = address_of(&given.host);
    // One spelling a host, so a revoked credential has no twin under another.
    if given.host != host && (port == 443 || given.host != format!("{host}:{port}")) {
        return Err(format!(
            "the credential names the forge {} in a spelling purlis does not keep",
            given.host
        ));
    }
    let mut paths = std::collections::BTreeSet::new();
    for repo in &given.repos {
        let allowed = AllowedRepo::new(
            proxy_kind(kind),
            &host,
            port,
            &repo.path,
            &repo.default_branch,
        )
        .map_err(|bad| format!("the credential names a repo purlis cannot reach: {bad}"))?;
        // Kept as a request's path is compared, so a repo spelled otherwise is never kept and
        // then never served.
        if allowed.path() != repo.path || allowed.host() != host {
            return Err(format!(
                "the credential names {} on {} in a spelling purlis does not keep",
                repo.path, given.host
            ));
        }
        if Base::try_from(repo.default_branch.as_str()).is_err() {
            return Err(format!(
                "the credential names no default branch for {}",
                repo.path
            ));
        }
        if repo.repo_id == 0 {
            return Err(format!("the credential names no id for {}", repo.path));
        }
        if !paths.insert(&repo.path) {
            return Err(format!("the credential names {} twice", repo.path));
        }
    }
    Ok(())
}

pub(super) fn proxy_kind(kind: Kind) -> proxy::Kind {
    match kind {
        Kind::GitHub => proxy::Kind::GitHub,
        Kind::GitLab => proxy::Kind::GitLab,
    }
}

/// Where [`FILE`] is under the config home `config_root`.
pub fn path(config_root: &Path) -> PathBuf {
    folder_path(config_root).join(FILE)
}

/// Where the folder of it is, which chats are held out of.
pub(super) fn folder_path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(FORGE_HOST_DIR)
}

/// The folder [`FILE`] is in, made where it is not there.
fn folder(config_root: &Path) -> io::Result<PrivateDirectory> {
    PrivateDirectory::open(&crate::machine::dir(config_root))?.open_dir(FORGE_HOST_DIR, true)
}

/// What the file holds, or why it is not read. Each entry is checked as it was when it was given,
/// so a file changed by hand gives a chat nothing more than the window could.
fn read(config_root: &Path) -> Result<Kept, String> {
    let text = match purlis_same_user::read_private_file(&path(config_root)) {
        Ok(text) => Zeroizing::new(text),
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Kept::none()),
        Err(why) => {
            return Err(format!(
                "this host's forge {FILE} could not be read safely: {why}"
            ));
        }
    };
    // The parser's own words may quote what it read, so they are not passed on.
    let kept: Kept = serde_json::from_str(&text)
        .map_err(|_| format!("this host's forge {FILE} is not as purlis writes it"))?;
    if kept.version != VERSION {
        return Err(format!(
            "this host's forge {FILE} is of another version of purlis"
        ));
    }
    for given in &kept.credentials {
        refused(given).map_err(|_| {
            format!("this host's forge {FILE} holds a credential purlis does not keep")
        })?;
    }
    Ok(kept)
}

fn write(config_root: &Path, kept: &Kept) -> Result<(), String> {
    let text = Zeroizing::new(
        serde_json::to_string(kept).map_err(|_| format!("{FILE} could not be written as JSON"))?,
    );
    if text.len() as u64 > purlis_same_user::A_PRIVATE_FILE_IS_AT_MOST {
        return Err(
            "this host holds too many forge credentials: revoke one it no longer needs".to_owned(),
        );
    }
    folder(config_root)
        .and_then(|dir| dir.replace_file(FILE, text.as_bytes()))
        .map_err(|why| format!("this host's forge {FILE} could not be written: {why}"))
}

/// Removes what a write that never ended left beside [`FILE`]: it may hold a token that is revoked
/// since. Called under the lock, so no write is under way.
fn sweep(config_root: &Path) -> Result<(), String> {
    let left = |why: io::Error| {
        format!("what an earlier write left beside this host's forge {FILE} stays: {why}")
    };
    let folder = folder(config_root).map_err(left)?;
    for name in folder.names().map_err(left)? {
        // The name [`PrivateDirectory::replace_file`] writes under, and nothing else that is here.
        if name.starts_with(&format!(".{FILE}.")) {
            folder.remove_file(&name).map_err(left)?;
        }
    }
    Ok(())
}

/// The lock, or a refusal: without it, a credential given as another is revoked could write the
/// revoked one back.
fn locked(config_root: &Path) -> Result<crate::machine::Lock, String> {
    let lock = crate::machine::Lock::named(config_root, LOCK);
    if lock.held() {
        Ok(lock)
    } else {
        Err(format!(
            "this host's forge {FILE} could not be locked, so nothing was changed"
        ))
    }
}

/// **Keeps `given`**, in place of the one its project had on that forge host. Refused, and nothing
/// written, where the token reaches more than its repos by its kind, the file cannot be read, or a
/// program that could read it ran here ([`RAN_UNHELD`]).
pub fn set(config_root: &Path, given: Given) -> Result<(), String> {
    refused(&given)?;
    let _locked = locked(config_root)?;
    let mark = folder_path(config_root).join(RAN_UNHELD);
    if !not_there(&mark) {
        return Err(format!(
            "a chat ran on this machine without the sandbox, and could still read a token kept \
             here, so none is kept. Once you trust the machine again, delete {} on it",
            mark.display()
        ));
    }
    sweep(config_root)?;
    let mut kept = read(config_root)?;
    kept.credentials
        .retain(|held| held.project != given.project || held.host != given.host);
    kept.credentials.push(given);
    write(config_root, &kept)
}

/// **Revokes `project`'s credential on `host`**, or each it has where `host` is none; whether there
/// was one. The next request of a chat that runs finds none. A file that cannot be read is removed
/// whole: it serves nothing, and whether it still holds this token cannot be told.
pub fn revoke(config_root: &Path, project: &str, host: Option<&str>) -> Result<bool, String> {
    let _locked = locked(config_root)?;
    sweep(config_root)?;
    let Ok(mut kept) = read(config_root) else {
        folder(config_root)
            .and_then(|dir| dir.remove_file(FILE))
            .map_err(|why| format!("this host's forge {FILE} could not be removed: {why}"))?;
        return Ok(true);
    };
    let before = kept.credentials.len();
    kept.credentials
        .retain(|held| held.project != project || host.is_some_and(|host| held.host != host));
    if kept.credentials.len() == before {
        return Ok(false);
    }
    write(config_root, &kept)?;
    Ok(true)
}

/// **Leave for one git to read `repo_id` with the token held for `project` on `host`**: refused
/// where none is held. It is taken back within [`LOOKS`] of the token going, or another taking its
/// place, whichever process of this machine did it. While it is held, [`reads_ended`] waits.
pub(super) fn leave_to_read(config_root: &Path, project: &str, host: &str, repo_id: u64) -> Leave {
    let (config_root, project, host) = (
        config_root.to_path_buf(),
        project.to_owned(),
        host.to_owned(),
    );
    Arc::new(move || {
        let held = {
            let (config_root, project, host) = (config_root.clone(), project.clone(), host.clone());
            move || {
                let kept = read(&config_root).ok()?.credentials.into_iter();
                kept.filter(|one| one.project == project && one.host == host)
                    .find(|one| one.repos.iter().any(|repo| repo.repo_id == repo_id))
                    .map(|one| one.token.0)
            }
        };
        let not_told = |why: io::Error| {
            format!("purlis could not note that it reads with this machine's token ({why})")
        };
        let lock = crate::machine::locks_dir(&config_root)
            .and_then(|dir| std::fs::File::create(dir.join(READING)))
            .map_err(not_told)?;
        rustix::fs::flock(&lock, FlockOperation::NonBlockingLockShared).map_err(|why| {
            if why == Errno::WOULDBLOCK {
                "this machine's forge tokens are being removed".to_owned()
            } else {
                not_told(why.into())
            }
        })?;
        // Looked at under the lock: a token removed before this is not read with, and one removed
        // after it is waited for.
        let token = held().ok_or("this machine holds no token for this repo now")?;
        let called_off = Arc::new(AtomicBool::new(false));
        let (until, over) = std::sync::mpsc::channel::<()>();
        let raised = called_off.clone();
        std::thread::Builder::new()
            .name("forge-token-watch".to_owned())
            .spawn(move || {
                while over.recv_timeout(LOOKS) == Err(RecvTimeoutError::Timeout) {
                    if held().is_none_or(|now| now != token) {
                        raised.store(true, Ordering::Release);
                        return;
                    }
                }
            })
            .map_err(not_told)?;
        Ok(InUse {
            called_off,
            lock,
            until: Box::new(until),
        })
    })
}

/// **Waits until no git on this machine reads with a token**, whichever process runs it, and keeps
/// others from starting until the answer is dropped. Called once the tokens are gone, which ends
/// each within [`LOOKS`]: what it had read, and the token, are in its memory until then.
fn reads_ended(config_root: &Path) -> Result<Option<std::fs::File>, String> {
    let not_told =
        |why: io::Error| format!("whether git still reads with a token could not be told: {why}");
    let at = crate::machine::charterd(config_root).join(READING);
    // For writing too: some file systems lock no other for one alone.
    let opened = std::fs::File::options().read(true).write(true).open(at);
    let lock = match opened {
        Ok(lock) => lock,
        // No git ever read here.
        Err(why)
            if matches!(
                why.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(why) => return Err(not_told(why)),
    };
    let deadline = Instant::now() + READS_END;
    while let Err(why) = rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive) {
        if why != Errno::WOULDBLOCK {
            return Err(not_told(why.into()));
        }
        if Instant::now() >= deadline {
            return Err("a git process here still reads a repo with a token this machine held; if it does not \
                 end, stop the git processes left on this machine"
                .to_owned());
        }
        std::thread::sleep(LOOKS / 5);
    }
    Ok(Some(lock))
}

/// **Forgets every credential this host holds**, as the desktop that gave them lets the host go,
/// and what its push gate read with them.
pub fn revoke_all(config_root: &Path) -> Result<(), String> {
    let _locked = locked(config_root)?;
    all_removed(config_root)
}

/// [`revoke_all`], under the lock.
fn all_removed(config_root: &Path) -> Result<(), String> {
    sweep(config_root)?;
    match folder(config_root).and_then(|dir| dir.remove_file(FILE)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => {
            return Err(format!(
                "this host's forge {FILE} could not be removed: {why}"
            ));
        }
        _ => {}
    }
    let _none_reads = reads_ended(config_root)?;
    for read in [QUARANTINES, OBJECTS] {
        // A push being read may write into it as it goes, so it is tried again.
        let mut left = Ok(());
        for _ in 0..3 {
            left = match std::fs::remove_dir_all(folder_path(config_root).join(read)) {
                Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
                _ => Ok(()),
            };
            if left.is_ok() {
                break;
            }
        }
        left.map_err(|why| format!("what this host's push gate read could not be removed: {why}"))?;
    }
    Ok(())
}

/// **A program with no sandbox that holds its files runs as the user this host's tokens are
/// readable to**, so the host forgets every one of them before it starts one, and refuses the start
/// where it cannot. Which program that is, is what the desktop marks the host by
/// ([`crate::runnertaint::taints`]). Any other start leaves them.
///
/// **It is recorded first, under the lock [`set`] takes** ([`RAN_UNHELD`]), on a machine that holds
/// none too: a token given while that program starts, runs, or after it, by a desktop that never
/// heard of it, is not kept. **A machine paired with a desktop may be given one at any time**, so it
/// refuses the start where the record or the removal fails, whatever it holds now. This runs at
/// every such start on any machine: one that is paired with none and holds none starts its chats
/// whether or not the record is written.
pub fn forgotten_unless_held(
    config_root: Option<&Path>,
    kind: ProgramKind,
    ran: &RunSandbox,
) -> Result<(), String> {
    let Some(config_root) = config_root else {
        return Ok(());
    };
    if !crate::runnertaint::taints(kind, Some(ran)) {
        return Ok(());
    }
    // Held to the end where it is had: what is there is looked at with no token given meanwhile.
    let lock = locked(config_root);
    let recorded = || {
        if folder_path(config_root).join(RAN_UNHELD).is_file() {
            return Ok(());
        }
        folder(config_root)
            .and_then(|dir| dir.replace_file(RAN_UNHELD, b""))
            .map_err(|why| format!("that such a chat ran could not be recorded: {why}"))
    };
    let done = match &lock {
        Ok(_) => recorded().and_then(|()| all_removed(config_root)),
        Err(why) => Err(why.clone()),
    };
    match done {
        Err(why)
            if !paired(config_root)
                && holds_none(config_root)
                && reads_ended(config_root).is_ok() =>
        {
            tracing::warn!("purlis: a chat starts without the sandbox and is not recorded ({why})");
            Ok(())
        }
        done => done.map_err(|why| {
            format!(
                "a chat without the sandbox could read the forge tokens this machine is given, \
                 and purlis could not make sure there is none ({why}), so the chat was not started"
            )
        }),
    }
}

/// Whether a desktop is paired with this machine, so may give it a credential: so too where that
/// cannot be told.
fn paired(config_root: &Path) -> bool {
    !matches!(crate::runnerlink::answering(config_root), Ok(None))
}

/// Whether no credential is here, nor what a write of one left: not where that cannot be told.
fn holds_none(config_root: &Path) -> bool {
    match std::fs::read_dir(folder_path(config_root)) {
        Err(why) => why.kind() == io::ErrorKind::NotFound,
        Ok(mut names) => names
            .all(|name| name.is_ok_and(|name| !name.file_name().to_string_lossy().contains(FILE))),
    }
}

/// Whether nothing is at `path`: not where it cannot be looked at.
fn not_there(path: &Path) -> bool {
    matches!(
        std::fs::symlink_metadata(path),
        Err(why) if why.kind() == io::ErrorKind::NotFound
    )
}

/// The longest line [`asked_on`] reads: what a file kept may hold, and the ask around it.
const MOST_LINE: u64 = purlis_same_user::A_PRIVATE_FILE_IS_AT_MOST + 1024;

/// **What the desktop asks of the host's credentials**, one line of JSON on the standard input of
/// `purlis bridge --forge-credential`, never an argument: other programs of the machine read those.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    Set {
        given: Given,
    },
    Revoke {
        project: String,
        host: Option<String>,
    },
    RevokeAll,
    Status {
        project: String,
    },
}

/// [`asked`], for the one line `input` holds. It may hold a token, so it is wiped as it is dropped.
pub fn asked_on(config_root: &Path, input: &mut dyn io::BufRead) -> Result<String, String> {
    use io::{BufRead as _, Read as _};
    let mut line = Zeroizing::new(String::new());
    input
        .take(MOST_LINE)
        .read_line(&mut line)
        .map_err(|why| format!("what the desktop asked could not be read: {why}"))?;
    asked(config_root, &line)
}

/// **Does what `line` asks**, and answers what the host holds for the project after it, as JSON.
pub fn asked(config_root: &Path, line: &str) -> Result<String, String> {
    // The parser's own words may quote the line, so they are not passed on.
    let ask: Ask = serde_json::from_str(line.trim())
        .map_err(|_| "what the desktop asked of this host's credentials was not read".to_owned())?;
    let held = match ask {
        Ask::Set { given } => {
            let project = given.project.clone();
            set(config_root, given)?;
            status_of(config_root, &project)?
        }
        Ask::Revoke { project, host } => {
            revoke(config_root, &project, host.as_deref())?;
            status_of(config_root, &project)?
        }
        Ask::RevokeAll => {
            revoke_all(config_root)?;
            Vec::new()
        }
        Ask::Status { project } => status_of(config_root, &project)?,
    };
    serde_json::to_string(&held).map_err(|why| why.to_string())
}

/// **What this host holds**, for the window: never a token.
pub fn status(config_root: &Path) -> Result<Vec<Status>, String> {
    Ok(read(config_root)?
        .credentials
        .into_iter()
        .map(|held| Status {
            project: held.project,
            kind: held.kind,
            host: held.host,
            repos: held.repos,
        })
        .collect())
}

/// **What this host holds for `project`**: what its chats' own forge route is made for. None where
/// it holds none, and the chat's route is the desktop's over the link.
pub fn status_of(config_root: &Path, project: &str) -> Result<Vec<Status>, String> {
    let mut held = status(config_root)?;
    held.retain(|held| held.project == project);
    Ok(held)
}

/// **The proxy's credential source on a native host**: `project`'s credentials there, read from the
/// file at every request and kept nowhere.
pub struct HostCredentials {
    config_root: PathBuf,
    project: String,
}

impl HostCredentials {
    pub fn new(config_root: &Path, project: &str) -> Self {
        Self {
            config_root: config_root.to_path_buf(),
            project: project.to_owned(),
        }
    }

    /// The credential held for `request`'s forge host, whatever its repo.
    fn on_its_host(&self, request: &CredentialRequest) -> Result<Option<Given>, String> {
        Ok(read(&self.config_root)?
            .credentials
            .into_iter()
            .find(|held| {
                let (host, port) = address_of(&held.host);
                held.project == self.project
                    && Kind::parse(&held.kind).map(proxy_kind) == Some(request.kind)
                    && host == request.host
                    && port == request.port
            }))
    }
}

/// Whether `held` is given for what `request` asks. A request for a repo names it by path and by
/// the forge's id, and both must be the ones given. The few reads the proxy lets out of any repo
/// name neither.
fn is_for(held: &Given, request: &CredentialRequest) -> bool {
    match request.repo_id {
        Some(id) => held
            .repos
            .iter()
            .any(|repo| repo.repo_id == id && repo.path == request.repo),
        None => request.repo.is_empty(),
    }
}

/// **What git is answered on a native host** (#10267), started by the host's own git as
/// [`super::githelper::HOST_HELPER_ARG`]: the user name and token held for `project` on
/// the forge `asked` for over HTTPS, or nothing. Which repo is asked for is the caller's own URL:
/// only the host's gate starts this git, for a repo of the credential.
pub(in crate::forge) fn for_git(
    config_root: &Path,
    project: &str,
    protocol: &str,
    asked: &str,
) -> Option<Zeroizing<String>> {
    if protocol != "https" {
        return None;
    }
    let held = read(config_root)
        .ok()?
        .credentials
        .into_iter()
        .find(|held| held.project == project && held.host == asked)?;
    let user = match Kind::parse(&held.kind)? {
        Kind::GitHub => "x-access-token",
        Kind::GitLab => "oauth2",
    };
    Some(Zeroizing::new(format!(
        "username={user}\npassword={}\n",
        held.token.0.as_str()
    )))
}

impl CredentialSource for HostCredentials {
    fn credential_for(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        let held = self
            .on_its_host(request)
            .ok()
            .flatten()
            .filter(|held| is_for(held, request))
            .ok_or(CredentialError::Unavailable)?;
        Ok(Credential {
            token_kind: TokenKind::Pat,
            secret: Secret::new(held.token.0.to_string()),
            account: Some(format!("native-host/{}/{}", held.project, held.host)),
        })
    }

    fn none_said(&self, request: &CredentialRequest) -> Option<String> {
        let host = &request.host;
        Some(match self.on_its_host(request) {
            Err(why) => format!(
                "{why}, so nothing was sent to {host}. The person can revoke this host's forge \
                 credential in Settings › Pools and paste a new one."
            ),
            Ok(None) => format!(
                "This machine holds no credential for {host} now: the person revoked it, or gave \
                 none. Nothing was sent. The person can paste one in Settings › Pools."
            ),
            Ok(Some(_)) => format!(
                "This machine's credential for {host} was not given for {}. Nothing was sent. The \
                 person can paste one that names this repo in Settings › Pools.",
                if request.repo.is_empty() {
                    "this request"
                } else {
                    &request.repo
                }
            ),
        })
    }
}

#[cfg(test)]
mod tests;
