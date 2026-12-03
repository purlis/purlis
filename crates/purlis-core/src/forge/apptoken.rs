// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's own GitHub identity: an installation token the organisation's own GitHub App mints
//! for it** (#2053, SD-7a; ADR 0077 as amended 2026-10-29, E1 to E3).
//!
//! A persona's tool declared with `mint = "github-app"` ([`crate::sandbox::tools::mint`]) is
//! handed, at each run, a token minted here, in the app's process:
//!
//! 1. **the chat's repos** are the github.com remotes of the clones the chat's workspace had when
//!    the chat started, read at that run from each clone's own config alone, and only of clones
//!    whose git directory is in no folder a chat may be granted ([`remotes_of_workspace`], E3).
//!    A GitHub Enterprise Server is not minted for yet: a run in a clone of one is refused,
//!    naming it;
//! 2. the App's key, read from its vault by the mint alone, signs a JWT of ten minutes at most
//!    whose issuer is the App's client id ([`jwt`]), which is dropped once the token is minted;
//! 3. each repo's installation is asked for (`GET /repos/{owner}/{repo}/installation`), and the
//!    one the run's clone is on, or else the only one, mints a token limited to those of its
//!    repos (`POST /app/installations/{id}/access_tokens` with `repositories`, [`mint_over`]).
//!    It holds the permissions the organisation gave the App's installation.
//!
//! **One token per chat and clone is kept, in memory alone**, until ten minutes before GitHub
//! says it expires ([`token_for`]): a chat runs `gh` many times an hour, and each run would
//! otherwise cost three requests. Nothing here is ever written to disk. **When the chat ends,
//! every token minted for it that GitHub still takes is revoked** (#3808, [`chat_ended`]),
//! sent with the token itself (`DELETE /installation/token`), and so is one whose mint was
//! under way as it ended. A token outlives its chat only where GitHub could not be reached
//! (or not before purlis quit), or where purlis started again since it was minted, and then by
//! its hour at most.
//!
//! The one native transport this builds, carrying the App's JWT, or a token being revoked, to
//! github.com alone, is [`jwt_transport`].

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use zeroize::Zeroizing;

use super::agentidentity::{CHAT_PERMISSIONS, WORKFLOWS_PERMISSION};
use super::transport::{Call, Field, Method, Transport};
use super::{Forge, Kind};

pub mod jwt_transport;

/// What a mint is refused with where the chat's repos are on several installations and the run
/// is in a clone of none of them.
pub const SEVERAL_INSTALLATIONS: &str = "this chat's repos are on several installations of the \
                                         GitHub App, so run the command in a clone of one of them";

/// The one host a GitHub App's token is minted on (#2053, part 1). A GitHub Enterprise Server's
/// comes later.
pub const HOST: &str = "github.com";

/// What a chat whose workspace has no clone a token may cover, and none to trust, is told.
pub const NO_RECORDED_CLONE: &str = "no clone in this chat's workspace that purlis cloned, or \
    that the person trusted, has a github.com remote, so no GitHub App token was minted";

/// **A mint refused for a clone purlis has no record of raises Trust this clone** (R-330,
/// R-328): each github.com clone of the chat's workspace with no record, at the one address its
/// remote names, is one ask for the chat ([`crate::windowonly`]); one whose origin names several
/// addresses raises **Use one address** instead (A5, #6646), and trusting it is a second press.
/// Only a clone the mint would count once trusted is asked for: one there as the chat started
/// ([`there_at_start`]) whose git directory no chat writes ([`held_from_chats`]), as
/// [`remotes_of_workspace`] filters them (Q249). With `only_here`, only the clone the run's
/// folder is in (A4, #6646): a run elsewhere is never refused for another clone.
///
/// What the chat is told follows [`crate::windowonly::raise`]'s answer (rule H, A6): "asked the
/// person in Asks" only where a window listens; otherwise that nobody was asked, with the way out
/// in words, and a block is written. Answers what the chat is told, or `None` where there is no
/// such clone, and so nothing to ask.
fn trust_asked(chat: &For<'_>, only_here: bool) -> Option<String> {
    let config_root = chat.config_root?;
    let plane = crate::workspaces::Plane::open(chat.root.to_path_buf());
    let workspace = chat.folder.and_then(|folder| plane.workspace_of(folder))?;
    let clones = crate::repos::clones(chat.root, &workspace).ok()?.repos;
    let clones = match chat.started {
        Some(started) => there_at_start(clones, started),
        None => clones,
    };
    let counted: Vec<String> = held_from_chats(clones, &grantable_beside(chat.root, chat.writes))
        .iter()
        .map(|repo| crate::sandbox::local::clone_key(&repo.path))
        .collect();
    let here = chat
        .here
        .map(|here| here.canonicalize().unwrap_or_else(|_| here.to_path_buf()));
    let inside = |path: &Path| {
        !only_here
            || here.as_ref().is_some_and(|here| {
                here.starts_with(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
            })
    };
    let github = |places: &[String]| {
        places
            .iter()
            .any(|place| place.starts_with(&format!("{HOST}/")))
    };
    let wanted: Vec<_> = super::gitcredential::vouch::unvouched_clones(chat.root, config_root)
        .into_iter()
        .filter(|clone| clone.workspace == workspace)
        .filter(|clone| counted.contains(&crate::sandbox::local::clone_key(&clone.path)))
        .filter(|clone| github(&clone.places) && inside(&clone.path))
        .collect();
    if wanted.is_empty() {
        return None;
    }
    // Raised as an ask where `[policy] consents` asks (Q308b); the press stays the window's.
    let asked = crate::windowonly::asks(chat.root);
    let mut trust: Vec<String> = Vec::new();
    let mut one_address: Vec<String> = Vec::new();
    let mut listened = true;
    for clone in wanted {
        match clone.place.clone() {
            Some(place) => {
                if asked {
                    let raised = crate::windowonly::raise(
                        chat.root,
                        chat.chat,
                        crate::windowonly::Control::TrustClone {
                            folder: clone.folder.clone(),
                            place,
                        },
                    );
                    listened &= raised.listened;
                }
                trust.push(clone.folder);
            }
            None => {
                if asked
                    && let Some(control) =
                        crate::windowonly::one_address_for(config_root, chat.root, &clone.folder)
                {
                    let raised = crate::windowonly::raise(chat.root, chat.chat, control);
                    listened &= raised.listened;
                }
                one_address.push(clone.folder);
            }
        }
    }
    let raised = crate::windowonly::Raised {
        new: false,
        listened,
    };
    let mut parts: Vec<String> = Vec::new();
    if !trust.is_empty() {
        let them = if trust.len() == 1 { "it" } else { "them" };
        let said = if asked {
            crate::windowonly::told_of(
                chat.root,
                chat.chat,
                raised,
                &format!(
                    "press {} on {}",
                    crate::windowonly::TRUST_THIS_CLONE,
                    trust.join(", ")
                ),
            )
            .replacen(
                "purlis asked the person in Asks.",
                &format!(
                    "purlis asked the person in Asks: \"{}\", with {}.",
                    crate::windowonly::TRUST_SO_CHATS_CAN_USE_GITHUB,
                    crate::windowonly::TRUST_THIS_CLONE
                ),
                1,
            )
        } else {
            // Nobody is asked, but the chat is still told which press it waits on (#7840).
            format!(
                "the person trusts {them} in the window: \"{}\", with {}",
                crate::windowonly::TRUST_SO_CHATS_CAN_USE_GITHUB,
                crate::windowonly::TRUST_THIS_CLONE
            )
        };
        parts.push(format!(
            "no GitHub App token was minted: purlis has no record of {}, so it did not clone \
             {them} and the person has not trusted {them}. {said}. Run the command again once \
             they have",
            trust.join(", "),
        ));
    }
    if !one_address.is_empty() {
        let said = if asked {
            crate::windowonly::told_of(
                chat.root,
                chat.chat,
                raised,
                &format!(
                    "press {} on {}, then {} on it",
                    crate::windowonly::USE_ONE_ADDRESS,
                    one_address.join(", "),
                    crate::windowonly::TRUST_THIS_CLONE
                ),
            )
            .replacen(
                "purlis asked the person in Asks.",
                &format!(
                    "purlis asked the person in Asks: \"{}\".",
                    crate::windowonly::USE_ONE_ADDRESS
                ),
                1,
            )
        } else {
            format!(
                "give origin one address (git remote set-url --push origin <the fetch address>) \
                 in {}",
                one_address.join(", ")
            )
        };
        parts.push(format!(
            "no GitHub App token was minted: the origin of {} names more than one address, so \
             purlis cannot trust it. {said}. Trusting it is a second press",
            one_address.join(", "),
        ));
    }
    Some(parts.join(". "))
}

/// What a run is refused with whose chat ended while its token was minted: the token was
/// revoked.
pub const CHAT_ENDED: &str = "this chat ended while its GitHub App token was minted, so the \
                              token was revoked and none was handed over";

/// The most repos one token is limited to: GitHub refuses a longer `repositories` list.
pub const MOST_REPOS: usize = 500;

/// How long a JWT is good for. GitHub takes at most ten minutes.
const JWT_LIVES: u64 = 9 * 60;

/// How far back a JWT's issue time is put, for a clock that runs a little ahead of GitHub's.
const JWT_BACKDATED: u64 = 60;

/// How long before it expires a kept token is minted again.
const MINTED_AGAIN_BEFORE: Duration = Duration::from_secs(10 * 60);

/// How long a kept token is kept where GitHub's answer says no expiry purlis reads: its hour,
/// less [`MINTED_AGAIN_BEFORE`].
const KEPT_AT_MOST: Duration = Duration::from_secs(50 * 60);

/// The most tokens kept at once, over every chat.
const MOST_KEPT: usize = 256;

/// **One GitHub repo a clone of the chat's workspace has as a remote.**
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Remote {
    /// The forge host it is on (`github.com`, or a GitHub Enterprise Server's).
    pub host: String,
    pub owner: String,
    pub name: String,
    /// The clone it is a remote of.
    pub clone: PathBuf,
}

impl Remote {
    /// `<host>/<owner>/<repo>`, lowercased: how the record of a clone's remote spells it
    /// ([`super::gitcredential::PUSH_REMOTES`]).
    fn place(&self) -> String {
        format!("{}/{}/{}", self.host, self.owner, self.name).to_ascii_lowercase()
    }
}

/// Whether `part`, an owner's or a repo's name, is one GitHub would give: so it goes into an API
/// path as it is.
fn name_ok(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= 100
        && part != "."
        && part != ".."
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// **The GitHub remotes `config` names for clone `clone`**: `config` is what
/// `git config --get-regexp ^remote\..*\.url$` prints, one `remote.<name>.url <url>` a line. A
/// remote is taken where `forge_of` says its URL is on a GitHub host and its path is exactly
/// `owner/repo`; any other is left out.
pub fn remotes_in(
    clone: &Path,
    config: &str,
    forge_of: &dyn Fn(&str) -> Option<Forge>,
) -> Vec<Remote> {
    let mut out: Vec<Remote> = config
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(_, url)| url.trim()))
        .filter_map(|url| {
            let forge = forge_of(url).filter(|forge| forge.kind == Kind::GitHub)?;
            let path = super::namespace_of(url)?;
            let (owner, name) = path.split_once('/')?;
            (name_ok(owner) && name_ok(name)).then(|| Remote {
                host: forge.host,
                owner: owner.to_owned(),
                name: name.to_owned(),
                clone: clone.to_path_buf(),
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// **Whether `path` is inside one of `writes`**, as written or as the kernel names either.
fn inside_any(path: &Path, writes: &[PathBuf]) -> bool {
    let real = crate::sandbox::real(path);
    writes.iter().any(|dir| {
        let dir_real = crate::sandbox::real(dir);
        [path, real.as_path()]
            .iter()
            .any(|p| p.starts_with(dir) || p.starts_with(&dir_real))
    })
}

/// **The clones of `repos` whose git directories no chat writes**: each whose `.git`, and for a
/// worktree the common directory its config is in, is inside none of `writes`, the folders a
/// chat may be granted. Only such a clone's remotes name the chat's repos.
pub fn held_from_chats(
    repos: Vec<crate::repos::Repo>,
    writes: &[PathBuf],
) -> Vec<crate::repos::Repo> {
    repos
        .into_iter()
        .filter(|repo| {
            let dirs = crate::sandbox::planted::git_dirs(&repo.path);
            !dirs.is_empty() && dirs.iter().all(|dir| !inside_any(dir, writes))
        })
        .collect()
}

/// The folders a chat of the project at `root` may be granted, beside `writes`: Settings' list of
/// grantable folders. A chat's temporary folder is its own and holds no clone of a workspace.
pub(crate) fn grantable_beside(root: &Path, writes: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = writes.to_vec();
    out.extend(crate::sandbox::local::grantable_folders(root));
    out
}

/// **One clone of a workspace as a chat started**: the clone, as the kernel names it, and its
/// `.git` directory's identity then (device and inode, where the system has them).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Started {
    pub clone: PathBuf,
    pub git: Option<(u64, u64)>,
}

/// The identity of the directory at `path`: its device and inode, where the system has them.
fn identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let found = std::fs::symlink_metadata(path).ok()?;
        found.is_dir().then(|| (found.dev(), found.ino()))
    }
    #[cfg(not(unix))]
    {
        std::fs::symlink_metadata(path)
            .ok()?
            .is_dir()
            .then_some((0, 0))
    }
}

/// **Every clone of every workspace of the plane at `root`, now**, with its `.git`'s identity:
/// what a chat's start records ([`crate::sandbox::Confines::clones`]).
pub fn clones_now(root: &Path) -> Vec<Started> {
    let plane = crate::workspaces::Plane::open(root.to_path_buf());
    let Ok(workspaces) = plane.workspaces() else {
        return Vec::new();
    };
    workspaces
        .iter()
        .filter_map(|workspace| crate::repos::clones(root, workspace).ok())
        .flat_map(|clones| clones.repos)
        .map(|repo| Started {
            clone: crate::sandbox::real(&repo.path),
            git: identity(&repo.path.join(".git")),
        })
        .collect()
}

/// **The clones of `repos` that were there, as they were, when the chat started**: each that
/// `started` names, whose `.git` is the same directory it was then.
pub fn there_at_start(
    repos: Vec<crate::repos::Repo>,
    started: &[Started],
) -> Vec<crate::repos::Repo> {
    repos
        .into_iter()
        .filter(|repo| {
            let clone = crate::sandbox::real(&repo.path);
            let git = identity(&repo.path.join(".git"));
            git.is_some()
                && started
                    .iter()
                    .any(|then| then.clone == clone && then.git == git)
        })
        .collect()
}

/// **The chat's repos** (E3): the GitHub remotes of the clones in the workspace that `folder`,
/// the chat's folder, is in, in the project at `root`, read now from each clone's own config
/// (`git config --local --no-includes`), of the clones [`held_from_chats`] keeps against
/// `writes`, the chat's grants, and, where `started` is given, of those the workspace had when
/// the chat started ([`there_at_start`]). **Only a clone purlis cloned or the person saved from
/// the window counts**, and only at the remote recorded for it then: `recorded` is that record
/// ([`super::gitcredential::PUSH_REMOTES`], in the config home no chat writes), keyed by the
/// clone's path and its `.git`'s identity, so a git folder put in place by anything else names
/// no repo. Refused for a chat in no workspace.
pub fn remotes_of_workspace(
    root: &Path,
    folder: Option<&Path>,
    writes: &[PathBuf],
    started: Option<&[Started]>,
    recorded: &std::collections::BTreeMap<String, String>,
) -> Result<Vec<Remote>, String> {
    let plane = crate::workspaces::Plane::open(root.to_path_buf());
    let Some(workspace) = folder.and_then(|folder| plane.workspace_of(folder)) else {
        return Err(
            "this chat works in no workspace, so it has no repos a GitHub App's token could be \
             minted for"
                .to_owned(),
        );
    };
    let clones = crate::repos::clones(root, &workspace).map_err(|e| e.to_string())?;
    let known = super::known(root);
    let forge_of = |url: &str| super::resolve_in(url, &known);
    let mut out = Vec::new();
    let repos = match started {
        Some(started) => there_at_start(clones.repos, started),
        None => clones.repos,
    };
    for repo in held_from_chats(repos, &grantable_beside(root, writes)) {
        let Some(place) = recorded.get(&crate::sandbox::local::clone_key(&repo.path)) else {
            continue;
        };
        let Ok(run) = crate::worktree::git::run(
            &repo.path,
            &[
                "config",
                "--local",
                "--no-includes",
                "--get-regexp",
                r"^remote\..*\.url$",
            ],
            crate::worktree::git::READ,
        ) else {
            continue;
        };
        out.extend(
            remotes_in(&repo.path, &run.out, &forge_of)
                .into_iter()
                .filter(|remote| remote.place() == *place),
        );
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// **The clone of `remotes` the folder `here` is in**, canonical, where it is in one.
pub fn clone_of(remotes: &[Remote], here: Option<&Path>) -> Option<PathBuf> {
    let here = here?;
    let here = here.canonicalize().unwrap_or_else(|_| here.to_path_buf());
    remotes
        .iter()
        .map(|remote| {
            remote
                .clone
                .canonicalize()
                .unwrap_or_else(|_| remote.clone.clone())
        })
        .find(|clone| here.starts_with(clone))
}

/// The DER of the private key in `pem`, and whether it is PKCS#8 (`PRIVATE KEY`) rather than
/// PKCS#1 (`RSA PRIVATE KEY`), as GitHub hands an App's key out.
fn der_of(pem: &str) -> Result<(Zeroizing<Vec<u8>>, bool), String> {
    let not_a_key = || {
        "the GitHub App's key in the vault is not a private key as GitHub hands it out (PEM, \
         PKCS#1 or PKCS#8)"
            .to_owned()
    };
    for (label, pkcs8) in [("RSA PRIVATE KEY", false), ("PRIVATE KEY", true)] {
        let begin = format!("-----BEGIN {label}-----");
        let end = format!("-----END {label}-----");
        let Some(start) = pem.find(&begin) else {
            continue;
        };
        let body = &pem[start + begin.len()..];
        let Some(stop) = body.find(&end) else {
            return Err(not_a_key());
        };
        let text: Zeroizing<String> = Zeroizing::new(
            body[..stop]
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect(),
        );
        let der = base64::engine::general_purpose::STANDARD
            .decode(text.as_bytes())
            .map_err(|_| not_a_key())?;
        return Ok((Zeroizing::new(der), pkcs8));
    }
    Err(not_a_key())
}

/// **A JWT for GitHub App `app`** (its client id), signed RS256 with the App's private key `pem`,
/// issued a minute before `now` (seconds since 1970) and good for [`JWT_LIVES`]. What GitHub's
/// app endpoints take as a bearer token.
pub fn jwt(pem: &str, app: &str, now: u64) -> Result<Zeroizing<String>, String> {
    let (der, pkcs8) = der_of(pem)?;
    let pair = if pkcs8 {
        ring::signature::RsaKeyPair::from_pkcs8(&der)
    } else {
        ring::signature::RsaKeyPair::from_der(&der)
    }
    .map_err(|why| format!("the GitHub App's key in the vault was not taken ({why})"))?;
    drop(der);
    let url = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header = url.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let claims = serde_json::json!({
        "iat": now.saturating_sub(JWT_BACKDATED),
        "exp": now + JWT_LIVES,
        "iss": app,
    });
    let signed = format!("{header}.{}", url.encode(claims.to_string().as_bytes()));
    let mut signature = vec![0u8; pair.public().modulus_len()];
    pair.sign(
        &ring::signature::RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        signed.as_bytes(),
        &mut signature,
    )
    .map_err(|_| "the GitHub App's key could not sign a token request".to_owned())?;
    Ok(Zeroizing::new(format!(
        "{signed}.{}",
        url.encode(&signature)
    )))
}

/// **A token minted for a chat**: the token, when GitHub says it expires, the installation and
/// the repos it is limited to.
pub struct Minted {
    pub token: Zeroizing<String>,
    /// GitHub's `expires_at`, as it says it.
    pub expires_at: Option<String>,
    pub installation: u64,
    pub repos: Vec<String>,
}

impl std::fmt::Debug for Minted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Minted")
            .field("expires_at", &self.expires_at)
            .field("installation", &self.installation)
            .field("repos", &self.repos)
            .finish_non_exhaustive()
    }
}

/// Whether `reply` is GitHub's "not found": the App is not installed there.
fn not_found(reply: &super::transport::Reply) -> bool {
    reply.status == Some(404) || reply.err.contains("(HTTP 404)")
}

/// **What a chat's token may do** (#7206, design `docs/research/forge-credential-lock.md` §1) is
/// [`CHAT_PERMISSIONS`], and `workflows` only through [`mint_over_with`], so a permission the App
/// gains later (`administration`, `actions`, `statuses`, `deployments`) is not on the chat's
/// token. The mint asks for that **intersected with what the installation has**, each at the lesser
/// level, as the operator's mint does (#7249): a permission the installation lacks leaves the token
/// narrower, not refused.
///
/// This does **not** close the release gaps (R5b delete, R3 draft, R6 notes edit): GitHub has no
/// narrower permission for them than `contents:write`, which the chat needs to push.
fn allowed(workflows: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    CHAT_PERMISSIONS
        .iter()
        .chain(workflows.then_some(&WORKFLOWS_PERMISSION))
        .copied()
}

/// The mint's `permissions[..]` fields: [`allowed`] where `held` (the installation's permissions)
/// has it, at the lesser level.
fn permission_fields(
    held: &serde_json::Map<String, serde_json::Value>,
    workflows: bool,
) -> Vec<Field> {
    allowed(workflows)
        .filter_map(|(name, level)| {
            let level = lesser(level, held.get(name)?.as_str()?)?;
            Some(Field::text(&format!("permissions[{name}]"), level))
        })
        .collect()
}

/// The lesser of two permission levels, or None for one that is neither `read` nor `write`.
fn lesser<'a>(a: &'a str, b: &'a str) -> Option<&'a str> {
    let rank = |level: &str| match level {
        "read" => Some(1),
        "write" => Some(2),
        _ => None,
    };
    if rank(a)? <= rank(b)? {
        Some(a)
    } else {
        Some(b)
    }
}

/// Whether the permissions GitHub's reply says the token has are all within [`allowed`], at no
/// higher a level. A reply that names none is not within it: the token is refused, not kept.
fn within_allowlist(reply: &serde_json::Value, workflows: bool) -> bool {
    let Some(granted) = reply
        .get("permissions")
        .and_then(serde_json::Value::as_object)
    else {
        return false;
    };
    granted.iter().all(|(name, level)| {
        allowed(workflows).any(|(allowed_name, allowed_level)| {
            allowed_name == name
                && level
                    .as_str()
                    .is_some_and(|level| lesser(level, allowed_level) == Some(level))
        })
    })
}

/// Whether `reply` is GitHub's 422 about a permission, and not another 422 (a repo the installation
/// cannot reach, say).
fn permission_refusal(reply: &super::transport::Reply) -> bool {
    (reply.status == Some(422) || reply.err.contains("(HTTP 422)"))
        && (reply.out.contains("permission") || reply.err.contains("permission"))
}

/// **The token `transport`'s App mints for `remotes`** (E3), all on one host, sent with the
/// App's JWT as its bearer: each repo's installation, then the installation the clone `here`
/// (the run's folder) is on, or else the only one, mints a token limited to those of its repos.
/// Refused where none is installed, or where they are on several and `here` is in none.
pub fn mint_over(
    transport: &dyn Transport,
    forge: &Forge,
    remotes: &[Remote],
    here: Option<&Path>,
) -> Result<Minted, String> {
    mint_over_with(transport, forge, remotes, here, false)
}

/// [`mint_over`], with `workflows` (the App has it and the person ticked it) added to the
/// token's permissions.
pub fn mint_over_with(
    transport: &dyn Transport,
    forge: &Forge,
    remotes: &[Remote],
    here: Option<&Path>,
    workflows: bool,
) -> Result<Minted, String> {
    let mut distinct: Vec<(&str, &str)> = remotes
        .iter()
        .filter(|remote| remote.host == forge.host)
        .map(|remote| (remote.owner.as_str(), remote.name.as_str()))
        .collect();
    distinct.sort_unstable();
    distinct.dedup();
    // Deliberately conservative: every repo of the workspace counts here, whichever
    // installation it is on, though the token names only one installation's.
    if distinct.len() > MOST_REPOS {
        return Err(format!(
            "this chat's workspace has {} GitHub repos, and a GitHub App's token is limited to \
             at most {MOST_REPOS}, so none was minted",
            distinct.len()
        ));
    }
    let mut installed: Vec<(u64, &Remote)> = Vec::new();
    // What each installation holds, as GitHub's answer for a repo of it says.
    let mut held: std::collections::HashMap<u64, serde_json::Map<String, serde_json::Value>> =
        std::collections::HashMap::new();
    let mut asked: Vec<(&str, &str)> = Vec::new();
    for remote in remotes.iter().filter(|remote| remote.host == forge.host) {
        if asked.contains(&(remote.owner.as_str(), remote.name.as_str())) {
            continue;
        }
        asked.push((remote.owner.as_str(), remote.name.as_str()));
        let call = Call::get(
            format!("repos/{}/{}/installation", remote.owner, remote.name),
            super::LIST_TIMEOUT,
        );
        let reply = transport.send(forge, &call).map_err(|e| {
            format!(
                "GitHub could not be asked for the App's installation ({})",
                e.said()
            )
        })?;
        if reply.code != 0 {
            if not_found(&reply) {
                continue;
            }
            return Err(format!(
                "GitHub refused the App's request for its installation on {}/{} ({})",
                remote.owner,
                remote.name,
                reply.err.trim()
            ));
        }
        let answer = serde_json::from_str::<serde_json::Value>(&reply.out).ok();
        let id = answer
            .as_ref()
            .and_then(|answer| answer.get("id")?.as_u64())
            .ok_or_else(|| "GitHub's answer named no installation".to_owned())?;
        let permissions = answer
            .as_ref()
            .and_then(|answer| answer.get("permissions")?.as_object().cloned())
            .unwrap_or_default();
        held.insert(id, permissions);
        installed.push((id, remote));
    }
    let mut installations: Vec<u64> = installed.iter().map(|(id, _)| *id).collect();
    installations.sort_unstable();
    installations.dedup();
    let here_clone = clone_of(remotes, here);
    let in_here = |remote: &Remote| {
        here_clone
            .as_ref()
            .is_some_and(|clone| remote_is_in(remote, clone))
    };
    let installation = match installations.as_slice() {
        [] => {
            return Err(
                "the GitHub App is installed on none of this chat's repos, so no token was \
                 minted: install it on them, or work in a clone of a repo it is installed on"
                    .to_owned(),
            );
        }
        [one] => *one,
        _ => match installed.iter().find(|(_, remote)| in_here(remote)) {
            Some((id, _)) => *id,
            None => return Err(SEVERAL_INSTALLATIONS.to_owned()),
        },
    };
    let mut repos: Vec<String> = installed
        .iter()
        .filter(|(id, _)| *id == installation)
        .map(|(_, remote)| remote.name.clone())
        .collect();
    repos.sort();
    repos.dedup();
    let permissions = permission_fields(
        held.get(&installation).unwrap_or(&Default::default()),
        workflows,
    );
    // Never mint without `permissions`: that is everything the App has.
    if permissions.is_empty() {
        return Err(
            "the GitHub App's installation holds no permission a chat's token may ask \
                    for (contents, issues, metadata, pull requests), so none was minted"
                .to_owned(),
        );
    }
    let call = Call::write(
        Method::Post,
        format!("app/installations/{installation}/access_tokens"),
        repos
            .iter()
            .map(|name| Field::text("repositories[]", name))
            .chain(permissions)
            .collect(),
    );
    let reply = transport
        .send(forge, &call)
        .map_err(|e| format!("GitHub could not be asked for a token ({})", e.said()))?;
    let refused_as_too_much = permission_refusal(&reply);
    let out = Zeroizing::new(reply.out);
    if reply.code != 0 {
        // Fail closed: never retry without `permissions`, which would mint everything the App has.
        if refused_as_too_much {
            return Err(format!(
                "GitHub refused the permissions a chat's token asks for, so none was minted and \
                 none was widened ({})",
                reply.err.trim()
            ));
        }
        return Err(format!(
            "GitHub refused to mint a token for the App's installation ({})",
            reply.err.trim()
        ));
    }
    let answer: serde_json::Value = serde_json::from_str(&out)
        .map_err(|_| "GitHub's answer to the token request was not JSON".to_owned())?;
    // The token is the allowlist or narrower, whatever GitHub was asked: a reply that has more is
    // refused, not kept.
    if !within_allowlist(&answer, workflows) {
        return Err(
            "GitHub minted a token with permissions beyond what a chat's token may have, so it \
             was dropped and none was minted"
                .to_owned(),
        );
    }
    let token = answer
        .get("token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .map(|token| Zeroizing::new(token.to_owned()))
        .ok_or_else(|| "GitHub's answer to the token request held no token".to_owned())?;
    let expires_at = answer
        .get("expires_at")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Ok(Minted {
        token,
        expires_at,
        installation,
        repos,
    })
}

/// **The chat a token is minted for**: the project, the app's number for the chat, its folder
/// (which names its workspace), the folder the command runs in, the folders the chat may be
/// granted, the clones its workspace had when it started (none recorded for a runner chat,
/// which writes no folder of this machine's), and whether it runs on a runner, whose folder is
/// not one of this machine's.
#[derive(Debug, Clone, Copy)]
pub struct For<'a> {
    pub root: &'a Path,
    pub chat: u32,
    pub folder: Option<&'a Path>,
    pub here: Option<&'a Path>,
    pub writes: &'a [PathBuf],
    pub started: Option<&'a [Started]>,
    pub on_a_runner: bool,
    /// The config home, whose record of the clones purlis cloned or the window saved
    /// ([`remotes_of_workspace`]) is read. None: no clone counts.
    pub config_root: Option<&'a Path>,
    /// [`ends_so_far`] as read before the app last found the chat open: a chat that ended
    /// after it keeps no token minted now (#3808). None: as the mint is asked.
    pub ends_seen: Option<u64>,
}

/// What a kept token was minted for: none of it is a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    root: PathBuf,
    chat: u32,
    app: String,
    vault: String,
    key: String,
    remotes: Vec<Remote>,
    /// The clone the run is in, where it is in one: one token per chat and clone, whatever
    /// folder of it the run is in.
    clone: Option<PathBuf>,
}

/// One token kept for its chat.
struct Kept {
    asked: Asked,
    token: Zeroizing<String>,
    /// Until when it is handed out again, by the wall clock, which a sleeping Mac keeps.
    until: Wall,
    /// Until when GitHub takes it: till then, a chat ending revokes it.
    alive: Wall,
}

/// A time by the wall clock.
type Wall = jiff::Timestamp;

/// `from` and `left` later.
fn after(from: Wall, left: Duration) -> Wall {
    from + jiff::SignedDuration::try_from(left).unwrap_or(jiff::SignedDuration::ZERO)
}

/// The tokens kept, over every chat.
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// A chat's end: its project and chat (`None`: every chat of the project), its place in
/// [`ENDS`] and when it was.
type Ended = (PathBuf, Option<u32>, u64, Wall);

/// Each chat's end, for an hour: a mint asked for before its chat ended keeps nothing.
/// Written and read under [`KEPT`]'s lock.
static ENDED: Mutex<Vec<Ended>> = Mutex::new(Vec::new());

/// How many chats' ends there have been: ends are put in order by it, never by a clock, which
/// may be set back.
static ENDS: AtomicU64 = AtomicU64::new(0);

/// **How many chats' ends there have been** ([`For::ends_seen`]): read before a chat is found
/// open, so an end after it is one its mint sees.
pub fn ends_so_far() -> u64 {
    ENDS.load(Ordering::SeqCst)
}

/// How long a token minted now is kept: until [`MINTED_AGAIN_BEFORE`] before `expires_at`, and
/// at most [`KEPT_AT_MOST`].
fn kept_for(expires_at: Option<&str>, now: jiff::Timestamp) -> Duration {
    expires_at
        .and_then(|at| str::parse::<jiff::Timestamp>(at).ok())
        .and_then(|at| Duration::try_from(at.duration_since(now)).ok())
        .map_or(KEPT_AT_MOST, |left| {
            left.saturating_sub(MINTED_AGAIN_BEFORE).min(KEPT_AT_MOST)
        })
}

/// How long a token minted now lives: until GitHub's `expires_at`, and at most an hour, the
/// most GitHub gives one.
fn lives_for(expires_at: Option<&str>, now: jiff::Timestamp) -> Duration {
    let hour = KEPT_AT_MOST + MINTED_AGAIN_BEFORE;
    expires_at
        .and_then(|at| str::parse::<jiff::Timestamp>(at).ok())
        .map_or(hour, |at| {
            Duration::try_from(at.duration_since(now))
                .unwrap_or(Duration::ZERO)
                .min(hour)
        })
}

/// Keeps `token`, minted for `asked` where `ends_seen` ends were counted, handed out again until
/// `until` and revoked at its chat's end until `alive`. A token kept before for the same
/// `asked` stays, to be revoked with it. False, and nothing kept, where the chat ended since:
/// the mint raced its end.
fn keep_one(
    asked: Asked,
    ends_seen: u64,
    token: Zeroizing<String>,
    until: Wall,
    alive: Wall,
) -> bool {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let ended_since =
        ENDED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|(root, chat, end, _)| {
                *root == asked.root
                    && chat.is_none_or(|chat| chat == asked.chat)
                    && *end > ends_seen
            });
    if ended_since {
        return false;
    }
    let now = jiff::Timestamp::now();
    kept.retain(|one| one.alive > now);
    // Past this many, one is let go and revoked: one no longer handed out first, else the
    // oldest.
    if kept.len() >= MOST_KEPT {
        let at = kept.iter().position(|one| one.until <= now).unwrap_or(0);
        let gone = kept.remove(at);
        let _ = revoke_later(
            vec![gone.token],
            format!(
                "chat {} (its oldest token, past {MOST_KEPT} kept)",
                gone.asked.chat
            ),
        );
    }
    kept.push(Kept {
        asked,
        token,
        until,
        alive,
    });
    true
}

/// **The tokens kept for chat `chat` of project `root`**, or for every chat of it where `chat`
/// is `None`, that GitHub still takes: taken out, so none is handed out again.
fn taken_at_end(root: &Path, chat: Option<u32>) -> Vec<Zeroizing<String>> {
    taken_of(root, chat, None)
}

/// [`taken_at_end`], only the tokens of the App `app` where one is named.
fn taken_of(root: &Path, chat: Option<u32>, app: Option<&str>) -> Vec<Zeroizing<String>> {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let now = jiff::Timestamp::now();
    {
        let mut ended = ENDED.lock().unwrap_or_else(|e| e.into_inner());
        // A mint takes a few minutes at most: an hour-old end can race none.
        ended.retain(|(_, _, _, at)| after(*at, KEPT_AT_MOST + MINTED_AGAIN_BEFORE) > now);
        let end = ENDS.fetch_add(1, Ordering::SeqCst) + 1;
        ended.push((root.to_path_buf(), chat, end, now));
    }
    let (ended, staying): (Vec<Kept>, Vec<Kept>) =
        std::mem::take(&mut *kept).into_iter().partition(|one| {
            one.asked.root == root
                && chat.is_none_or(|chat| one.asked.chat == chat)
                && app.is_none_or(|app| one.asked.app == app)
        });
    *kept = staying;
    ended
        .into_iter()
        .filter(|one| one.alive > now)
        .map(|one| one.token)
        .collect()
}

/// **Revokes the installation token `transport` sends as its bearer** (`DELETE
/// /installation/token`). Refused with GitHub's words, or the reason none came.
pub fn revoke_over(transport: &dyn Transport, forge: &Forge) -> Result<(), String> {
    let reply = transport
        .send(
            forge,
            &Call::write(Method::Delete, "installation/token", Vec::new()),
        )
        .map_err(|e| format!("GitHub could not be asked to revoke it ({})", e.said()))?;
    if reply.code != 0 {
        return Err(format!(
            "GitHub refused to revoke it ({})",
            reply.err.trim()
        ));
    }
    Ok(())
}

/// Revokes each of `tokens` by `revoke`, each whatever became of the others; one refused or not
/// answered is logged, and expires within its hour. How many were revoked.
fn revoke_each(tokens: &[Zeroizing<String>], revoke: &dyn Fn(&str) -> Result<(), String>) -> usize {
    let mut revoked = 0;
    for token in tokens {
        match revoke(token) {
            Ok(()) => revoked += 1,
            Err(why) => tracing::warn!(
                "purlis: a GitHub App token was not revoked, and expires within the hour: {why}"
            ),
        }
    }
    revoked
}

/// [`revoke_over`] github.com, sent with `token` itself.
fn revoke_on_github(token: &str) -> Result<(), String> {
    let transport = jwt_transport::to_github_com(token)?;
    revoke_over(
        &transport,
        &Forge {
            kind: Kind::GitHub,
            host: HOST.to_owned(),
        },
    )
}

/// Revokes `tokens`, said to be `whose`, on a thread of their own, so nothing that ends waits
/// on GitHub. What it answers is told once they all have been sent; nothing is where none is
/// sent. A fenced build sends nothing.
fn revoke_later(
    tokens: Vec<Zeroizing<String>>,
    whose: String,
) -> Option<std::sync::mpsc::Receiver<()>> {
    if tokens.is_empty() || crate::fence::FENCED {
        return None;
    }
    let (done, finished) = std::sync::mpsc::channel();
    let in_thread = whose.clone();
    let started = std::thread::Builder::new()
        .name("purlis-revoke-app-token".to_owned())
        .spawn(move || {
            let whose = in_thread;
            let revoked = revoke_each(&tokens, &revoke_on_github);
            tracing::info!(
                "purlis: {whose} ended: {revoked} of its {} revoked",
                crate::counts::counted(tokens.len(), "GitHub App token", "GitHub App tokens")
            );
            let _ = done.send(());
        });
    match started {
        Ok(_) => Some(finished),
        Err(e) => {
            tracing::warn!(
                "purlis: {whose} ended, and its GitHub App tokens were not revoked ({e}): they \
                 expire within the hour"
            );
            None
        }
    }
}

/// **Chat `chat` of project `root` ended** (#3808): every token minted for it that GitHub
/// still takes is forgotten now and revoked in the background. A revoke that fails is logged,
/// and the chat's end never waits on one.
pub fn chat_ended(root: &Path, chat: u32) {
    let _ = revoke_later(taken_at_end(root, Some(chat)), format!("chat {chat}"));
}

/// **Every chat of project `root` ended** (purlis letting the project go, or quitting): as
/// [`chat_ended`] for each, waiting at most `within` for GitHub's answers, so a quit that
/// follows does not cut them off. One still unanswered by then expires within its hour.
pub fn project_ended(root: &Path, within: Duration) {
    if let Some(finished) = revoke_later(taken_at_end(root, None), "every chat".to_owned()) {
        let _ = finished.recv_timeout(within);
    }
}

/// **The agent identity of App `app` was removed** (#4485): every token of it kept in project
/// `root` is revoked now, waiting at most `within` for GitHub. A mint under way is treated as for
/// an ended project, so none of them is handed over. Answers how many were taken.
pub fn app_removed(root: &Path, app: &str, within: Duration) -> usize {
    let tokens = taken_of(root, None, Some(app));
    let taken = tokens.len();
    if let Some(finished) = revoke_later(tokens, format!("the App {app}")) {
        let _ = finished.recv_timeout(within);
    }
    taken
}

/// Keeps `token` for chat `chat` of project `root`, as a mint would, for an hour: a test's own,
/// so what a chat's end does with it can be seen.
#[cfg(feature = "test-support")]
pub fn keep_for_a_test(root: &Path, chat: u32, token: &str) {
    let now = jiff::Timestamp::now();
    let hour = after(now, KEPT_AT_MOST + MINTED_AGAIN_BEFORE);
    keep_one(
        Asked {
            root: root.to_path_buf(),
            chat,
            app: "test".to_owned(),
            vault: "test".to_owned(),
            key: "test".to_owned(),
            remotes: Vec::new(),
            clone: None,
        },
        ends_so_far(),
        Zeroizing::new(token.to_owned()),
        hour,
        hour,
    );
}

/// How many tokens are kept for chat `chat` of project `root`: for a test's own eyes.
#[cfg(feature = "test-support")]
pub fn kept_by_a_test(root: &Path, chat: u32) -> usize {
    KEPT.lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|one| one.asked.root == root && one.asked.chat == chat)
        .count()
}

/// **The GitHub App token tool `tool` is handed for chat `chat`** (module docs): one kept for
/// the same chat, App, key, repos and folder, or one minted now. `read_key` reads the App's key
/// from the tool's vault, and is called only to mint. Refused, with a sentence, for a tool that
/// mints nothing, a chat with no GitHub repo, and anything GitHub refuses.
pub fn token_for(
    chat: &For<'_>,
    tool: &crate::sandbox::tools::Tool,
    read_key: &dyn Fn() -> Result<Zeroizing<String>, String>,
) -> Result<Zeroizing<String>, String> {
    // Before anything is minted: a chat that ends from here on keeps nothing minted now.
    let ends_seen = chat.ends_seen.unwrap_or_else(ends_so_far);
    let (Some(mint), [value]) = (&tool.mint, tool.values.as_slice()) else {
        return Err(format!("{} mints no GitHub App token", tool.name));
    };
    let recorded = chat
        .config_root
        .map(super::gitcredential::read_push_remotes)
        .unwrap_or_default();
    let all = remotes_of_workspace(chat.root, chat.folder, chat.writes, chat.started, &recorded)?;
    // github.com alone for now: a run in a clone on another host is refused, naming it.
    if let Some(clone) = clone_of(&all, chat.here)
        && let Some(other) = all
            .iter()
            .find(|remote| remote.host != HOST && remote_is_in(remote, &clone))
    {
        return Err(not_minted_on(&other.host));
    }
    let remotes: Vec<Remote> = all
        .iter()
        .filter(|remote| remote.host == HOST)
        .cloned()
        .collect();
    if remotes.is_empty() {
        return Err(match all.first() {
            Some(other) => not_minted_on(&other.host),
            None => trust_asked(chat, false).unwrap_or_else(|| NO_RECORDED_CLONE.to_owned()),
        });
    }
    // A4 (#6646): another clone is recorded, but the run stands in one that is not. It would
    // mint a token for the recorded clone's repos that does not cover its own, so it is refused
    // and asked about, as a workspace with none recorded is. A run elsewhere mints as before.
    // `vaults` off: the check does not run (Q308a).
    if clone_of(&remotes, chat.here).is_none()
        && crate::enforcement::mode(chat.root, crate::enforcement::Family::Vaults)
            != crate::enforcement::Mode::Off
        && let Some(why) = trust_asked(chat, true)
    {
        return Err(why);
    }
    let clone = clone_of(&remotes, chat.here);
    let asked = Asked {
        root: chat.root.to_path_buf(),
        chat: chat.chat,
        app: mint.app.clone(),
        vault: tool.vault.clone(),
        key: value.key.clone(),
        remotes: remotes.clone(),
        clone: clone.clone(),
    };
    {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let now = jiff::Timestamp::now();
        kept.retain(|one| one.alive > now);
        if let Some(one) = kept
            .iter()
            .find(|one| one.asked == asked && one.until > now)
        {
            return Ok(one.token.clone());
        }
    }
    let forge = Forge {
        kind: Kind::GitHub,
        host: HOST.to_owned(),
    };
    let key = read_key()?;
    let now = jiff::Timestamp::now();
    let jwt = jwt(&key, &mint.app, u64::try_from(now.as_second()).unwrap_or(0))?;
    drop(key);
    let transport = jwt_transport::to_github_com(&jwt)?;
    drop(jwt);
    let minted = mint_over(&transport, &forge, &remotes, clone.as_deref())
        .map_err(|why| on_a_runner_said(why, chat.on_a_runner))?;
    tracing::info!(
        "purlis: chat {} was handed a token of GitHub App {} for {} of installation {}",
        chat.chat,
        mint.app,
        crate::counts::counted(minted.repos.len(), "repo", "repos"),
        minted.installation
    );
    if !keep_one(
        asked,
        ends_seen,
        minted.token.clone(),
        after(now, kept_for(minted.expires_at.as_deref(), now)),
        after(now, lives_for(minted.expires_at.as_deref(), now)),
    ) {
        let _ = revoke_later(vec![minted.token], format!("chat {}", chat.chat));
        return Err(CHAT_ENDED.to_owned());
    }
    Ok(minted.token)
}

/// **The token the operator mints for a cluster runner's tool** (#4207): one per chat and App, kept
/// in memory as [`token_for`] keeps one and revoked at the chat's end ([`chat_ended`]) by what asks,
/// `mint`. A chat that ended while it was minted keeps nothing.
#[cfg(unix)]
pub fn token_in_cluster(
    root: &Path,
    chat: u32,
    tool: &crate::sandbox::tools::Tool,
    mint: &dyn Fn(&str) -> Result<Option<super::mintport::Minted>, String>,
) -> Result<Option<Zeroizing<String>>, String> {
    let ends_seen = ends_so_far();
    let (Some(app), [value]) = (&tool.mint, tool.values.as_slice()) else {
        return Err(format!("{} mints no GitHub App token", tool.name));
    };
    let asked = Asked {
        root: root.to_path_buf(),
        chat,
        app: app.app.clone(),
        vault: tool.vault.clone(),
        key: value.key.clone(),
        remotes: Vec::new(),
        clone: None,
    };
    {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let now = jiff::Timestamp::now();
        kept.retain(|one| one.alive > now);
        if let Some(one) = kept
            .iter()
            .find(|one| one.asked == asked && one.until > now)
        {
            return Ok(Some(one.token.clone()));
        }
    }
    let Some(minted) = mint(&app.app)? else {
        return Ok(None);
    };
    let now = jiff::Timestamp::now();
    tracing::info!(
        "purlis: chat {chat} was handed a token of GitHub App {} the cluster's operator minted for \
         {}",
        app.app,
        crate::counts::counted(minted.repos.len(), "repo", "repos"),
    );
    if !keep_one(
        asked,
        ends_seen,
        minted.token.clone(),
        after(now, kept_for(minted.expires_at.as_deref(), now)),
        after(now, lives_for(minted.expires_at.as_deref(), now)),
    ) {
        let _ = revoke_later(vec![minted.token], format!("chat {chat}"));
        return Err(CHAT_ENDED.to_owned());
    }
    Ok(Some(minted.token))
}

/// **The `owner/name` of each github.com repo of chat's workspace** (#4207), as a mint on this
/// machine would name them ([`remotes_of_workspace`]): what the desktop puts on a Claim.
pub fn repos_of_workspace(chat: &For<'_>) -> Vec<String> {
    let recorded = chat
        .config_root
        .map(super::gitcredential::read_push_remotes)
        .unwrap_or_default();
    let mut repos: Vec<String> =
        remotes_of_workspace(chat.root, chat.folder, chat.writes, chat.started, &recorded)
            .unwrap_or_default()
            .into_iter()
            .filter(|remote| remote.host == HOST)
            .map(|remote| format!("{}/{}", remote.owner, remote.name))
            .collect();
    repos.sort();
    repos.dedup();
    repos
}

/// **Revokes `token` now**, and says whether GitHub took it: what a check of the port keeps nothing
/// of (`purlis bridge --mint-check`).
pub fn revoke_now(token: &str) -> Result<(), String> {
    revoke_on_github(token)
}

/// Whether `remote` is a remote of the clone at `clone`, canonical.
fn remote_is_in(remote: &Remote, clone: &Path) -> bool {
    remote
        .clone
        .canonicalize()
        .unwrap_or_else(|_| remote.clone.clone())
        == clone
}

/// What a run on `host`, a host that is not github.com, is refused with.
fn not_minted_on(host: &str) -> String {
    format!(
        "{host} is not github.com, and purlis mints a GitHub App's token for github.com alone \
         for now, so none was minted"
    )
}

/// `why` a mint was refused, said for a runner chat where it asks for a clone to run in: a
/// runner's folder is not one of this machine's, so it is told what to change instead.
fn on_a_runner_said(why: String, on_a_runner: bool) -> String {
    if on_a_runner && why == SEVERAL_INSTALLATIONS {
        "this runner chat's repos are on several installations of the GitHub App, and on a \
         runner purlis mints for one alone: keep its workspace's clones on one installation"
            .to_owned()
    } else {
        why
    }
}

/// A test's own mint: handed the App's key as the vault holds it, it answers the token.
#[cfg(test)]
pub(crate) type TestMint = Box<dyn Fn(&str) -> Result<Zeroizing<String>, String>>;

#[cfg(test)]
thread_local! {
    /// A test's own mint, in place of GitHub, for the calls on its thread.
    pub(crate) static MINT_HERE: std::cell::RefCell<Option<TestMint>> =
        const { std::cell::RefCell::new(None) };
    /// The count of chat ends ([`For::ends_seen`]) the last mint on this thread through
    /// [`MINT_HERE`] was asked with: what decides whether its token is kept.
    pub(crate) static MINTED_SEEING: std::cell::Cell<Option<Option<u64>>> =
        const { std::cell::Cell::new(None) };
}

/// **The config home whose record of the window's clones a mint reads** ([`For::config_root`]):
/// this machine's, and none in a fenced build, whose window records none either
/// (`window_git`), so no clone counts there.
pub fn record_root() -> Option<PathBuf> {
    if crate::fence::FENCED {
        return None;
    }
    crate::machine::config_root()
}

/// **[`token_for`], its key read from the tool's vault through `ctx`** by the one read a GitHub
/// App's key is given ([`crate::secrets::cmd::read_to_mint`]): what a chat's run is handed, on
/// this machine or sent to its runner.
pub fn token_from_vault(
    ctx: &crate::secrets::Ctx,
    chat: &For<'_>,
    tool: &crate::sandbox::tools::Tool,
) -> Result<Zeroizing<String>, String> {
    let read_key = || {
        let key = tool
            .values
            .first()
            .ok_or_else(|| format!("{} names no key", tool.name))?;
        crate::secrets::cmd::provider(ctx, &tool.vault)
            .and_then(|vault| crate::secrets::cmd::read_to_mint(ctx, &vault, &key.key))
            .map(Zeroizing::new)
            .map_err(|e| e.message.to_string())
    };
    #[cfg(test)]
    if MINT_HERE.with(|mint| mint.borrow().is_some()) {
        MINTED_SEEING.with(|seeing| seeing.set(Some(chat.ends_seen)));
    }
    #[cfg(test)]
    if let Some(minted) = MINT_HERE.with(|mint| {
        mint.borrow()
            .as_ref()
            .map(|mint| read_key().and_then(|key| mint(&key)))
    }) {
        return minted;
    }
    token_for(chat, tool, &read_key)
}

#[cfg(test)]
mod tests;
