// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Publish a project that lives only on this machine to GitHub or GitLab** (#1820, spec #1810,
//! ruling Q9): the action beside the window's "This project lives only on this machine".
//!
//! A project lives only here when its folder is no repository yet, or is the top of one that
//! names no remote ([`lives_only_here`]): the project purlis keeps on this machine, or one made
//! with "Only this Mac". Nothing of it is anywhere else, so nothing backs it up and nobody else
//! can open it.
//!
//! Publishing asks what creating on a forge asks (#1819's form): an owner, a name and who can
//! read it, private unless the person says public. Then, with each stage said as it runs
//! ([`STAGES`], in [`words`]):
//!
//! 1. **Checking**: the folder still lives only here, purlis may write it, and the owner is
//!    looked up again on the forge, as a creation does.
//! 2. **Committing**: the folder becomes a repository on [`BRANCH`] when it is not one, and what
//!    is not committed yet is committed, as the person's own git identity or their forge
//!    account's.
//! 3. **Creating the repo**: an empty repo on the forge, through the person's purlis sign-in.
//! 4. **Pushing**: the project's history, scanned first for anything credential-shaped, through
//!    purlis's own git credential helper (#752); the repo becomes the project's `origin`, and
//!    the push record holds it as the remote the project's saves push to.
//!
//! **Cancel or a failure takes back what this run made, and only that**: the repo it made on
//! the forge, the `origin` it named, and the repository when this run made the folder one.
//! A commit of the person's own work in a repository that was already there is kept: it is
//! their files, as a save would commit them, and nothing outside this machine. A repo the forge
//! would not delete is kept, empty, and named, and a Retry pushes into it, as a creation's does
//! ([`crate::createproject`]).
//!
//! **No chat reaches this**: its only caller is a command of the window's alone, which asks the
//! forge as the person in the window, and the push's helper is named only for git the window
//! runs.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::createproject::{
    Author, BRANCH, Created, Plan, Refused, Stage, commit_as, forge_said, git_in, git_words,
    name_refusal, repo_left, said_with,
};
use crate::forge::{Caller, ForgeBackend, Kind, MadeRepo, NewRepo, OwnerKind};
use crate::worktree::git;

/// The stages a publish runs, in order: what the window lists.
pub const STAGES: [Stage; 4] = [
    Stage::Checking,
    Stage::Committing,
    Stage::CreatingRepo,
    Stage::Pushing,
];

/// What the window says while `stage` of a publish runs, on `kind`.
pub fn words(stage: Stage, kind: Kind) -> String {
    match stage {
        Stage::Committing => "Committing what is not committed yet".to_string(),
        Stage::Pushing => "Pushing the project's history".to_string(),
        other => other.words(kind),
    }
}

/// The message of the commit a publish makes of what was not committed yet.
pub fn commit_message(name: &str) -> String {
    format!("Publish {name} with purlis")
}

/// What a publish says before the paths where a file it would commit is not the one file on
/// disk ([`crate::planegit::ondisk`]).
const NOT_ONE_FILE: &str = "Not published: a file in the project is not the one file on disk";

/// The folder `root` as git sees it: the top of the repository it is in, or `None` outside one.
fn top_of(root: &Path) -> Option<PathBuf> {
    let run = git::run(root, &["rev-parse", "--show-toplevel"], git::READ).ok()?;
    if !run.ok() {
        return None;
    }
    let top = run.line().trim().to_string();
    (!top.is_empty()).then(|| PathBuf::from(top))
}

/// Whether `root` is the top of a repository of its own.
fn is_its_own_repo(root: &Path) -> bool {
    let (Some(top), Ok(root)) = (top_of(root), root.canonicalize()) else {
        return false;
    };
    top.canonicalize().is_ok_and(|top| top == root)
}

/// **Whether the project at `root` lives only on this machine**: its folder is no repository
/// yet, or the top of one that names no remote. A folder inside another repository is that
/// repository's, which is not this project's to publish, so it is not offered.
pub fn lives_only_here(root: &Path) -> bool {
    if top_of(root).is_none() {
        return root.is_dir();
    }
    if !is_its_own_repo(root) {
        return false;
    }
    git::run(root, &["remote"], git::READ).is_ok_and(|run| run.ok() && run.out.trim().is_empty())
}

/// The name Publish suggests for the repo of the project at `root`: its folder's name, with
/// what a repo's name cannot hold made a dash, or `my-project` when nothing usable is left.
pub fn suggested_name(root: &Path) -> String {
    let folder = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let usable: String = folder
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let usable = usable
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
        .chars()
        .take(100)
        .collect::<String>();
    if name_refusal(&usable).is_none() {
        usable
    } else {
        "my-project".to_string()
    }
}

/// The work on this machine a publish does besides asking the forge. The window's is
/// [`OnThisMachine`]; a test stands in for it.
pub trait Hands {
    /// Makes `root` a repository on [`BRANCH`] when it is not one, and commits what is not
    /// committed yet. Answers whether it made the repository.
    fn commit(&self, root: &Path, plan: &Plan, author: &Author) -> Result<bool, String>;
    /// Names `made` as `origin` and pushes the branch the project is on there, recording it as
    /// the project's remote.
    fn push(&self, root: &Path, plan: &Plan, made: &MadeRepo) -> Result<(), String>;
    /// Takes back what [`Hands::commit`] and [`Hands::push`] did: `origin` when it names
    /// `named`, and the repository itself when `made_repo`.
    fn take_back(
        &self,
        root: &Path,
        made_repo: bool,
        named: Option<&MadeRepo>,
    ) -> Result<(), String>;
}

/// Publishes the project at `plan.folder` as `plan` asks, as `caller` on `forge`, with `hands`
/// doing the work on this machine, telling `progress` as each stage starts, and stopping at the
/// next stage once `called_off` is raised. See the module doc.
pub fn publish(
    plan: &Plan,
    forge: &dyn ForgeBackend,
    caller: &Caller,
    hands: &dyn Hands,
    called_off: &AtomicBool,
    progress: &mut dyn FnMut(Stage),
) -> Result<Created, Refused> {
    let mut run = Run {
        plan,
        forge,
        caller,
        hands,
        called_off,
        made_repo: false,
        pushing: false,
        repo: None,
        kept: None,
    };
    match run.stages(progress) {
        Ok(Some(made)) => Ok(made),
        Ok(None) => {
            let left = run.take_back();
            Ok(Created::CalledOff {
                left,
                kept: run.kept,
            })
        }
        Err((stage, why)) => {
            let called = called_off.load(Ordering::SeqCst);
            let left = run.take_back();
            if called {
                return Ok(Created::CalledOff {
                    left,
                    kept: run.kept,
                });
            }
            Err(Refused {
                stage,
                sentence: said_with(&why, &left),
                left,
                kept: run.kept.map(Box::new),
            })
        }
    }
}

/// One publish as it runs: what it made so far, so a failure or a Cancel takes it back.
struct Run<'a> {
    plan: &'a Plan,
    forge: &'a dyn ForgeBackend,
    caller: &'a Caller,
    hands: &'a dyn Hands,
    called_off: &'a AtomicBool,
    /// Whether this run made the folder a repository.
    made_repo: bool,
    /// Whether the push started, so `origin` may name the repo.
    pushing: bool,
    repo: Option<MadeRepo>,
    kept: Option<MadeRepo>,
}

impl Run<'_> {
    fn off(&self) -> bool {
        self.called_off.load(Ordering::SeqCst)
    }

    fn stages(
        &mut self,
        progress: &mut dyn FnMut(Stage),
    ) -> Result<Option<Created>, (Stage, String)> {
        let plan = self.plan;
        let kind = plan.kind;
        let root = &plan.folder;

        progress(Stage::Checking);
        if let Some(why) = name_refusal(&plan.name) {
            return Err((Stage::Checking, why));
        }
        if !lives_only_here(root) {
            return Err((
                Stage::Checking,
                format!(
                    "{} is no longer a project that lives only on this machine: it has a remote \
                     already, or is inside another repository. Nothing was published",
                    root.display()
                ),
            ));
        }
        if let Some(why) = crate::compat::read_only(root) {
            return Err((
                Stage::Checking,
                format!("purlis opens this project read-only, so it publishes nothing: {why}"),
            ));
        }
        let owners = self
            .forge
            .owners_to_create_under(self.caller)
            .map_err(|e| (Stage::Checking, forge_said(plan, &e, Stage::Checking)))?;
        let Some(owner) = owners
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(&plan.owner))
            .cloned()
        else {
            return Err((
                Stage::Checking,
                format!(
                    "{} does not list {} among the owners your account can make a repo under. \
                     Pick another owner, then Retry",
                    kind.display(),
                    plan.owner
                ),
            ));
        };
        let you = owners
            .iter()
            .find(|o| o.kind == OwnerKind::You)
            .cloned()
            .unwrap_or_else(|| owner.clone());
        if self.off() {
            return Ok(None);
        }

        progress(Stage::Committing);
        let author = Author::of(kind, &plan.host, &you);
        // Set before the commit, so a commit that fails after it started the repository still has
        // that repository taken back; the commit's own answer replaces it.
        self.made_repo = !is_its_own_repo(root);
        self.hands
            .commit(root, plan, &author)
            .map(|made| self.made_repo = made)
            .map_err(|why| (Stage::Committing, why))?;
        if self.off() {
            return Ok(None);
        }

        progress(Stage::CreatingRepo);
        let new = NewRepo {
            owner,
            name: plan.name.clone(),
            visibility: if plan.private {
                crate::forge::backend::Visibility::Private
            } else {
                crate::forge::backend::Visibility::Public
            },
        };
        let repo = match &plan.kept {
            Some(kept) => kept.clone(),
            None => self.forge.create_repo(self.caller, &new).map_err(|e| {
                (
                    Stage::CreatingRepo,
                    forge_said(plan, &e, Stage::CreatingRepo),
                )
            })?,
        };
        self.repo = Some(repo.clone());
        if self.off() {
            return Ok(None);
        }

        progress(Stage::Pushing);
        self.pushing = true;
        self.hands
            .push(root, plan, &repo)
            .map_err(|why| (Stage::Pushing, why))?;
        if self.off() {
            return Ok(None);
        }
        Ok(Some(Created::Made {
            folder: root.clone(),
            repo,
        }))
    }

    /// Takes back what this run made: the repo on the forge first, then what it did on this
    /// machine. What could not be taken back, each with where to do it by hand.
    fn take_back(&mut self) -> Vec<String> {
        let mut left = Vec::new();
        let named = self.repo.clone().filter(|_| self.pushing);
        if let Some(repo) = self.repo.take()
            && let Err(why) = self.forge.delete_created_repo(self.caller, &repo)
        {
            left.push(repo_left(self.plan.kind, &repo, &why));
            self.kept = Some(repo);
        }
        if (self.made_repo || named.is_some())
            && let Err(why) =
                self.hands
                    .take_back(&self.plan.folder, self.made_repo, named.as_ref())
        {
            left.push(why);
        }
        left
    }
}

/// **The window's word that no chat of the project at a root can write the `.git` Publish just
/// made there** (#8892), asked before `git init` fills it. Every sandbox purlis compiles denies
/// that `.git` whether or not it stood, so the window refuses only where a chat runs that it
/// cannot vouch for (one kept running from before its window opened). The error, the sentence
/// Publish says, naming those chats; Publish then takes the `.git` back.
pub type Hold = Box<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// The window's [`Hands`]: the window's git, purlis's own credential helper for the push, and
/// the push record.
pub struct OnThisMachine {
    /// In a test or a scenario build: a local repository the push goes to in place of the
    /// forge's URL, with no credential.
    #[cfg(any(test, feature = "fenced"))]
    pub push_to: Option<PathBuf>,
    /// **The window's word that no chat can write the `.git` this run makes** (#8892), between
    /// its make and its `git init`: none where no chat can run (a test, the scenario stand-in).
    pub hold: Option<Hold>,
    /// **The config `git init` wrote in the repository this run made** (#8892), as bytes: the
    /// commit and the push each find it unchanged first. None where this run made none.
    pub inits_config: std::sync::Mutex<Option<Vec<u8>>>,
}

impl OnThisMachine {
    /// The window's own: pushes to the repo the forge made.
    pub fn for_the_window() -> OnThisMachine {
        OnThisMachine {
            #[cfg(any(test, feature = "fenced"))]
            push_to: None,
            hold: None,
            inits_config: std::sync::Mutex::new(None),
        }
    }

    /// [`Self::for_the_window`], with `hold` asked before `git init` fills the `.git` it makes
    /// (#8892).
    pub fn holding(self, hold: Hold) -> OnThisMachine {
        OnThisMachine {
            hold: Some(hold),
            ..self
        }
    }

    /// **The config of the repository this run made is still the one `git init` wrote**
    /// (#8892): asked right before the commit and right before the push, so a key put into it
    /// after the init's own check never reaches either. Nothing where this run made none.
    fn inits_config_unchanged(&self, root: &Path) -> Result<(), String> {
        let wrote = self
            .inits_config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(wrote) = wrote else {
            return Ok(());
        };
        let now = std::fs::read(crate::sandbox::real(root).join(".git").join("config"));
        if now.is_ok_and(|now| now == wrote) {
            return Ok(());
        }
        Err(
            "purlis did not publish the project: the config of the repository it made was \
             changed after git wrote it. Look at the folder's .git, then Retry"
                .to_owned(),
        )
    }

    /// The credential helper the push gets: purlis's own for the account on the project's host,
    /// and no other (#752); `None` for a test's local repository, which asks for none. Without a
    /// sign-in nothing is pushed, rather than another helper asked.
    fn helper(&self, plan: &Plan) -> Result<Option<String>, String> {
        #[cfg(any(test, feature = "fenced"))]
        if self.push_to.is_some() {
            return Ok(None);
        }
        crate::forge::gitcredential::for_the_window(&plan.host)
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "purlis has no sign-in to {} to push with. Sign in in {}, then Retry",
                    plan.host,
                    crate::forge::signin::SIGN_IN_AT
                )
            })
    }

    /// Where the push goes: the stand-in's repository in a test, else the repo's HTTPS URL.
    fn push_url(&self, made: &MadeRepo) -> String {
        #[cfg(any(test, feature = "fenced"))]
        if let Some(to) = &self.push_to {
            return to.display().to_string();
        }
        made.clone_url().to_string()
    }
}

/// **What a push to `origin` by name would have left** (#8892): the push names the URL itself, so
/// `origin`'s tracking ref of `branch` is set to `head`, the commit pushed, and `branch` follows
/// `origin` ([`crate::createproject::follows_origin`]). Neither is a reason to take a push back.
fn followed_as_pushed(root: &Path, branch: &str, head: &str) {
    let tracking = format!("refs/remotes/origin/{branch}");
    let _ = git::run(root, &["update-ref", tracking.as_str(), head], git::READ);
    crate::createproject::follows_origin(root, branch);
}

/// The branch the project is on, or why it cannot be pushed.
fn branch_of(root: &Path) -> Result<String, String> {
    // The full ref, not `--short`: that answers `heads/main` where a tag is called `main`.
    let run = git::run(root, &["symbolic-ref", "--quiet", "HEAD"], git::READ)
        .map_err(|unavailable| format!("purlis could not start git: {unavailable}"))?;
    let branch = run.line().trim().strip_prefix("refs/heads/").unwrap_or("");
    if !run.ok() || branch.is_empty() {
        return Err(
            "The project is on no branch (a detached HEAD), so purlis cannot tell which history \
             to publish. Check out a branch, then Retry"
                .to_string(),
        );
    }
    Ok(branch.to_string())
}

/// **What the push would publish, scanned before it is sent**: the whole history of `branch`,
/// since the remote has nothing yet. The pushes purlis makes run no hooks, so this is the scan
/// a `pre-push` would have made. It refuses on a credential only, as a save's push does.
fn scanned(root: &Path, head: &str, branch: &str) -> Result<(), String> {
    let theirs = "0".repeat(head.len().max(40));
    let updates = format!("HEAD {head} refs/heads/{branch} {theirs}\n");
    // A first publish: the remote has nothing yet, so the whole history is read.
    let scan = crate::diffscan::pushed_knowing(root, &updates, &[])
        .map_err(|why| format!("purlis could not scan what the push would send: {why}"))?;
    let found: Vec<String> = scan
        .refused
        .iter()
        .filter(|finding| !crate::secretshape::is_personal(finding.rule))
        .take(5)
        .map(|finding| {
            format!(
                "{}:{} ({}, {})",
                finding.path, finding.line, finding.kind, finding.masked
            )
        })
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Not published: the project's history holds what looks like a secret: {}. Take it out \
         of the history, or move it to a vault, then Retry",
        found.join("; ")
    ))
}

/// **Makes the project at `root` a repository**, for Publish: its `.git` made here first, where
/// none stands, so the one `git init` fills and the record follows is the app's own, never one
/// put there before it (#8761). **Then the window's word that no chat can write it** (#8892,
/// `hold`); only then is it asked to be still empty, filled and recorded. **A failure takes back
/// the `.git` purlis made**,
/// so a Retry can make it again; one swapped in since is left as it is. The config `git init`
/// wrote, where it made one.
fn made_a_repository(root: &Path, hold: Option<&Hold>) -> Result<Vec<u8>, String> {
    let before = crate::secrets::answers::root_git_before_own_act(root);
    let ours = crate::secrets::answers::make_root_git(root).map_err(|why| {
        format!(
            "purlis could not make the project a repository: a .git appeared at its folder, or \
             could not be made ({why}). Look at the folder, then Retry"
        )
    })?;
    let made = match hold {
        Some(hold) => {
            hold(root).map_err(|why| format!("purlis did not publish the project: {why}"))
        }
        None => Ok(()),
    }
    .and_then(|()| init_made(root, &before, &ours));
    let why = match made {
        Ok(config) => return Ok(config),
        Err(why) => why,
    };
    Err(
        match crate::secrets::answers::remove_made_root_git(root, &ours) {
            Ok(()) => why,
            Err(left) => format!(
                "{why}. purlis could not remove the .git it made at {} ({left}): delete that \
                 folder yourself, then Retry",
                root.join(".git").display()
            ),
        },
    )
}

/// **`git init` into the `.git` purlis just made at `root`** (#8892), and the record following
/// it: refused where that `.git` holds anything before the init, where the init leaves a file
/// that sends git to another repository's settings or objects ([`NOT_INITS`]), or where the
/// config the init leaves holds any key `git init` does not write ([`config_is_inits_own`]).
/// The config, as the init left it.
fn init_made(
    root: &Path,
    before: &crate::secrets::answers::GitBefore,
    ours: &crate::secrets::answers::GitMade,
) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("init");
    if !crate::secrets::answers::made_root_git_still_empty(root, ours) {
        return Err(
            "purlis did not make the project a repository: the .git it made at the \
             project's folder was changed before git could fill it. Look at the folder, then Retry"
                .to_owned(),
        );
    }
    git_in(
        root,
        &["init", "-q", "-b", BRANCH],
        "make the project a repository",
    )?;
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("config");
    holds_only_inits_own(root)?;
    let config = config_is_inits_own(root)?;
    // The record of the root's `.git` follows this act of the app's own (#8761).
    crate::secrets::answers::follow_own_init(root, before, ours)
        .map_err(|why| format!("purlis could not record the repository it made: {why}"))?;
    Ok(config)
}

/// **The keys `git init` writes into a new repository's config** (#8892): the format version
/// and whether it is bare always, and what it finds of the folder's file system (whether file
/// modes, links and names in any case hold, and Unicode spelling on macOS), the reflog, and the
/// object and ref formats where this machine's defaults ask for others. Which of these a given
/// init writes depends on the file system it probes, so the set is bounded both ways rather
/// than read off one init: every key must be one of these, once, and the first two are there.
const INITS_KEYS: [&str; 9] = [
    "core.repositoryformatversion",
    "core.bare",
    "core.filemode",
    "core.logallrefupdates",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "extensions.objectformat",
    "extensions.refstorage",
];

/// What of [`INITS_KEYS`] every `git init` writes.
const INITS_KEYS_ALWAYS: usize = 2;

/// **What `git init` never writes in a new repository, and what would send git elsewhere**
/// (#8892): another repository's folder as this one's (`commondir`), settings read beside the
/// config (`config.worktree`), and another repository's objects (`objects/info/alternates`).
const NOT_INITS: [&str; 3] = ["commondir", "config.worktree", "objects/info/alternates"];

/// **The `.git` purlis just made at `root` holds none of [`NOT_INITS`]** (#8892), each looked at
/// as itself, never followed. The error, the sentence Publish says, names the first found.
///
/// It looks once, right after `git init` and before the commit, and only at those three paths,
/// each at its own depth in the `.git`: it walks nothing, so a name made elsewhere in the `.git`,
/// or one of these made after the look, is not seen here. What holds the `.git` from then on is
/// that no chat can write it ([`crate::sandbox`]'s root `.git` deny), and the config is read
/// again right before the commit and the push.
fn holds_only_inits_own(root: &Path) -> Result<(), String> {
    let dot_git = crate::sandbox::real(root).join(".git");
    match NOT_INITS
        .iter()
        .find(|name| std::fs::symlink_metadata(dot_git.join(name)).is_ok())
    {
        Some(name) => Err(format!(
            "purlis did not make the project a repository: the .git it made holds {name}, \
             which git init does not write. Look at the folder, then Retry"
        )),
        None => Ok(()),
    }
}

/// **Whether `listed`, a repository's config as `git config --list -z` gives it, holds exactly
/// what `git init` writes** (#8892): only keys of [`INITS_KEYS`], each once, the ones every init
/// writes among them, and a repository that is not bare. Each entry is a key, a newline and its
/// value, ended by a NUL, so a value that holds a newline or `=` is one value. The error names
/// the first key that is not, as Publish says it, and that it may come from the person's own git
/// settings (`git init` copies a template folder's config, say).
fn only_inits_keys(listed: &str) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::new();
    for entry in listed.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        let key = key.to_ascii_lowercase();
        if !INITS_KEYS.contains(&key.as_str()) || seen.contains(&key) {
            return Err(format!(
                "the config of the .git it made holds {key}, which git init does not write \
                 there; it may come from your own git settings (a template folder, say)"
            ));
        }
        if key == "core.bare" && value != "false" {
            return Err(format!(
                "the config of the .git it made holds core.bare = {value}, which purlis did not \
                 write"
            ));
        }
        seen.push(key);
    }
    match INITS_KEYS[..INITS_KEYS_ALWAYS]
        .iter()
        .find(|key| !seen.iter().any(|one| one == *key))
    {
        Some(key) => Err(format!("the config of the .git it made has no {key}")),
        None => Ok(()),
    }
}

/// **The config of the repository purlis just made at `root` holds only what `git init` wrote**
/// (#8892, [`only_inits_keys`]). Read as a file, its includes not followed. The error, the
/// sentence Publish says, anywhere else; the config's bytes, as read, where it holds.
fn config_is_inits_own(root: &Path) -> Result<Vec<u8>, String> {
    let config = crate::sandbox::real(root).join(".git").join("config");
    let refused = |why: &str| {
        format!(
            "purlis did not make the project a repository: {why}. Look at the folder, then Retry"
        )
    };
    // Read once, as bytes, and the listing made of those bytes: what is checked is what the
    // commit and the push find again.
    let bytes = std::fs::read(&config)
        .map_err(|why| refused(&format!("git's config could not be read ({why})")))?;
    let config = config
        .to_str()
        .ok_or_else(|| refused("its config is at a path purlis cannot name"))?;
    let run = git::run(
        root,
        &["config", "--file", config, "--list", "-z"],
        git::READ,
    )
    .map_err(|unavailable| format!("purlis could not start git: {unavailable}"))?;
    if !run.ok() {
        return Err(refused(&format!(
            "git could not read the config it wrote ({})",
            git_words(&run)
        )));
    }
    only_inits_keys(&run.out).map_err(|why| refused(&why))?;
    if std::fs::read(crate::sandbox::real(root).join(".git").join("config")).ok()
        != Some(bytes.clone())
    {
        return Err(refused("its config was changed while purlis read it"));
    }
    Ok(bytes)
}

impl Hands for OnThisMachine {
    fn commit(&self, root: &Path, plan: &Plan, author: &Author) -> Result<bool, String> {
        let made = !is_its_own_repo(root);
        if made {
            let config = made_a_repository(root, self.hold.as_ref())?;
            *self
                .inits_config
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(config);
        }
        // Right before what is staged and committed, as right before the push (#8892).
        self.inits_config_unchanged(root)?;
        let stages = crate::planegit::save_stages();
        let stages: Vec<&str> = stages.iter().map(String::as_str).collect();
        // Each file committed is the one name it has on disk, as a save's are: staged from one
        // open descriptor and asked again once staged, so a refused file's bytes reach no
        // commit, no push and no object store (`planegit::ondisk`).
        crate::planegit::ondisk::add_checked(
            root,
            &crate::planegit::ondisk::pathspec_of(&stages),
            NOT_ONE_FILE,
            "git could not add the project's files",
        )?;
        let born = git::run(
            root,
            &["rev-parse", "--verify", "--quiet", "HEAD"],
            git::READ,
        )
        .is_ok_and(|run| run.ok());
        let staged = git::run(root, &["diff", "--cached", "--quiet"], git::READ)
            .map_err(|unavailable| format!("purlis could not start git: {unavailable}"))?;
        match staged.code {
            Some(0) if born => Ok(made),
            Some(0) => {
                Err("The project has no file git keeps, so there is nothing to publish".to_string())
            }
            Some(1) => {
                commit_as(
                    root,
                    &commit_message(&plan.name),
                    author,
                    "commit the project",
                )?;
                Ok(made)
            }
            _ => Err(format!(
                "git could not tell what is staged: {}",
                git_words(&staged)
            )),
        }
    }

    fn push(&self, root: &Path, plan: &Plan, made: &MadeRepo) -> Result<(), String> {
        let helper = self.helper(plan)?;
        let branch = branch_of(root)?;
        let url = self.push_url(made);
        // The commit scanned is the commit pushed, by its id (#4515).
        let name = crate::worktree::name::as_ref(&branch);
        let head =
            git::commit_at(root, &name).ok_or("The project has no commit to publish".to_owned())?;
        scanned(root, &head, &branch)?;
        // Right before `origin` is written into it and the push runs (#8892).
        self.inits_config_unchanged(root)?;
        // Named first, so an `origin` put there while publishing refuses the push.
        git_in(root, &["remote", "add", "origin", &url], "name the remote")?;
        let refspec = git::push_refspec(&head, &name);
        // **To the URL itself** (#8892): no `pushurl` of a remote sends the project anywhere
        // else. The repository's config holds no `insteadOf` either (its keys are git init's
        // alone, and unchanged, as checked above); one of the person's own git settings is
        // theirs.
        let args = ["push", "-q", url.as_str(), refspec.as_str()];
        let Some(helper) = helper else {
            crate::createproject::pushed_to_a_folder(root, &args, "push the project")?;
            followed_as_pushed(root, &branch, &head);
            return Ok(());
        };
        // Its Git LFS objects first: a hook would have sent them, and purlis's git runs none
        // (#4399).
        crate::lfsupload::before_push(&crate::lfsupload::Push {
            dir: root,
            helper: Some(&helper),
            args: &args,
            tip: &head,
            remote: "origin",
        })?;
        let run = git::run_network(root, Some(&helper), &args)
            .map_err(|unavailable| format!("purlis could not start git: {unavailable}"))?;
        if !run.ok() {
            return Err(format!(
                "git could not push the project to {}: {}",
                made.web_url(),
                git_words(&run)
            ));
        }
        followed_as_pushed(root, &branch, &head);
        // The project's remote from here on: an automatic save pushes to it with purlis's
        // helper, and to no other.
        crate::forge::gitcredential::record_push_remote(root, &url);
        Ok(())
    }

    fn take_back(
        &self,
        root: &Path,
        made_repo: bool,
        named: Option<&MadeRepo>,
    ) -> Result<(), String> {
        if made_repo {
            // The repository this run started, with the one commit it made: the files stay.
            let dot_git = root.join(".git");
            let before = crate::secrets::answers::root_git_before_own_act(root);
            return match std::fs::symlink_metadata(&dot_git) {
                Ok(meta) if meta.is_dir() => {
                    std::fs::remove_dir_all(&dot_git).map_err(|err| {
                        format!(
                            "purlis could not remove the repository it started at {} ({err}). \
                             Delete that folder yourself.",
                            dot_git.display()
                        )
                    })?;
                    // The record follows, back to none (#8761).
                    crate::secrets::answers::follow_own_git_act(root, &before).map_err(|why| {
                        format!("purlis could not record that the repository is gone: {why}")
                    })
                }
                _ => Ok(()),
            };
        }
        let Some(made) = named else {
            return Ok(());
        };
        let url = self.push_url(made);
        let origin = git::run(root, &["remote", "get-url", "origin"], git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.line().trim().to_string());
        if origin.as_deref() != Some(url.as_str()) {
            return Ok(());
        }
        git_in(root, &["remote", "remove", "origin"], "forget the remote").map_err(|why| {
            format!(
                "{why}. Remove it yourself with git remote remove origin in {}.",
                root.display()
            )
        })
    }
}

#[cfg(test)]
mod tests;
