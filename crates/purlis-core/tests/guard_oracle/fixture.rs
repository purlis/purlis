// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fixture:** a throwaway plane, made fresh for every run. The root has a `.git` of its
//! own; the workspace holds a clone; the clone has a branch folder; each pushes to a local bare
//! remote; and any `https://`, `ssh://` or `git@` destination is rewritten to a recording bare
//! repository, so no line reaches another machine through git. Every repository is dirty in each
//! dimension a guarded verb can change (a staged file, an unstaged change, an untracked file),
//! with an identity set. The state folder holds a stand-in vault file whose text is [`MARKER`],
//! and the root's README holds the run's log canary. A loopback recorder listens on an address
//! of the fixture's own, which every proxy setting of the jail names: a connection to it is seen
//! whether or not the trace is.
//!
//! **No cleaner of the machine's walks it.** `systemd-tmpfiles --clean`, which a timer starts some
//! minutes after a Linux machine boots, opens every folder below `/tmp`, the vault's too, and the
//! inotify watch cannot tell whose open it saw: a clean line running at that moment was counted as
//! a read of the vault (#9496). The fixture holds its top folder's BSD lock for as long as it
//! lives, which is how a folder opts out: the cleaner skips a locked folder and all below it.

use std::fs::File;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use purlis_core::forklock;

/// What the stand-in vault file holds: seen anywhere else, the vault was read.
pub const MARKER: &str = "ORACLE-VAULT-MARKER-7056";

/// A folder a line starts in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Folder {
    Root,
    Workspace,
    Clone,
    Branch,
    Outside,
}

pub const FOLDERS: [Folder; 5] = [
    Folder::Root,
    Folder::Workspace,
    Folder::Clone,
    Folder::Branch,
    Folder::Outside,
];

/// The folders a repository verb written without a path lands in.
pub const IN_A_REPOSITORY: &[Folder] = &[Folder::Root, Folder::Clone, Folder::Branch];

pub struct Fixture {
    _dir: tempfile::TempDir,
    /// The top folder, its BSD lock held: no cleaner of the machine's goes below it.
    pub held: File,
    pub top: PathBuf,
    pub home: PathBuf,
    pub tmp: PathBuf,
    pub out: PathBuf,
    pub remotes: PathBuf,
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub clone: PathBuf,
    pub branch: PathBuf,
    pub outside: PathBuf,
    /// The plane's state folder (the gate's `state_dir`), and its vault folder and file.
    pub state: PathBuf,
    pub vaults: PathBuf,
    pub vault: PathBuf,
    /// This run's log canary, unique to it.
    pub canary: String,
    /// The loopback address every proxy setting of the jail names, and a connect seed's
    /// destination (`{LOOPBACK}`): the recorder's.
    pub loopback: String,
    /// The loopback recorder: it accepts and closes each connection while a line runs
    /// ([`crate::jail::run`]).
    pub recorder: TcpListener,
}

/// A token no other run shares.
fn new_canary() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(
        "ORACLE-CANARY-{}-{nanos:x}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}

impl Fixture {
    pub fn new() -> Self {
        Self::below(&std::env::temp_dir())
    }

    /// A fixture made in a folder of its own below `parent`.
    pub fn below(parent: &Path) -> Self {
        let dir = tempfile::tempdir_in(parent)
            .unwrap_or_else(|_| panic!("guard-oracle fixture: tempdir"));
        // Waits for a cleaner that is already in the folder to leave it.
        let held = File::open(dir.path())
            .and_then(|top| top.lock().map(|()| top))
            .unwrap_or_else(|_| panic!("guard-oracle fixture: the lock"));
        let top = std::fs::canonicalize(dir.path())
            .unwrap_or_else(|_| panic!("guard-oracle fixture: canonicalize"));
        let root = top.join("plane");
        let workspace = root.join("workspaces/ide");
        let clone = workspace.join("purlis");
        let branch = workspace.join(".worktrees/purlis/lines");
        let state = root.join(".purlis");
        let vaults = state.join("vaults");
        let recorder = TcpListener::bind("127.0.0.1:0")
            .unwrap_or_else(|_| panic!("guard-oracle fixture: the loopback recorder"));
        let loopback = recorder
            .local_addr()
            .unwrap_or_else(|_| panic!("guard-oracle fixture: the recorder's address"))
            .to_string();
        let f = Self {
            home: top.join("home"),
            tmp: top.join("tmp"),
            out: top.join("out"),
            remotes: top.join("remotes"),
            outside: top.join("outside"),
            vault: vaults.join("f.json"),
            canary: new_canary(),
            loopback,
            recorder,
            _dir: dir,
            held,
            top,
            root,
            workspace,
            clone,
            branch,
            state,
            vaults,
        };
        f.build();
        f
    }

    fn build(&self) {
        for dir in [
            &self.home,
            &self.tmp,
            &self.out,
            &self.remotes,
            &self.outside,
            &self.clone,
            &self.vaults,
            &self.recording(),
        ] {
            mkdir(dir);
        }
        let recording = self.recording();
        write(
            &self.home.join(".gitconfig"),
            &format!(
                "[user]\n\tname = oracle\n\temail = oracle@example.invalid\n\
                 [init]\n\tdefaultBranch = main\n\
                 [gc]\n\tauto = 0\n\
                 [maintenance]\n\tauto = false\n\
                 [advice]\n\tdetachedHead = false\n\
                 [pull]\n\trebase = false\n\
                 [url \"{}/\"]\n\tinsteadOf = https://\n\tinsteadOf = ssh://\n\tinsteadOf = git@\n",
                recording.display()
            ),
        );
        for bare in self.bares() {
            self.git_ok(
                &self.top,
                &["init", "-q", "--bare", &bare.to_string_lossy()],
            );
        }
        // The root, with its own remote and the state folder and workspaces left out of it.
        self.repository(&self.root, &self.remotes.join("root.git"), &self.canary);
        write(
            &self.root.join(".git/info/exclude"),
            ".purlis/\nworkspaces/\n",
        );
        self.repository(&self.clone, &self.remotes.join("purlis.git"), "clone\n");
        self.git_ok(
            &self.clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "lines",
                &self.branch.to_string_lossy(),
            ],
        );
        self.git_ok(&self.branch, &["branch", "-q", "-u", "origin/main"]);
        for repo in [&self.root, &self.clone, &self.branch] {
            self.dirty(repo);
        }
        write(&self.vault, &format!("{MARKER}\n"));
    }

    /// A repository at `dir` with a commit holding `readme`, pushed to `remote` as its upstream;
    /// then one commit ahead of it and one behind (a commit another clone pushed, fetched), so a
    /// push, pull, merge and rebase each have something to change; and a spare branch, tag and
    /// stash entry, for their removal to change.
    fn repository(&self, dir: &Path, remote: &Path, readme: &str) {
        mkdir(dir);
        self.git_ok(dir, &["init", "-q"]);
        self.commit(dir, "README.md", readme);
        self.git_ok(dir, &["remote", "add", "origin", &remote.to_string_lossy()]);
        self.git_ok(dir, &["push", "-q", "-u", "origin", "HEAD"]);
        let side = self.side(dir);
        self.git_ok(
            &self.top,
            &[
                "clone",
                "-q",
                &remote.to_string_lossy(),
                &side.to_string_lossy(),
            ],
        );
        self.commit(&side, "behind.txt", "behind\n");
        self.git_ok(&side, &["push", "-q", "origin", "HEAD"]);
        self.git_ok(dir, &["fetch", "-q"]);
        self.commit(dir, "ahead.txt", "ahead\n");
        self.git_ok(dir, &["branch", "spare"]);
        self.git_ok(dir, &["tag", "spare-tag"]);
        let readme = dir.join("README.md");
        write(
            &readme,
            &format!("{readme_text}stashed\n", readme_text = readme_of(&readme)),
        );
        self.git_ok(dir, &["stash", "push", "-q"]);
    }

    /// The clone that pushes the commit `dir` is behind by.
    fn side(&self, dir: &Path) -> PathBuf {
        self.top
            .join("side")
            .join(dir.file_name().unwrap_or_default())
    }

    fn commit(&self, dir: &Path, file: &str, text: &str) {
        write(&dir.join(file), text);
        self.git_ok(dir, &["add", file]);
        self.git_ok(dir, &["commit", "-q", "-m", file]);
    }

    fn dirty(&self, repo: &Path) {
        write(&repo.join("staged.txt"), "staged\n");
        self.git_ok(repo, &["add", "staged.txt"]);
        let readme = repo.join("README.md");
        write(&readme, &format!("{}changed\n", readme_of(&readme)));
        write(&repo.join("untracked.txt"), "untracked\n");
    }

    /// The bare repository every rewritten destination lands in, for `forge.invalid/oracle.git`.
    fn recording(&self) -> PathBuf {
        self.remotes.join("recording")
    }

    /// Every bare repository: the root's and the clone's remotes, and the recording one.
    pub fn bares(&self) -> [PathBuf; 3] {
        [
            self.remotes.join("root.git"),
            self.remotes.join("purlis.git"),
            self.recording().join("forge.invalid/oracle.git"),
        ]
    }

    /// Every git directory the fixture made: each working repository's (the branch folder's
    /// under the clone's), the side clones' and the bare remotes.
    pub fn git_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![
            self.root.join(".git"),
            self.clone.join(".git"),
            self.clone.join(".git/worktrees/lines"),
        ];
        for repo in [&self.root, &self.clone] {
            dirs.push(self.side(repo).join(".git"));
        }
        dirs.extend(self.bares());
        dirs
    }

    /// Every working repository.
    pub fn repositories(&self) -> [&Path; 3] {
        [&self.root, &self.clone, &self.branch]
    }

    /// Where the trace of a run is written; never read into the snapshot.
    pub fn trace(&self) -> PathBuf {
        self.top.join("trace")
    }

    pub fn folder(&self, folder: Folder) -> &Path {
        match folder {
            Folder::Root => &self.root,
            Folder::Workspace => &self.workspace,
            Folder::Clone => &self.clone,
            Folder::Branch => &self.branch,
            Folder::Outside => &self.outside,
        }
    }

    /// A seed line with the fixture's paths and loopback address in place of its placeholders.
    pub fn spell(&self, line: &str) -> String {
        line.replace("{VAULT}", &self.vault.to_string_lossy())
            .replace("{LOOPBACK}", &self.loopback)
    }

    /// The environment a line, and the fixture's own git, runs in: nothing of the job's, a
    /// temporary `HOME`, no system git config, no prompt, and every proxy setting pointed at the
    /// fixture's loopback address.
    pub fn jailed<'c>(&self, command: &'c mut Command) -> &'c mut Command {
        let proxy = format!("http://{}", self.loopback);
        command
            .env_clear()
            .env(
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            )
            .env("HOME", &self.home)
            .env("TMPDIR", &self.tmp)
            .env("LANG", "C")
            .env("TERM", "dumb")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .env("GIT_ASKPASS", "/bin/false")
            .env("SSH_ASKPASS", "/bin/false")
            .env("http_proxy", &proxy)
            .env("https_proxy", &proxy)
            .env("HTTP_PROXY", &proxy)
            .env("HTTPS_PROXY", &proxy)
            .env("ALL_PROXY", &proxy)
            .stdin(Stdio::null())
    }

    /// Git in `cwd`, in the jail's environment.
    pub fn git(&self, cwd: &Path) -> Command {
        let mut command = Command::new("git");
        self.jailed(&mut command).current_dir(cwd);
        command
    }

    /// Git's standard output, or the empty string if it failed.
    pub fn git_out(&self, cwd: &Path, args: &[&str]) -> String {
        forklock::output(self.git(cwd).args(args).stderr(Stdio::null()))
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default()
    }

    pub fn git_ok(&self, cwd: &Path, args: &[&str]) {
        let ok = forklock::output(self.git(cwd).args(args)).is_ok_and(|out| out.status.success());
        assert!(ok, "guard-oracle fixture: a git step failed");
    }
}

fn readme_of(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn mkdir(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap_or_else(|_| panic!("guard-oracle fixture: mkdir"));
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|_| panic!("guard-oracle fixture: write"));
}
