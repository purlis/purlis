// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner makes room before a send of code or a chat's start** (#10752, D-DISK-8), once for
//! all that ask together, and refuses what still does not fit before anything of it is taken or
//! made, naming what holds the disk. What is cleared is the core's own tests'
//! (`purlis_core::sweep::runner`): the disk here is the test's.

use super::*;
use crate::{ChatsHere, Clears, Short};
use purlis_session_protocol::session::{
    Holder, HolderKind, ProgramKind, Pushed, StartProgram, Told,
};

const GB: u64 = 1_000_000_000;
/// Below it the disk is short whatever is asked.
const FLOOR: u64 = 2 * GB;

/// **The runner's disk**: what is free, and what one clearing leaves free.
#[derive(Clone)]
struct Disk(Arc<Inner>);

struct Inner {
    /// `None` is a disk whose free space cannot be read.
    free: Mutex<Option<u64>>,
    /// What each clearing leaves free, the first first; one past the last leaves it as it is.
    leaves: Mutex<Vec<u64>>,
    /// The bytes each clearing was run for.
    runs: Mutex<Vec<u64>>,
    /// Shut, a clearing goes on.
    gate: (Mutex<bool>, std::sync::Condvar),
    /// The folders each clearing asks to take, and whether it was let.
    asks_for: Mutex<Vec<PathBuf>>,
    let_take: Mutex<Vec<bool>>,
    /// `None` while they are measured.
    holders: Mutex<Option<Vec<Holder>>>,
}

impl Disk {
    fn of(free: Option<u64>, leaves: &[u64]) -> Disk {
        Disk(Arc::new(Inner {
            free: Mutex::new(free),
            leaves: Mutex::new(leaves.to_vec()),
            runs: Mutex::default(),
            gate: (Mutex::new(false), std::sync::Condvar::new()),
            asks_for: Mutex::default(),
            let_take: Mutex::default(),
            holders: Mutex::new(Some(Vec::new())),
        }))
    }

    fn shuts(&self) {
        *self.0.gate.0.lock().unwrap() = true;
    }

    fn opens(&self) {
        *self.0.gate.0.lock().unwrap() = false;
        self.0.gate.1.notify_all();
    }

    fn runs(&self) -> Vec<u64> {
        self.0.runs.lock().unwrap().clone()
    }

    async fn is_run(&self) {
        tokio::time::timeout(PATIENCE, async {
            while self.runs().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("a clearing runs");
    }

    async fn has_free(&self, free: u64) {
        tokio::time::timeout(PATIENCE, async {
            while *self.0.free.lock().unwrap() != Some(free) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the clearing ran to its end");
    }
}

impl Clears for Disk {
    fn look(&self, _: &dyn ChatsHere) -> Duration {
        Duration::from_secs(3600)
    }

    fn short(&self, _: &Path, needs: u64) -> Option<Short> {
        let free = (*self.0.free.lock().unwrap())?;
        let below_floor = free < FLOOR;
        (below_floor || needs > free).then_some(Short { free, below_floor })
    }

    fn make_room(&self, here: &dyn ChatsHere, needs: u64, _: Duration) {
        for folder in &*self.0.asks_for.lock().unwrap() {
            let held = here.hold(folder);
            self.0.let_take.lock().unwrap().push(held.is_some());
        }
        self.0.runs.lock().unwrap().push(needs);
        let shut = self.0.gate.0.lock().unwrap();
        drop(
            self.0
                .gate
                .1
                .wait_timeout_while(shut, 2 * PATIENCE, |shut| *shut)
                .unwrap(),
        );
        let mut leaves = self.0.leaves.lock().unwrap();
        if !leaves.is_empty() {
            *self.0.free.lock().unwrap() = Some(leaves.remove(0));
        }
    }

    fn holders(&self, _: &Path) -> Option<Vec<Holder>> {
        self.0.holders.lock().unwrap().clone()
    }

    fn disk_held(&self, _: &Path, measure: bool) -> session::DiskHeld {
        let free = *self.0.free.lock().unwrap();
        session::DiskHeld {
            free,
            size: free.map(|_| 387 * GB),
            holders: self.0.holders.lock().unwrap().clone().filter(|_| measure),
        }
    }
}

fn holding(kind: HolderKind, gb: u64) -> Holder {
    Holder {
        kind,
        bytes: gb * GB,
    }
}

/// A runner on `disk`, which waits `within` for room.
fn on(disk: &Disk, within: Duration) -> Runner {
    let mut runner = a_runner();
    runner.host = runner
        .host
        .clone()
        .clearing_with(disk.clone())
        .waiting_for_room_at_most(within);
    runner
}

fn held(bytes: u64) -> Option<session::CodeHeld> {
    Some(session::CodeHeld {
        most_bytes: 1 << 40,
        within_secs: 60,
        bytes: Some(bytes),
        send_id: None,
        sha256: None,
        from: None,
    })
}

/// A desktop's window on `runner`, holding the project.
async fn desktop(runner: &Runner) -> (Arc<Client>, Acceptor) {
    let (client, streams) = through_the_relay(Scope::LocalUi, runner).await;
    client.hold_project(PROJECT, "").await.unwrap();
    (Arc::new(client), streams)
}

/// The answer to a send of `bytes` the runner is to refuse.
async fn sends(client: &Client, bytes: u64) -> Refusal {
    tokio::time::timeout(
        PATIENCE,
        client.take_code_held(PROJECT, REPO, 7, vec![fix()], None, held(bytes)),
    )
    .await
    .expect("answered")
    .expect_err("refused")
    .refusal()
    .expect("the host refused it")
    .clone()
}

/// A send of four bytes, taken.
async fn sends_four(client: &Client, streams: &mut Acceptor) {
    let asked = client.take_code_held(PROJECT, REPO, 7, vec![fix()], None, held(4));
    let writing = async {
        let mut stream = code_stream(streams, 7).await;
        let _ = stream.write_all(b"four").await;
        let _ = stream.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("the take was answered");
    answered.expect("taken");
}

async fn starts(client: &Client, kind: ProgramKind) -> Result<(), Refusal> {
    tokio::time::timeout(
        PATIENCE,
        client.start_program(StartProgram::of(PROJECT, kind)),
    )
    .await
    .expect("answered")
    .map(drop)
    .map_err(|why| why.refusal().expect("the host refused it").clone())
}

#[tokio::test]
async fn a_send_on_a_disk_below_its_floor_is_taken_once_room_is_made() {
    let disk = Disk::of(Some(GB), &[9 * GB]);
    let runner = on(&disk, PATIENCE);
    let (client, mut streams) = desktop(&runner).await;

    sends_four(&client, &mut streams).await;

    assert_eq!(disk.runs(), [4]);
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_send_larger_than_what_is_free_makes_room_for_its_own_bytes() {
    let disk = Disk::of(Some(3 * GB), &[4 * GB]);
    let runner = on(&disk, PATIENCE);
    let (client, _streams) = desktop(&runner).await;

    let refusal = sends(&client, 5 * GB).await;

    assert_eq!(disk.runs(), [5 * GB]);
    let data = refusal.data();
    assert_eq!((data.needs, data.free), (Some(5 * GB), Some(4 * GB)));
}

#[tokio::test]
async fn a_send_with_nothing_left_to_clear_is_refused_before_its_first_byte_with_the_three_largest()
{
    let disk = Disk::of(Some(GB), &[]);
    *disk.0.holders.lock().unwrap() = Some(vec![
        holding(HolderKind::Caches, 12),
        holding(HolderKind::Profiles, 1),
        holding(HolderKind::BranchFolders, 310),
        holding(HolderKind::Repositories, 4),
    ]);
    let runner = on(&disk, PATIENCE);
    let (client, mut streams) = desktop(&runner).await;

    let refusal = sends(&client, 9).await;

    assert_eq!(refusal.code, session::NO_ROOM, "{refusal:?}");
    let data = refusal.data();
    assert_eq!((data.needs, data.free), (Some(9), Some(GB)));
    assert_eq!(
        data.holders,
        [
            holding(HolderKind::BranchFolders, 310),
            holding(HolderKind::Caches, 12),
            holding(HolderKind::Repositories, 4),
        ]
    );
    let opened = tokio::time::timeout(Duration::from_millis(200), streams.accept()).await;
    assert!(opened.is_err(), "no stream is opened for its bytes");
    assert!(runner.recorded.taken.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_chats_start_on_a_disk_below_its_floor_makes_room_or_starts_nothing() {
    let disk = Disk::of(Some(GB), &[9 * GB]);
    let runner = on(&disk, PATIENCE);
    let (client, _streams) = desktop(&runner).await;
    starts(&client, ProgramKind::Harness)
        .await
        .expect("it starts once room is made");
    assert_eq!(disk.runs(), [0]);

    let disk = Disk::of(Some(GB), &[]);
    *disk.0.holders.lock().unwrap() = Some(vec![holding(HolderKind::Caches, 12)]);
    let runner = on(&disk, PATIENCE);
    let (client, _streams) = desktop(&runner).await;
    let refusal = starts(&client, ProgramKind::Harness)
        .await
        .expect_err("refused");
    assert_eq!(refusal.code, session::NO_ROOM, "{refusal:?}");
    assert_eq!(refusal.data().holders, [holding(HolderKind::Caches, 12)]);
    assert!(
        ChatsHere::open(&runner.host, &runner.projects.join(PROJECT)).is_empty(),
        "nothing of it was made"
    );
    starts(&client, ProgramKind::Shell)
        .await
        .expect("a shell still opens on a full runner");
}

/// The folder a chat is to stand in keeps what is built there, and the workspace's others do not.
#[tokio::test]
async fn room_for_a_start_is_never_made_in_the_folder_it_is_to_stand_in() {
    let mut start = StartProgram::of(PROJECT, ProgramKind::Harness);
    start.workspace = Some("app".into());
    let in_the_workspace = start.clone();
    start.branch_folder = Some(session::BranchFolder {
        repo: "web".into(),
        piece: "fix".into(),
        branch: "fix".into(),
        name: None,
        email: None,
        origin: None,
        base: None,
    });
    for (start, let_take) in [
        (start, [false, true, false]),
        (in_the_workspace, [true, true, false]),
    ] {
        let disk = Disk::of(Some(GB), &[9 * GB]);
        let runner = on(&disk, PATIENCE);
        let (client, _streams) = desktop(&runner).await;
        let workspace = runner.projects.join(PROJECT).join("workspaces/app");
        let folder = |piece: &str| workspace.join(".worktrees/web").join(piece);
        for piece in ["fix", "other"] {
            std::fs::create_dir_all(folder(piece)).unwrap();
        }
        *disk.0.asks_for.lock().unwrap() = vec![folder("fix"), folder("other"), workspace.clone()];
        client.start_program(start).await.expect("starts");
        assert_eq!(*disk.0.let_take.lock().unwrap(), let_take);
    }
}

/// A window before 1.140 reads a start's `no_room` as one that may have run.
#[tokio::test]
async fn an_older_desktops_start_is_refused_as_one_that_started_nothing() {
    let disk = Disk::of(Some(GB), &[]);
    let runner = on(&disk, PATIENCE);
    let link = as_scope_speaking(Scope::LocalUi, runner.host.clone(), before_it()).await;
    let (client, _streams, _heard) = Client::new(link);
    client.hold_project(PROJECT, "").await.unwrap();
    let refusal = starts(&client, ProgramKind::Harness).await.unwrap_err();
    assert_eq!(refusal.code, session::NOT_STARTED, "{refusal:?}");
    assert!(refusal.why.contains("no room"), "{refusal:?}");
}

/// It has nothing to wait for, and no id a Cancel could name it by.
#[tokio::test]
async fn a_send_that_brings_no_bundle_waits_for_no_room() {
    let disk = Disk::of(Some(GB), &[]);
    let runner = on(&disk, PATIENCE);
    let (client, mut streams) = desktop(&runner).await;
    let nothing = held(0).map(|held| session::CodeHeld {
        bytes: None,
        ..held
    });
    let asked = client.take_code_held(PROJECT, REPO, 7, vec![fix()], None, nothing);
    let writing = async {
        let _ = code_stream(&mut streams, 7).await.shutdown().await;
    };
    let (answered, ()) = tokio::time::timeout(PATIENCE, async { tokio::join!(asked, writing) })
        .await
        .expect("answered");
    answered.expect("taken");
    assert!(disk.runs().is_empty());
}

#[tokio::test]
async fn a_send_dropped_while_room_is_made_ends_at_once_and_lets_its_repository_go() {
    let disk = Disk::of(Some(GB), &[9 * GB]);
    disk.shuts();
    let runner = on(&disk, 2 * PATIENCE);
    let (client, mut streams) = desktop(&runner).await;
    let (other, _others) = desktop(&runner).await;
    let id = purlis_session_protocol::code::SendId(1);
    let sending = tokio::spawn({
        let client = Arc::clone(&client);
        let named = held(4).map(|held| session::CodeHeld {
            send_id: Some(id),
            ..held
        });
        async move {
            client
                .take_code_held(PROJECT, REPO, 6, vec![fix()], None, named)
                .await
        }
    });
    disk.is_run().await;

    tokio::time::timeout(PATIENCE, other.code_drop(id))
        .await
        .expect("answered while room is made")
        .expect("dropped");
    tokio::time::timeout(PATIENCE, sending)
        .await
        .expect("it ended")
        .unwrap()
        .expect_err("nothing was taken");
    assert!(runner.recorded.taken.lock().unwrap().is_empty());

    disk.opens();
    disk.has_free(9 * GB).await;
    sends_four(&client, &mut streams).await;
    assert_eq!(runner.recorded.taken.lock().unwrap().len(), 1);
}

/// The run it joined stopped at the first ask's time, not its own.
#[tokio::test]
async fn an_ask_that_joined_another_has_its_own_time() {
    let disk = Disk::of(Some(GB), &[GB, 9 * GB]);
    disk.shuts();
    let runner = on(&disk, Duration::from_secs(2));
    let (client, _streams) = desktop(&runner).await;
    let starting = || {
        let client = Arc::clone(&client);
        tokio::spawn(async move { starts(&client, ProgramKind::Harness).await })
    };
    let first = starting();
    disk.is_run().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let second = starting();
    first.await.unwrap().expect_err("its time ran out");
    disk.opens();
    second.await.unwrap().expect("room was made in its time");
    assert_eq!(disk.runs().len(), 2);
}

#[tokio::test]
async fn a_send_and_a_start_that_come_together_run_one_clearing() {
    for leaves in [&[9 * GB][..], &[]] {
        let disk = Disk::of(Some(GB), leaves);
        disk.shuts();
        let runner = on(&disk, PATIENCE);
        let (client, _streams) = desktop(&runner).await;
        let starting = tokio::spawn({
            let client = Arc::clone(&client);
            async move { starts(&client, ProgramKind::Harness).await }
        });
        disk.is_run().await;
        let sending = tokio::spawn({
            let client = Arc::clone(&client);
            async move { sends(&client, 20 * GB).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(disk.runs().len(), 1, "one runs at a time");
        disk.opens();
        let (started, refusal) = (starting.await.unwrap(), sending.await.unwrap());

        assert_eq!(refusal.code, session::NO_ROOM);
        assert_eq!(started.is_ok(), !leaves.is_empty(), "{started:?}");
        // With nothing left to clear below the floor, a second would find nothing either. One
        // that stopped because the start had room is run again for the send's own bytes.
        let expected: &[u64] = if leaves.is_empty() {
            &[0]
        } else {
            &[0, 20 * GB]
        };
        assert_eq!(disk.runs(), expected);
    }
}

#[tokio::test]
async fn past_its_time_limit_what_is_free_answers_and_the_clearing_runs_to_its_end() {
    let disk = Disk::of(Some(GB), &[9 * GB]);
    disk.shuts();
    let runner = on(&disk, Duration::from_millis(400));
    let (client, mut streams) = desktop(&runner).await;
    let sending = tokio::spawn({
        let client = Arc::clone(&client);
        async move { sends(&client, 4).await }
    });
    disk.is_run().await;
    // Everything else the runner is asked is answered meanwhile.
    tokio::time::timeout(
        Duration::from_millis(300),
        client.heads_held(PROJECT, "other"),
    )
    .await
    .expect("answered while room is made")
    .expect("answered");
    let refusal = sending.await.unwrap();
    assert_eq!(refusal.code, session::NO_ROOM, "{refusal:?}");
    assert_eq!(refusal.data().free, Some(GB));

    disk.opens();
    disk.has_free(9 * GB).await;
    sends_four(&client, &mut streams).await;
    assert_eq!(disk.runs().len(), 1, "the one that ran on made the room");
}

#[tokio::test]
async fn holders_not_measured_in_time_are_left_out_and_never_hold_the_refusal_up() {
    let disk = Disk::of(Some(GB), &[]);
    *disk.0.holders.lock().unwrap() = None;
    let runner = on(&disk, Duration::from_millis(300));
    let (client, _streams) = desktop(&runner).await;
    let refusal = sends(&client, 4).await;
    assert_eq!(refusal.code, session::NO_ROOM);
    assert!(refusal.data().holders.is_empty());
}

#[tokio::test]
async fn a_disk_whose_free_space_cannot_be_read_refuses_no_send_and_no_start() {
    let disk = Disk::of(None, &[]);
    let runner = on(&disk, PATIENCE);
    let (client, mut streams) = desktop(&runner).await;
    sends_four(&client, &mut streams).await;
    starts(&client, ProgramKind::Harness).await.expect("starts");
    assert!(disk.runs().is_empty());
}

#[tokio::test]
async fn a_desktop_that_goes_away_leaves_the_clearing_to_the_next() {
    let disk = Disk::of(Some(GB), &[9 * GB]);
    disk.shuts();
    let runner = on(&disk, PATIENCE);
    let link = as_scope(Scope::LocalUi, runner.host.clone()).await;
    let (leaves, _streams, _events) = Client::new(link);
    leaves.hold_project(PROJECT, "").await.unwrap();
    let sending = tokio::spawn(async move {
        let _ = leaves
            .take_code_held(PROJECT, REPO, 7, vec![fix()], None, held(4))
            .await;
    });
    disk.is_run().await;
    sending.abort();
    let _ = sending.await;
    drop((_streams, _events));

    let (client, _streams) = desktop(&runner).await;
    let starting = tokio::spawn(async move { starts(&client, ProgramKind::Harness).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    disk.opens();
    starting.await.unwrap().expect("it starts");
    assert_eq!(disk.runs().len(), 1);
}

/// What the link of `version` that asked is told while room is made for its send.
async fn told_to(version: Version) -> Vec<bool> {
    let disk = Disk::of(Some(GB), &[]);
    let runner = on(&disk, PATIENCE);
    let link = as_scope_speaking(Scope::LocalUi, runner.host.clone(), version).await;
    let (client, _streams, mut heard) = Client::new(link);
    client.hold_project(PROJECT, "").await.unwrap();
    client.subscribe(Default::default()).await.unwrap();
    let refusal = sends(&client, 4).await;
    assert_eq!(refusal.code, session::NO_ROOM, "{version:?}");
    let mut told = Vec::new();
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(200), heard.recv()).await
    {
        if let Told::Pushed(Pushed::MakingRoom { going }) = event {
            told.push(going);
        }
    }
    told
}

/// The version before a runner made room.
fn before_it() -> Version {
    Version {
        minor: session::MAKES_ROOM.minor - 1,
        ..session::MAKES_ROOM
    }
}

#[tokio::test]
async fn the_link_that_asked_hears_that_room_is_made_where_it_knows_the_word() {
    assert_eq!(told_to(session::VERSION).await, [true, false]);
    assert!(told_to(before_it()).await.is_empty());
}

#[tokio::test]
async fn a_window_that_asks_is_told_how_full_the_runners_disk_is_and_what_holds_it() {
    let disk = Disk::of(Some(21 * GB), &[]);
    let holders = vec![
        holding(HolderKind::BranchFolders, 200),
        holding(HolderKind::BuildOutputs, 168),
    ];
    *disk.0.holders.lock().unwrap() = Some(holders.clone());
    let runner = on(&disk, PATIENCE);
    let (client, _streams) = desktop(&runner).await;
    let said = client.disk_held(true).await.unwrap();
    assert_eq!((said.free, said.size), (Some(21 * GB), Some(387 * GB)));
    assert_eq!(said.holders, Some(holders));
    assert_eq!(client.disk_held(false).await.unwrap().holders, None);
    assert!(disk.runs().is_empty(), "nothing is cleared for the asking");
}

#[tokio::test]
async fn a_host_that_clears_nothing_knows_neither_and_says_so() {
    let runner = a_runner();
    let (client, _streams) = desktop(&runner).await;
    let said = client.disk_held(true).await.unwrap();
    assert_eq!(said, session::DiskHeld::default());
}

#[tokio::test]
async fn a_refusal_names_no_build_outputs_beside_the_branch_folders_they_are_in() {
    let disk = Disk::of(Some(GB), &[]);
    *disk.0.holders.lock().unwrap() = Some(vec![
        holding(HolderKind::BranchFolders, 200),
        holding(HolderKind::BuildOutputs, 168),
        holding(HolderKind::Caches, 12),
    ]);
    let runner = on(&disk, PATIENCE);
    let (client, _streams) = desktop(&runner).await;
    let refusal = sends(&client, 4).await;
    assert_eq!(
        refusal.data.unwrap().holders,
        [
            holding(HolderKind::BranchFolders, 200),
            holding(HolderKind::Caches, 12)
        ]
    );
}
