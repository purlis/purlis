// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The intent record, the mark's lock and the open marker** (A2.1, #8140, design §3.4): one
//! append-only file per mark under the newline rule, a mark that cannot be read set aside, the
//! open marker a chat `stat`s, a lock that alone says a mark is live, recovery's first two
//! jobs, and a full disk. Every test here is named for the sweep, so the no-sleep lint reads it
//! (R-606).

use std::path::PathBuf;
use std::sync::Arc;

use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::{
    BranchFate, Folder, FullVolume, IntentLine, LastCommit, Mark, Marked, RemovedWhy, Step,
    Trigger, Writer,
};

mod a_chat_s_check_is_one_stat;
mod a_full_disk_stops_a_removal_where_recovery_finds_it;
mod a_gone_set_aside_path_is_reported_and_nothing_is_written;
mod a_killed_writer_s_mark_is_settled_and_a_live_one_is_not;
mod a_line_written_through_the_real_records_is_read_by_the_removed_reader;
mod a_mark_append_cut_short_by_a_full_disk_is_taken_back;
mod a_mark_id_is_minted_from_the_injected_clock;
mod a_mark_is_settled_only_by_whoever_takes_its_lock;
mod a_mark_s_start_and_end_are_told_to_its_project;
mod a_prune_leaves_a_marked_mark_whose_folder_may_be_in_the_trash;
mod a_prune_recovers_a_mark_left_marked_before_it_removes;
mod a_rebuild_leaves_the_marker_of_a_mark_locked_elsewhere;
mod a_removed_line_from_marked_alone_equals_step_14_s;
mod a_terminal_remove_writes_its_mark_before_it_acts;
mod a_torn_tail_is_dropped_and_the_next_line_starts_fresh;
mod an_unparsable_line_sets_its_folder_aside_as_unreadable;
mod an_unreadable_mark_reads_removing_and_nothing_is_written;
mod an_unwritable_state_refuses_a_removal;
mod every_intent_line_round_trips;
mod recover_decides_from_the_mark_as_it_stands_under_its_lock;
mod removed_files_survive_torn_and_foreign_lines;
mod reveal_opens_a_set_aside_place_by_its_held_walk;
mod the_intent_record_is_private_and_follows_no_link;
mod the_open_marker_exists_only_for_an_open_removal_mark;
mod the_records_list_every_standing_set_aside_mark;
mod the_trash_s_left_lists_a_set_aside_place_only_below_its_root;
mod the_view_s_set_aside_note_names_only_a_place_plainly_below_its_root;
mod with_no_data_home_the_sweep_proposes_and_remove_keeps_the_branch;

/// The workspace every test here marks folders of.
pub const WS: &str = "smart-ide";

/// The reserve a test's records keep: small, so a fake disk's room is counted in lines.
pub const RESERVE: u64 = 4096;

/// Design §3.4's example lines, the elided id, shas and times filled in, each with what it
/// reads as.
pub struct Example {
    pub marked: IntentLine,
    pub moved: IntentLine,
    pub branch: IntentLine,
    pub removed: IntentLine,
    pub deleted: IntentLine,
}

/// The example's mark.
pub const MARK: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VW";

/// The example lines as written, in their order.
pub const EXAMPLE_LINES: [&str; 5] = [
    concat!(
        r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"marked","ts":"2026-11-29T09:12:03Z","#,
        r#""ws":"smart-ide","repo":"purlis","piece":"fix-merge-queue-8015-ab12cd34","#,
        r#""branch":"fix-merge-queue-8015-ab12cd34","judged_tip":"9f31e19d0c2b","base":"main","fate":"deleted","#,
        r#""last_commit":{"sha":"9f31e19d0c2b","subject":"Retry the queue once","at":"2026-11-28T18:00:00Z"},"#,
        r#""checkout_bytes":412000000,"#,
        r#""why":{"kind":"pr_merged","number":8015,"forge":"github"},"trigger":"pr_merge_seen","trigger_request":8015,"#,
        r#""title":"Fix the merge queue retry","by":"sweep","writer":{"pid":4242}}"#
    ),
    concat!(
        r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"moved","ts":"2026-11-29T09:12:04Z","#,
        r#""trash":{"at":"State","path":"trash/01JDQ8Z2X5M3N4P6Q7R8S9T0VW/fix-merge-queue-8015-ab12cd34"},"#,
        r#""dev":16777231,"ino":4411337,"manifest":{"tree":"sha256:ab","record":"sha256:cd"},"entries":1234}"#
    ),
    r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"branch","fate":"deleted","why":null}"#,
    r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"removed","ts":"2026-11-29T09:12:05Z"}"#,
    r#"{"v":1,"mark":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","step":"deleted","ts":"2026-11-29T09:13:00Z","bytes":28311552000}"#,
];

/// [`EXAMPLE_LINES`], read.
pub fn example() -> Example {
    let read = |text: &str| serde_json::from_str::<IntentLine>(text).expect("an example line");
    Example {
        marked: read(EXAMPLE_LINES[0]),
        moved: read(EXAMPLE_LINES[1]),
        branch: read(EXAMPLE_LINES[2]),
        removed: read(EXAMPLE_LINES[3]),
        deleted: read(EXAMPLE_LINES[4]),
    }
}

/// The folder `piece` of [`WS`]'s `purlis`.
pub fn folder(piece: &str) -> Folder {
    Folder {
        ws: WS.to_owned(),
        repo: "purlis".to_owned(),
        piece: piece.to_owned(),
    }
}

/// A mark of `piece`, its id `n` at a fixed millisecond.
pub fn mark(piece: &str, n: u128) -> Mark {
    Mark {
        id: ulid::Ulid::from_parts(1_795_943_523_000, n),
        folder: folder(piece),
    }
}

/// `mark`'s `marked`, its writer `pid`.
pub fn marked(mark: &Mark, pid: u32) -> Step {
    Step::Marked(Box::new(Marked {
        ts: "2026-11-29T09:12:03Z".to_owned(),
        ws: mark.folder.ws.clone(),
        repo: mark.folder.repo.clone(),
        piece: mark.folder.piece.clone(),
        branch: mark.folder.piece.clone(),
        judged_tip: "9f31e19d0c2b".to_owned(),
        upstream: Default::default(),
        base: "main".to_owned(),
        fate: BranchFate::Deleted,
        last_commit: LastCommit {
            sha: "9f31e19d0c2b".to_owned(),
            subject: "Retry the queue once".to_owned(),
            at: "2026-11-28T18:00:00Z".to_owned(),
        },
        checkout_bytes: 412_000_000,
        why: RemovedWhy::OnBase,
        trigger: Trigger::You,
        title: None,
        by: "you".to_owned(),
        writer: Writer { pid },
    }))
}

/// A `<state>` of its own, the project's state folder beside it, and the records in it,
/// written through `volume`.
pub struct State {
    pub _dir: tempfile::TempDir,
    pub state: PathBuf,
    pub project: PathBuf,
    pub records: StateRecords,
}

/// [`State`] on a fake disk with room without end, `volume`.
pub fn state_on(volume: Arc<FullVolume>) -> State {
    let dir = tempfile::tempdir().expect("a folder");
    let base = std::fs::canonicalize(dir.path()).expect("real");
    let state = base.join("state");
    let project = base.join("project-state");
    std::fs::create_dir_all(&project).expect("a folder");
    let records = StateRecords::on(&state, volume, RESERVE).with_project(&project);
    State {
        _dir: dir,
        state,
        project,
        records,
    }
}

/// [`State`] on a fake disk with room without end.
pub fn state() -> (State, Arc<FullVolume>) {
    let volume = Arc::new(FullVolume::new());
    (state_on(volume.clone()), volume)
}

/// `<state>/removing/open/<ws>/<repo>/<piece>`.
pub fn marker(state: &std::path::Path, folder: &Folder) -> PathBuf {
    state
        .join("removing/open")
        .join(&folder.ws)
        .join(&folder.repo)
        .join(&folder.piece)
}

/// The time every line here is written at.
pub const TS: &str = "2026-11-29T09:20:00Z";

/// The variable that makes a test's binary a mark's holder, naming its `<state>`.
const HOLDER: &str = "PURLIS_TEST_MARK_HOLDER_STATE";

/// What a holder does before it says `held`: `marked` takes the lock and writes `marked`
/// through the records (its marker made); `between` takes the lock and appends `marked` by
/// hand, the moment between step 4's append and its marker.
const HOLDER_DOES: &str = "PURLIS_TEST_MARK_HOLDER_DOES";

/// **When this process is a holder**: does what it was asked, says `held`, and keeps the lock
/// until its stdin closes or it is killed. `true` where it was one, and the test ends there.
pub fn as_holder() -> bool {
    use purlis_core::sweep::Records as _;
    use std::io::{BufRead as _, Write as _};
    let Some(state) = std::env::var_os(HOLDER) else {
        return false;
    };
    let records = StateRecords::at(std::path::Path::new(&state));
    let m = mark("fix-held", 7);
    let held = records.lock_mark(&m).unwrap().expect("the lock is free");
    match std::env::var(HOLDER_DOES).as_deref() {
        Ok("between") => {
            records.ready().unwrap();
            let line = purlis_core::sweep::IntentLine {
                v: 1,
                mark: m.id,
                step: marked(&m, std::process::id()),
            };
            let mut text = serde_json::to_vec(&line).unwrap();
            text.push(b'\n');
            std::fs::write(records.file_of(m.id), text).unwrap();
        }
        _ => records.step(&m, marked(&m, std::process::id())).unwrap(),
    }
    println!("held");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().lock().lines().count();
    drop(held);
    true
}

/// A holder of `state`'s mark `fix-held` doing `does`, started from the test `exact` of this
/// binary, once it has said `held`.
pub fn holder(state: &std::path::Path, does: &str, exact: &str) -> std::process::Child {
    use std::io::BufRead as _;
    let mut child = purlis_core::forklock::spawn(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", exact, "--nocapture", "--test-threads=1"])
            .env(HOLDER, state)
            .env(HOLDER_DOES, does)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()),
    )
    .unwrap();
    let out = child.stdout.take().unwrap();
    let mut lines = std::io::BufReader::new(out).lines();
    let said = lines
        .by_ref()
        .map_while(Result::ok)
        // libtest writes `test <name> ... ` with no newline first, so the word ends a line.
        .any(|line| line.ends_with("held"));
    assert!(said, "the holder said it holds the lock");
    // The rest is read to its end, so the holder's last words never meet a closed pipe.
    std::thread::spawn(move || lines.for_each(drop));
    child
}

/// `set_aside` at the project's state folder's `path`, as a run that could not put it back
/// writes it (A4.3's reveal and #9115's trash tests).
pub fn set_aside_in_project(path: &str) -> Step {
    Step::SetAside {
        ts: TS.to_owned(),
        at: purlis_core::sweep::Place {
            at: purlis_core::sweep::PlaceRoot::Project,
            path: path.to_owned(),
        },
        why: purlis_core::sweep::SetAsideWhy::CouldNotPutBack(purlis_core::sweep::FailWhy::InUse),
    }
}
