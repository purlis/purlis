// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat on a native SSH host pushes from there** (#10267): with its desktop's link cut, held
//! to the host's own gate, and only while the host holds the person's token.
//!
//! The purlis installed on the machine is this build, its chat a sandboxed Codex chat the host
//! composes, and its git real. What stands in: `codex` is a script that runs what the test leaves
//! it ([`StandIn`]), and the machine's `github.com` is the fake forge ([`NativeForge`]).

use std::path::Path;

use purlis_core::driver::Place;
use purlis_core::forge::hostroute::credential::{Ask, Given, HostRepo, Token};
use purlis_core::profilestore::{self, Folders, MachineProfile};
use purlis_session_protocol::session::{ProgramKind, StartProgram, ViewKind};
use purlis_session_protocol::view::{Chunk, Viewer};

use super::*;
use crate::support::native_forge::NativeForge;
use crate::support::remote_rig::until_within;

/// A harness the machine has a stand-in of.
pub(super) struct StandIn {
    /// Its program, and its kind as a profile names it.
    pub(super) kind: &'static str,
    /// What asks it whether it is signed in.
    status: &'static str,
    version: &'static str,
    /// Its sign-in's file, in its profile's folder.
    sign_in: &'static str,
}

pub(super) const CODEX: StandIn = StandIn {
    kind: "codex",
    status: "login status",
    version: "codex-cli 0.147.0",
    sign_in: "auth.json",
};

pub(super) const CLAUDE_CODE: StandIn = StandIn {
    kind: "claude",
    status: "auth status",
    version: stand_in::CLAUDE_CODE_VERSION,
    sign_in: ".credentials.json",
};

impl StandIn {
    /// The harness: signed in, and then the runner of each `orders/<n>.sh` in the folder it starts
    /// in, what it said kept beside it and its code written last. What it was started with is in
    /// `orders/args`, a word a line.
    fn script(&self) -> String {
        format!(
            "#!/bin/sh\n[ \"$1 $2\" = '{}' ] && exit 0\n\
             for word in \"$@\"; do [ \"$word\" = --version ] && {{ echo '{}'; exit 0; }}; done\n\
             {ORDERS}",
            self.status, self.version
        )
    }
}

const ORDERS: &str = r#"mkdir -p orders
printf '%s\n' "$@" > orders/args
while :; do
  for order in orders/*.sh; do
    said=${order%.sh}
    if [ -f "$order" ] && [ ! -e "$said.code" ]; then
      sh "$order" > "$said.out" 2>&1
      echo $? > "$said.ended"
      mv "$said.ended" "$said.code"
    fi
  done
  sleep 0.2
done
"#;

/// The chat's clone of the repo, there for every order after [`CLONE`], and the folder it works in.
/// A bare one: a sandboxed chat never makes a `.git` (`purlis_core::sandbox::PLANTED`).
const CLONE: &str = r#"set -e
export GIT_TEMPLATE_DIR=
rm -rf "$TMPDIR/conform-clone" "$TMPDIR/conform-tree"
mkdir "$TMPDIR/conform-tree"
git clone -q --bare https://github.com/acme/app.git "$TMPDIR/conform-clone"
"#;

/// Of a fine-grained token's shape, and worth nothing.
fn token() -> String {
    format!("{}{}", "github_pat_", "a".repeat(82))
}

/// A sandboxed chat running on the machine, its host holding a token for `acme/app`.
struct Pushing {
    /// Taken back before the machine lets go of the forge.
    rig: Rig,
    pool: OnSshHost,
    machine: String,
    forge: NativeForge,
    place: Place,
    runtime: tokio::runtime::Runtime,
    link: Option<(Client, tokio::task::JoinHandle<()>)>,
    /// The chat's folder on the machine.
    folder: String,
    orders: std::cell::Cell<usize>,
}

impl Pushing {
    fn new() -> Option<Self> {
        let (rig, machine, _config, pool) = rig()?;
        // Before the host starts, which reads the machine's certificates as it does.
        let forge = NativeForge::for_machine(&machine);
        forge.fake.expect_token(&token());
        let desktop = rig.desktop();
        rig.driver.prepare(&desktop).expect("the machine is ready");
        let held = pool.forge_credential(&given()).expect("the token is kept");
        assert_eq!(held.len(), 1, "the machine says it holds one");
        signed_in_to(&CODEX, &machine);

        let place = rig
            .driver
            .start(&Starting::New {
                chat: "01JCHAT0000000000000000000",
                of: FreshOf {
                    plane: PROJECT.into(),
                    workspace: "app".into(),
                    root: None,
                },
                desktop: &desktop,
            })
            .expect("the chat has a place")
            .place;
        let runtime = runtime();
        let (client, mut views, kept, chat) = runtime.block_on(async {
            let (client, views, kept) = linked_with_views(&rig, &place).await;
            client
                .hold_project(PROJECT, "")
                .await
                .expect("the host holds the project");
            has_a_manifest(&machine);
            let chat = client
                .start_program(StartProgram {
                    harness: Some("codex".into()),
                    profile: Some("work".into()),
                    program: Some("01JCHAT0000000000000000000".into()),
                    run: Some("01JRVN00000000000000000000".into()),
                    plane_skills: Some(false),
                    ..StartProgram::of(PROJECT, ProgramKind::Harness)
                })
                .await
                .expect("the sandboxed chat starts on the host");
            (client, views, kept, chat)
        });
        let folder = chats_folder(&CODEX, &machine, || {
            runtime.block_on(still_runs(&client, &mut views, &chat));
        });
        Some(Self {
            rig,
            pool,
            machine,
            forge,
            place,
            runtime,
            link: Some((client, kept)),
            folder,
            orders: std::cell::Cell::new(0),
        })
    }

    /// The desktop goes away: nothing of its link is left on the machine.
    fn cuts_the_link(&mut self) {
        let linked = || as_root(&self.machine, "pgrep -u keeper -f 'purlis bridge'").0;
        assert!(linked(), "the link's bridge runs on the machine");
        let (client, kept) = self.link.take().expect("the link is up");
        kept.abort();
        drop(client);
        until_within(
            PATIENCE,
            "the desktop's link is gone from the machine",
            || !linked(),
        );
    }

    /// What `script` came to in the chat, and what it said.
    fn runs(&self, script: &str) -> (bool, String) {
        let n = self.orders.get() + 1;
        self.orders.set(n);
        ordered(&self.machine, &self.folder, n, script)
    }

    /// The chat commits `text` on a branch `branch` of its own and pushes it, with every git hook
    /// turned off: again for as long as it is told that the host still reads the repo for the first
    /// time, as it is told to.
    fn pushes(&self, branch: &str, text: &str) -> (bool, String) {
        let unhooked = "set -e\ncd \"$TMPDIR/conform-tree\"\n\
             export GIT_DIR=\"$TMPDIR/conform-clone\" GIT_WORK_TREE=\"$TMPDIR/conform-tree\"\n\
             export GIT_AUTHOR_NAME=chat GIT_AUTHOR_EMAIL=chat@example.invalid\n\
             export GIT_COMMITTER_NAME=chat GIT_COMMITTER_EMAIL=chat@example.invalid\n\
             alias unhooked='git -c core.hooksPath=/dev/null -c commit.gpgsign=false'\n";
        let (committed, said) = self.runs(&format!(
            "{unhooked}\
             unhooked checkout -q -b {branch} main\n\
             printf '%s\\n' '{text}' > notes.txt\n\
             unhooked add notes.txt\n\
             unhooked commit -q -m notes"
        ));
        assert!(committed, "{said}");
        let deadline = std::time::Instant::now() + PATIENCE;
        loop {
            let (pushed, said) = self.runs(&format!("{unhooked}unhooked push origin {branch}"));
            let waits = ["purlis is still reading", "purlis is reading"]
                .iter()
                .any(|reading| said.contains(reading));
            if !waits {
                return (pushed, said);
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the host never finished reading the repo: {said}"
            );
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }

    /// The chat has its clone.
    fn clones(&self) {
        let (cloned, said) = self.runs(CLONE);
        assert!(cloned, "the chat clones its repo: {said}");
    }

    /// The chat and its place go, before the rig and the forge do.
    fn ends(mut self) {
        if let Some((_, kept)) = self.link.take() {
            kept.abort();
        }
        self.rig
            .driver
            .stop(&self.place)
            .expect("the chat's place is let go of");
        self.runtime.shutdown_timeout(Duration::from_secs(5));
    }
}

/// The folder on the machine of the chat that takes orders there, once it does; `meanwhile` is
/// asked as long as it does not.
pub(super) fn chats_folder(
    harness: &StandIn,
    machine: &str,
    mut meanwhile: impl FnMut(),
) -> String {
    let mut folder = String::new();
    until_within(PATIENCE, "the chat takes orders", || {
        meanwhile();
        let (there, said) = as_root(
            machine,
            &format!(
                "for p in $(pgrep -u keeper -f '^/bin/sh /usr/local/bin/{}'); do \
                 at=$(readlink /proc/$p/cwd) && [ -f \"$at/orders/args\" ] && printf %s \"$at\" \
                 && exit 0; done; exit 1",
                harness.kind
            ),
        );
        folder = said;
        there
    });
    folder
}

/// What `script`, the chat's order `n`, came to in the chat working in `folder`, and what it
/// said.
pub(super) fn ordered(machine: &str, folder: &str, n: usize, script: &str) -> (bool, String) {
    let at = format!("{folder}/orders/{n}");
    let (left, said) = as_root(
        machine,
        &format!(
            "cat > {at}.new <<'ORDER'\n{script}\nORDER\nchmod 0644 {at}.new && mv {at}.new {at}.sh"
        ),
    );
    assert!(left, "{said}");
    until_within(PATIENCE, "the chat did as it was told", || {
        as_root(machine, &format!("test -e {at}.code")).0
    });
    let (_, code) = as_root(machine, &format!("cat {at}.code"));
    let (_, said) = as_root(machine, &format!("cat {at}.out"));
    (code.trim() == "0", said)
}

/// `chat` runs still; where it ended, this fails with its last screen, which says why.
pub(super) async fn still_runs(client: &Client, views: &mut Acceptor, chat: &str) {
    if running(client).await == [chat] {
        return;
    }
    client
        .attach_view(chat, ViewKind::Terminal)
        .await
        .expect("an ended chat is kept with its last screen");
    let mut screen = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(10), async {
        let stream = views.accept().await.expect("its view opens");
        let mut reader = Viewer::default().accept(stream).await.expect("a view");
        while let Some(chunk) = reader.next().await {
            let (Chunk::Snapshot(bytes) | Chunk::Live(bytes)) = chunk.expect("it draws");
            screen.extend_from_slice(&bytes);
        }
    });
    // What was read by then is told, whether or not its view ended.
    let _ = read.await;
    panic!("the chat ended: {}", String::from_utf8_lossy(&screen));
}

/// The project the host keeps has its manifest, as one whose code crossed to it has (a sandboxed
/// chat starts in no other), and none of the orders another test's chat was left there.
pub(super) fn has_a_manifest(machine: &str) {
    let (made, said) = as_root(
        machine,
        &format!(
            "at=$(find /home/keeper -type d -path '*/{}/{PROJECT}') && [ -d \"$at\" ] && \
             rm -rf \"$at/orders\" && install -o keeper -g keeper -m 0644 /dev/null \"$at/{}\"",
            purlis_core::datahome::PROJECTS,
            purlis_core::plane::MANIFEST,
        ),
    );
    assert!(made, "the kept project is given its manifest: {said}");
}

fn given() -> Ask {
    Ask::Set {
        given: Given {
            project: PROJECT.to_owned(),
            kind: "github".to_owned(),
            host: "github.com".to_owned(),
            token: Token::new(token()),
            repos: vec![HostRepo {
                path: "acme/app".to_owned(),
                repo_id: fake_forge::REPO_ID,
                default_branch: "main".to_owned(),
                node_id: None,
            }],
        },
    }
}

/// The machine has `harness` and the profile `work` of it, signed in: one for sandboxed chats
/// alone, its folder where purlis makes such a profile's.
pub(super) fn signed_in_to(harness: &StandIn, machine: &str) {
    let spellings: Vec<&str> = purlis_core::names::DATA_HOME.spellings().collect();
    let (begun, data) = as_root(
        machine,
        &format!(
            "for name in {}; do at=/home/keeper/.local/share/$name; \
             [ -d $at ] && printf %s $at && exit 0; done; exit 1",
            spellings.join(" ")
        ),
    );
    assert!(begun, "the host has begun its data home");
    let folder = Path::new(&data)
        .join(profilestore::DIR)
        .join("work")
        .join(profilestore::CONFIG);
    let config = tempfile::tempdir().expect("a config home to write it in");
    profilestore::update(config.path(), |store| {
        store.profiles.push(MachineProfile {
            name: "work".to_owned(),
            harness: harness.kind.to_owned(),
            title: "work".to_owned(),
            folders: Folders {
                config: folder.clone(),
                data: None,
            },
            adopted: None,
            imported: None,
            sign_in: None,
            pinned: None,
            sandbox_only: true,
            kept_for: None,
            rest: Default::default(),
        });
    })
    .expect("the profile is written");
    let store = std::fs::read_to_string(profilestore::path(config.path())).expect("the store");
    let kept = profilestore::path(Path::new("/home/keeper/.config"));
    let (made, said) = as_root(
        machine,
        &format!(
            "set -e\n\
             cat > /usr/local/bin/{kind} <<'HARNESS'\n{script}HARNESS\n\
             chmod 0755 /usr/local/bin/{kind}\n\
             cat > {kept} <<'STORE'\n{store}\nSTORE\n\
             chmod 0600 {kept}\n\
             mkdir -p {folder}\n\
             printf '{{\"conform\":true}}' > {folder}/{sign_in}\n\
             chmod -R go= {profiles}\n\
             chown -R keeper: {kept} {profiles}",
            kind = harness.kind,
            script = harness.script(),
            sign_in = harness.sign_in,
            kept = kept.display(),
            folder = folder.display(),
            profiles = Path::new(&data).join(profilestore::DIR).display(),
        ),
    );
    assert!(made, "{said}");
}

/// What a chat's program is started through (`purlis_core::runnerhost::chatunit`) becomes it: the
/// process the host started is the chat's own.
#[test]
fn the_machines_env_becomes_the_program_it_starts() {
    purlis_core::unsteered!();
    let Some((_rig, machine, _config, _pool)) = rig() else {
        return;
    };

    let (ran, said) = as_root(&machine, r#"echo $$; exec env -u NONE sh -c 'echo $$'"#);

    assert!(ran, "{said}");
    let ids: Vec<&str> = said.lines().collect();
    assert!(
        matches!(ids[..], [shell, program] if shell == program),
        "{said}"
    );
}

#[test]
fn a_chat_pushes_with_its_desktops_link_cut() {
    purlis_core::unsteered!();
    let Some(mut chat) = Pushing::new() else {
        return;
    };
    chat.clones();
    chat.cuts_the_link();

    let (pushed, said) = chat.pushes("conform-cut", "nothing to hide");

    assert!(pushed, "{said}");
    assert!(chat.forge.fake.tip("conform-cut").is_some(), "{said}");
    chat.ends();
}

/// Its own `pre-push` hook is turned off, so what stops it is the host's gate.
#[test]
fn a_secret_a_chat_pushes_is_refused_at_the_hosts_gate() {
    purlis_core::unsteered!();
    let Some(chat) = Pushing::new() else {
        return;
    };
    chat.clones();
    // A token's shape no scanner of this repository reads: built here.
    let secret = format!("{}{}", "ghp_", "aB3dE5gH7".repeat(4));

    let (pushed, said) = chat.pushes("conform-secret", &format!("token = {secret}"));

    assert!(!pushed, "{said}");
    assert!(said.contains("notes.txt"), "it says where: {said}");
    assert!(!said.contains(&secret), "the secret is said");
    assert_eq!(chat.forge.fake.events(), [], "nothing reached the forge");
    chat.ends();
}

#[test]
fn a_revoked_token_stops_the_pushes_of_a_chat_that_runs_already() {
    purlis_core::unsteered!();
    let Some(chat) = Pushing::new() else {
        return;
    };
    chat.clones();
    let (pushed, said) = chat.pushes("conform-before", "nothing to hide");
    assert!(pushed, "it pushes while the host holds the token: {said}");
    assert!(chat.forge.fake.tip("conform-before").is_some(), "{said}");

    let held = chat
        .pool
        .forge_credential(&Ask::Revoke {
            project: PROJECT.to_owned(),
            host: Some("github.com".to_owned()),
        })
        .expect("the token is revoked");
    assert!(held.is_empty(), "the machine says it holds none");
    let before = chat.forge.fake.seen().len();

    let (pushed, said) = chat.pushes("conform-after", "nothing to hide either");

    assert!(!pushed, "{said}");
    assert_eq!(chat.forge.fake.tip("conform-after"), None);
    assert_eq!(
        chat.forge.fake.seen().len(),
        before,
        "the forge is asked nothing more"
    );
    chat.ends();
}
