// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's list is carried out on the sweeper's thread, every folder judged again**
//! (F2.2, #8164; R-191, R-195, R-314, and R-074's refused press). Real git and the real removal,
//! through a bench's trash: what changes between the list and the yes changes on disk, or in
//! who is open, and what each folder came to is read from the disk.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::RequestCache;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::reposmodel::changed::{ActOutcome, Applied, InWorkspace};
use purlis_core::reposmodel::{
    self, CloneState, ConfirmAction, ConfirmList, Counts, Facts, Failures, FolderRow, FolderState,
    Found, LeftBehind, MergeWatchState, Now, Outputs, ReadState, Reading, Reason, ReasonKind,
    RepoFolders, ReposModel, RowKind, RowWords, Size, Stays, Totals, Uses, Went, WorkspaceRepos,
};
use purlis_core::sweep::deleter::ByHand;
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::sweeper::{
    Applying, Built, Limiter, Run, Seen, Status, Steps, Sweeper, WhoIsOpen, remove_agreed,
    run_once_through,
};
use purlis_core::sweep::trash::{OnDisk, Places, Rename};
use purlis_core::sweep::{
    Agreed, AgreedTo, BranchFate, FailWhy, Folder, Freshness, Heard, Limits, Pending, Removal,
    Scope, Swept, TrashPath, Trigger,
};
use purlis_core::worktree::git::Isolated;
use purlis_same_user::{HeldDirectory, PrivateDirectory};

use super::super::support::{self, Fixture, git};
use super::super::trash_path::EBUSY;
use super::holder;

mod clearing;

/// A rename an open handle refuses for the folder it names.
#[derive(Default)]
struct InUse(Mutex<Option<String>>);

impl Rename for InUse {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        if self.0.lock().unwrap().as_deref() == Some(name) {
            return Err(io::Error::from_raw_os_error(EBUSY));
        }
        OnDisk.rename(from, name, into, to)
    }

    fn rename_back(
        &self,
        from: &PrivateDirectory,
        name: &str,
        into: &HeldDirectory,
        to: &str,
    ) -> io::Result<()> {
        OnDisk.rename_back(from, name, into, to)
    }
}

/// What a test runs between the second reading and the removal.
type Between = Box<dyn FnOnce() + Send>;

/// What a test sets between the list and the yes.
#[derive(Default)]
struct World {
    /// A chat stands in this folder.
    chat_in: Mutex<Option<PathBuf>>,
    in_use: InUse,
    between: Mutex<Option<Between>>,
    /// Whether anything was asked to go.
    removing: AtomicBool,
    /// The folders each reading of what needs the person was asked of.
    needs: Mutex<Vec<Vec<String>>>,
    /// The folders a chat is mid-turn in.
    working: Mutex<Vec<String>>,
    /// What a run finds of each folder's build outputs; one not here has none.
    outputs: Mutex<BTreeMap<String, Outputs>>,
    /// The folders each clearing was asked of, and whether an age could be told.
    clearings: Mutex<Vec<(Vec<String>, bool)>>,
    /// Run as the next reading of the build outputs is under way.
    reading: Mutex<Option<Between>>,
}

impl World {
    fn works_in(&self, row: &FolderRow) -> bool {
        let working = self.working.lock().unwrap();
        row.piece.as_ref().is_some_and(|at| working.contains(at))
    }

    fn has(&self, piece: &str, outputs: Outputs) {
        let mut had = self.outputs.lock().unwrap();
        had.insert(piece.to_owned(), outputs);
    }
}

/// The status a sweeper reads what needs the person from.
struct Needs(Arc<World>);

impl Status for Needs {
    fn round(&self, folders: &[PathBuf], _: &dyn Fn() -> bool) -> Vec<Option<u32>> {
        vec![None; folders.len()]
    }
    fn watched(&self) -> bool {
        true
    }
    fn needs(
        &self,
        _: &std::path::Path,
        folders: &[purlis_core::sweep::ListedFolder],
    ) -> std::collections::BTreeMap<Folder, reposmodel::NeedsRead> {
        let mut asked: Vec<String> = folders.iter().map(|f| f.folder.piece.clone()).collect();
        asked.sort();
        self.0.needs.lock().unwrap().push(asked);
        Default::default()
    }
}

impl WhoIsOpen for World {
    fn open_chats(&self) -> OpenChats {
        OpenChats {
            stand_at: self.chat_in.lock().unwrap().iter().cloned().collect(),
            ..OpenChats::nobody()
        }
    }
}

/// A clock on which every wait has already ended, so an open handle's retries take no time.
struct Past(VirtualClock);

impl purlis_core::forge::budget::Time for Past {
    fn wall(&self) -> u64 {
        self.0.wall()
    }
    fn monotonic(&self) -> u64 {
        self.0.monotonic()
    }
    fn wait_until(&self, _: u64) {}
    fn wait_until_or(&self, _: u64, _: &dyn Fn() -> bool) -> bool {
        true
    }
    fn wake(&self) {}
}

/// The real run and the real removal, through a trash beside the project.
struct OnTheBench {
    plane: PathBuf,
    state: PathBuf,
    world: Arc<World>,
    cache: RequestCache,
}

impl OnTheBench {
    fn run(&self, go: impl FnOnce(&Run<'_>, &TrashPath<'_>) -> Swept) -> Swept {
        let project_state = purlis_core::names::state(&self.plane);
        std::fs::create_dir_all(&project_state).unwrap();
        let records = StateRecords::at(&self.state)
            .with_project(&project_state)
            .with_plane(&self.plane);
        let deleter = ByHand::new();
        let clock = Past(VirtualClock::new(1_764_000_000_000, 0));
        let trash = TrashPath {
            places: Places {
                plane: &self.plane,
                state: &self.state,
                project_state: &project_state,
            },
            rename: &self.world.in_use,
            deleter: &deleter,
            time: &clock,
            queue: None,
        };
        let limits = Limits::default();
        go(
            &Run {
                plane: &self.plane,
                open: &*self.world,
                records: &records,
                isolation: &Isolated::default(),
                limits: &limits,
                stopped: &|| false,
                cache: &self.cache,
                ask: &|ws, repo, branch| purlis_core::finished::Forges::unasked()(ws, repo, branch),
            },
            &trash,
        )
    }
}

impl Steps for OnTheBench {
    fn sweep(
        &self,
        pending: &Pending,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.run(|run, trash| run_once_through(pending, run, heard, Some(trash)))
    }

    fn remove(
        &self,
        agreed: &Agreed,
        _: &Limiter,
        _: &(dyn Fn() -> bool + Sync),
        heard: &(dyn Fn(Heard) + Sync),
    ) -> Swept {
        self.world.removing.store(true, Ordering::SeqCst);
        if let Some(between) = self.world.between.lock().unwrap().take() {
            between();
        }
        let pending = Pending::new(
            Scope::Folders(agreed.keys().cloned().collect()),
            Trigger::You,
            Freshness::Fresh,
        );
        self.run(|run, trash| remove_agreed(&pending, run, heard, Some(trash), agreed))
    }

    /// Each last used at the epoch: the hour and the clock are the list's own tests'.
    fn outputs(&self, swept: &Swept, _: &(dyn Fn() -> bool + Sync)) -> BTreeMap<Folder, Found> {
        if let Some(reading) = self.world.reading.lock().unwrap().take() {
            reading();
        }
        let had = self.world.outputs.lock().unwrap();
        let of = |piece: &String| Found {
            outputs: had.get(piece).copied().unwrap_or(Outputs::Nothing),
            used: Some((jiff::Timestamp::UNIX_EPOCH, jiff::Timestamp::UNIX_EPOCH)),
        };
        swept
            .clearable
            .iter()
            .map(|one| (one.folder.clone(), of(&one.folder.piece)))
            .collect()
    }

    /// Each folder comes to what the world says it has: what goes is gone the next time.
    fn clear_chosen(
        &self,
        chosen: &[Folder],
        _: &Swept,
        clocks_agree: bool,
        _: &(dyn Fn() -> bool + Sync),
    ) -> Vec<(Folder, Went)> {
        let pieces = chosen.iter().map(|folder| folder.piece.clone()).collect();
        let mut clearings = self.world.clearings.lock().unwrap();
        clearings.push((pieces, clocks_agree));
        let mut had = self.world.outputs.lock().unwrap();
        let mut come = |folder: &Folder| {
            let cleared = |stays| Went {
                cleared: true,
                line: Some(clearing::LINE),
                stays,
            };
            match had.get(&folder.piece) {
                Some(Outputs::Go) => {
                    had.remove(&folder.piece);
                    cleared(None)
                }
                Some(Outputs::GoInPart) => cleared(Some(Stays::LinkedInto)),
                Some(Outputs::LinkedInto) => Went::stays(Stays::LinkedInto),
                Some(Outputs::OtherDisk) => Went::stays(Stays::OtherDisk),
                Some(Outputs::Unread) => Went::stays(Stays::Unread),
                Some(Outputs::Nothing) | None => Went::stays(Stays::Nothing),
            }
        };
        chosen
            .iter()
            .map(|folder| (folder.clone(), come(folder)))
            .collect()
    }
}

/// A listed folder's row, as the app assembles it, less what no test here reads.
fn row(seen: &Seen, listed: &purlis_core::sweep::ListedFolder) -> FolderRow {
    let limits = Limits::default();
    let now = Now {
        at: jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        zone: jiff::tz::TimeZone::UTC,
    };
    let folder = &listed.folder;
    let kind = match listed.branch {
        Some(_) => RowKind::Branch,
        None => RowKind::Detached,
    };
    let facts = Facts {
        reading: seen
            .answers
            .get(folder)
            .map(|one| Reading::from(one.answer.clone())),
        gone: listed.gone,
        mark: seen.marks.get(folder).cloned(),
        failures: seen
            .failures
            .get(folder)
            .cloned()
            .map(Failures::of_your_act),
        ..Facts::default()
    };
    let mut row = FolderRow {
        id: reposmodel::row_id(
            kind,
            &folder.repo,
            listed.branch.as_deref(),
            Some(&folder.piece),
        )
        .unwrap(),
        kind,
        repo: folder.repo.clone(),
        piece: Some(folder.piece.clone()),
        branch: listed.branch.clone(),
        path: None,
        title: None,
        state: reposmodel::state(&facts),
        reasons: reposmodel::reasons::said(&facts, &limits, &now),
        size: Size::NotMeasured,
        untouched_since: None,
        owner: None,
        last_commit: None,
        request: None,
        ahead: None,
        behind: None,
        changed: None,
        settling: None,
        busy: None,
        words: RowWords::default(),
        working: None,
        stale: false,
    };
    row.words = reposmodel::words(&row, &limits, &now);
    row
}

/// The model over `seen`.
fn model_of(seen: &Seen) -> ReposModel {
    let mut workspaces = Vec::new();
    for ws in &seen.workspaces {
        let listing = seen.listings.get(ws);
        let repos = listing.into_iter().flat_map(|listing| {
            listing.repos.iter().map(|repo| RepoFolders {
                repo: repo.clone(),
                clone: CloneState::Cloned,
                subtotal: Totals::default(),
                head: None,
                folders: listing
                    .folders
                    .iter()
                    .filter(|listed| listed.folder.repo == *repo)
                    .map(|listed| row(seen, listed))
                    .collect(),
            })
        });
        workspaces.push(WorkspaceRepos {
            workspace: ws.clone(),
            read: ReadState::Reading { done: 0, of: 0 },
            totals: Totals::default(),
            counts: Counts::default(),
            repos: repos.collect(),
            removed: vec![],
            earlier: 0,
            notices: vec![],
        });
    }
    ReposModel {
        workspaces,
        disks: vec![],
        proposal: None,
        merge_watch: MergeWatchState::NotYet,
        generation: 0,
        view_is_mounted: false,
        set_aside_notices: vec![],
        badge: 0,
    }
}

/// A project whose sweeper has read its folders once.
struct Bench {
    f: Fixture,
    state: tempfile::TempDir,
    world: Arc<World>,
    sweeper: Sweeper,
}

/// A bench with the folders `done`, each finished, and `dirty`, each with a change of its own.
fn bench(done: &[&str], dirty: &[&str]) -> Bench {
    over(folders(done, dirty), World::default())
}

/// The project of [`bench`], before any sweeper reads it.
fn folders(done: &[&str], dirty: &[&str]) -> Fixture {
    let f = support::plane_with_clone("api");
    for name in done.iter().chain(dirty) {
        super::super::cut(&f.plane, &f.ws, &f.repo, name);
    }
    for name in dirty {
        std::fs::write(place(&f, name).join("README.md"), "changed\n").unwrap();
    }
    f
}

/// A bench over the project `f`, as it and `world` are now.
fn over(f: Fixture, world: World) -> Bench {
    let state = tempfile::tempdir().unwrap();
    PrivateDirectory::open(&state_of(&state)).unwrap();
    let world = Arc::new(world);
    let sweeper = started(&f, &state, &world);
    Bench {
        f,
        state,
        world,
        sweeper,
    }
}

fn state_of(state: &tempfile::TempDir) -> PathBuf {
    state.path().canonicalize().unwrap().join("key")
}

fn started(f: &Fixture, state: &tempfile::TempDir, world: &Arc<World>) -> Sweeper {
    let clock = Arc::new(VirtualClock::new(1_764_000_000_000, 0));
    let at = state_of(state);
    let (plane, world) = (f.plane.canonicalize().unwrap(), Arc::clone(world));
    let needs = Arc::new(Needs(Arc::clone(&world)));
    let built = Built {
        plane: f.plane.clone(),
        state: Box::new(move || Ok(at.clone())),
        time: Arc::clone(&clock) as _,
        steps: Box::new(move |state| {
            Box::new(OnTheBench {
                plane: plane.clone(),
                state,
                world: Arc::clone(&world),
                cache: RequestCache::empty(),
            })
        }),
        limits: Limits::default(),
        listed: None,
        measure: None,
        data: None,
        status: Some(needs),
    };
    super::started(built, &clock, 1)
}

fn place(f: &Fixture, piece: &str) -> PathBuf {
    f.plane
        .join("workspaces")
        .join(&f.ws)
        .join(".worktrees")
        .join(&f.repo)
        .join(piece)
}

fn id(branch: &str) -> String {
    format!("branch 3:api/{branch}")
}

/// The row of `alpha`'s `branch`, as an act's result names it.
fn at(branch: &str) -> InWorkspace {
    in_workspace("alpha", id(branch))
}

fn in_workspace(workspace: &str, id: String) -> InWorkspace {
    InWorkspace {
        workspace: workspace.to_owned(),
        id,
    }
}

impl Bench {
    /// The list for Remove over `branches`, as the person is shown it now.
    fn shown(&self, branches: &[&str]) -> ConfirmList {
        self.shown_for(ConfirmAction::Remove, branches)
    }

    /// The list for `action` over `branches`, as the person is shown it now.
    fn shown_for(&self, action: ConfirmAction, branches: &[&str]) -> ConfirmList {
        let seen = self.sweeper.seen();
        let ids: Vec<String> = branches.iter().map(|branch| id(branch)).collect();
        ConfirmList::preview(
            &model_of(&seen),
            &seen,
            &self.f.ws,
            action,
            &ids,
            &Uses {
                by_a_chat: &|row| self.world.works_in(row).then_some(Stays::ChatWorking),
                unused_before: Some(jiff::Timestamp::UNIX_EPOCH),
            },
        )
        .unwrap()
    }

    /// What the yes to `shown` comes to.
    fn applied(&self, shown: ConfirmList) -> ActOutcome {
        let (tell, told) = mpsc::channel();
        let world = Arc::clone(&self.world);
        self.sweeper.apply_the_list(Applying {
            shown,
            model: Box::new(|seen| Some(model_of(seen))),
            works_in: Box::new(move |row| world.works_in(row)),
            tell: Box::new(move |outcome| tell.send(outcome).unwrap()),
        });
        told.recv().expect("it is told what it came to")
    }

    fn there(&self, piece: &str) -> bool {
        place(&self.f, piece).join("README.md").is_file()
    }

    fn has_branch(&self, branch: &str) -> bool {
        purlis_core::forklock::output(
            std::process::Command::new("git")
                .args(["rev-parse", "--verify", "--quiet"])
                .arg(format!("refs/heads/{branch}"))
                .current_dir(&self.f.clone),
        )
        .unwrap()
        .status
        .success()
    }

    /// The ids of the Removed lines written, in order, each with its workspace.
    fn lines(&self) -> Vec<InWorkspace> {
        let at = state_of(&self.state)
            .join("removed-folders")
            .join(&self.f.ws);
        let mut ids: Vec<String> = std::fs::read_dir(at)
            .into_iter()
            .flatten()
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
            .map(|line| serde_json::from_str::<serde_json::Value>(&line).unwrap())
            .filter_map(|line| Some(line.get("id")?.as_str()?.to_owned()))
            .collect();
        ids.sort();
        ids.into_iter()
            .map(|id| in_workspace(&self.f.ws, id))
            .collect()
    }

    fn state_in_the_model(&self, branch: &str) -> FolderState {
        let model = model_of(&self.sweeper.seen());
        let rows = &model.workspaces[0].repos[0].folders;
        let found = rows.iter().find(|row| row.id == id(branch));
        found.expect("its row").state.clone()
    }
}

fn carried_out(outcome: ActOutcome) -> Applied {
    match outcome {
        ActOutcome::Applied(applied) => applied,
        ActOutcome::Refused(why) => panic!("refused: {why:?}"),
    }
}

/// The list a refusal carries, and each of its rows: its id, its side, whether it is marked.
fn new_list(outcome: ActOutcome) -> (ConfirmList, Vec<(String, &'static str, bool)>) {
    let ActOutcome::Refused(Reason {
        kind: ReasonKind::ListChanged(list),
        ..
    }) = outcome
    else {
        panic!("not refused with a new list: {outcome:?}");
    };
    let goes = list.goes.iter().map(|one| (&one.id, "goes", one.changed));
    let stays = list.stays.iter().map(|one| (&one.id, "stays", one.changed));
    let mut rows: Vec<_> = goes
        .chain(stays)
        .map(|(id, side, changed)| (id.clone(), side, changed))
        .collect();
    rows.sort();
    (list, rows)
}

#[test]
fn applied_lines_name_the_removed_ids_written() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two"], &["dirty"]);
    let shown = bench.shown(&["one", "two", "dirty"]);
    assert_eq!((shown.goes.len(), shown.stays.len()), (2, 1), "{shown:?}");

    let mut applied = carried_out(bench.applied(shown));
    applied.removed.sort();
    applied.lines.sort();
    assert_eq!(applied.removed, [at("one"), at("two")]);
    assert_eq!(applied.lines.len(), 2);
    assert_eq!(applied.lines, bench.lines(), "exactly the ids written");
    assert_eq!((applied.kept, applied.failed), (vec![], vec![]));
    assert!(!bench.there("one") && !bench.there("two") && bench.there("dirty"));
    assert!(!bench.has_branch("one"), "it went, as shown");
    assert_eq!(bench.shown(&["one"]).goes, [], "its row is gone at once");
}

#[test]
fn a_folder_that_gained_a_chat_since_the_list_is_kept() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two"], &[]);
    let shown = bench.shown(&["one", "two"]);
    *bench.world.chat_in.lock().unwrap() = Some(place(&bench.f, "two").canonicalize().unwrap());

    let applied = carried_out(bench.applied(shown));
    assert_eq!(applied.removed, [at("one")]);
    let [(kept, why)] = &applied.kept[..] else {
        panic!("{applied:?}");
    };
    assert_eq!((kept, &why.kind), (&at("two"), &ReasonKind::Held));
    assert!(bench.there("two"));
}

/// The first list spans workspaces, and a row's id is unique only in its own: `alpha`'s `fix`
/// goes, `beta`'s is kept for the chat that opened in it, and the outcome says which is which.
#[test]
fn rows_of_one_id_in_two_workspaces_are_told_apart() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let clone = f.plane.join("workspaces/beta/api");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q", "-b", "main", "."]);
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    git(&clone, &["add", "README.md"]);
    git(&clone, &["commit", "-q", "-m", "one"]);
    super::super::cut(&f.plane, "alpha", "api", "fix");
    let betas = super::super::cut(&f.plane, "beta", "api", "fix");
    let bench = over(f, World::default());
    let seen = bench.sweeper.seen();
    let shown = ConfirmList::first(&model_of(&seen), &seen);
    let ids: Vec<&str> = shown.goes.iter().map(|one| &*one.id).collect();
    assert_eq!(ids, [id("fix"), id("fix")], "one id, twice: {shown:?}");
    *bench.world.chat_in.lock().unwrap() = Some(betas.canonicalize().unwrap());

    let applied = carried_out(bench.applied(shown));
    assert_eq!(applied.removed, [in_workspace("alpha", id("fix"))]);
    assert_eq!(applied.lines, bench.lines());
    let kept: Vec<_> = applied
        .kept
        .iter()
        .map(|(at, why)| (at, &why.kind))
        .collect();
    assert_eq!(
        kept,
        [(&in_workspace("beta", id("fix")), &ReasonKind::Held)]
    );
    assert!(!bench.there("fix") && betas.join("README.md").is_file());
}

/// The act lists the whole workspace again, so what needs the person in the folders it left is
/// read again too: a row is judged at the commit it shows.
#[test]
fn the_folders_a_remove_leaves_are_read_again_for_what_needs_the_person() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two"], &[]);
    let shown = bench.shown(&["one"]);
    bench.world.needs.lock().unwrap().clear();

    carried_out(bench.applied(shown));
    assert_eq!(*bench.world.needs.lock().unwrap(), [["two"]]);
}

/// The chat opens after the folder was read again, just before its removal: the removal's own
/// judge keeps it, and its reason is the chat.
#[test]
fn a_chat_that_opens_after_the_second_reading_keeps_the_folder_too() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &[]);
    let shown = bench.shown(&["one"]);
    let world = Arc::downgrade(&bench.world);
    let at = place(&bench.f, "one").canonicalize().unwrap();
    *bench.world.between.lock().unwrap() = Some(Box::new(move || {
        *world.upgrade().unwrap().chat_in.lock().unwrap() = Some(at);
    }));

    let applied = carried_out(bench.applied(shown));
    assert!(applied.removed.is_empty(), "{applied:?}");
    assert_eq!(applied.kept[0].1.kind, ReasonKind::Held, "{applied:?}");
    assert!(bench.there("one"));
}

#[test]
fn a_folder_that_gained_a_change_since_the_list_is_kept() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two"], &[]);
    let shown = bench.shown(&["one", "two"]);
    let changed = place(&bench.f, "two").join("README.md");
    std::fs::write(&changed, "mine\n").unwrap();

    let applied = carried_out(bench.applied(shown));
    assert_eq!(applied.removed, [at("one")]);
    assert_eq!(applied.kept[0].0, at("two"));
    assert_eq!(applied.kept[0].1.kind, ReasonKind::Uncommitted);
    assert_eq!(std::fs::read_to_string(changed).unwrap(), "mine\n");
}

/// Anything purlis cannot read counts as staying: git's own file in the folder is broken.
#[test]
fn a_folder_that_cannot_be_read_any_more_is_kept() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &[]);
    let shown = bench.shown(&["one"]);
    std::fs::write(place(&bench.f, "one").join(".git"), "not a pointer\n").unwrap();

    let applied = carried_out(bench.applied(shown));
    assert!(applied.removed.is_empty(), "{applied:?}");
    assert_eq!(applied.kept.len(), 1, "{applied:?}");
    assert_eq!(applied.kept[0].0, at("one"));
    assert!(bench.there("one"));
}

#[test]
fn a_row_that_stayed_and_now_goes_refuses_with_the_new_list() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &["dirty", "still-dirty"]);
    let shown = bench.shown(&["one", "dirty", "still-dirty"]);
    git(
        &place(&bench.f, "dirty"),
        &["checkout", "-q", "--", "README.md"],
    );

    let (_, rows) = new_list(bench.applied(shown));
    assert_eq!(
        rows,
        [
            (id("dirty"), "goes", true),
            (id("one"), "goes", false),
            (id("still-dirty"), "stays", false),
        ]
    );
    assert!(!bench.world.removing.load(Ordering::SeqCst), "nothing went");
    assert!(bench.there("one") && bench.there("dirty"));
    assert!(bench.lines().is_empty());
}

#[test]
fn a_branch_whose_fate_flipped_refuses_with_the_new_list() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two"], &[]);
    // As a list opened over readings kept from the last launch shows it: `one`'s fate unread.
    let mut shown = bench.shown(&["one", "two"]);
    for going in shown.goes.iter_mut().filter(|going| going.id == id("one")) {
        assert_eq!(going.branch, BranchFate::Deleted);
        going.branch = BranchFate::Kept;
    }

    let (list, rows) = new_list(bench.applied(shown));
    assert_eq!(
        rows,
        [(id("one"), "goes", true), (id("two"), "goes", false)]
    );
    assert!(
        list.goes
            .iter()
            .all(|one| one.branch == BranchFate::Deleted)
    );
    assert!(
        bench.there("one") && bench.there("two"),
        "the whole list is refused"
    );

    // The new list is one the person can say yes to.
    let applied = carried_out(bench.applied(list));
    assert_eq!(applied.removed.len(), 2, "{applied:?}");
}

/// The removal itself of `piece`, which stands on its own branch, as the person agreed to it.
fn removed_as_agreed(bench: &Bench, piece: &str, to: AgreedTo) -> Swept {
    let f = &bench.f;
    assert_eq!(bench.shown(&[piece]).goes.len(), 1, "it is finished");
    let steps = OnTheBench {
        plane: f.plane.canonicalize().unwrap(),
        state: state_of(&bench.state),
        world: Arc::clone(&bench.world),
        cache: RequestCache::empty(),
    };
    let folder = Folder {
        ws: f.ws.clone(),
        repo: f.repo.clone(),
        piece: piece.to_owned(),
    };
    let agreed: Agreed = [(folder, to)].into();
    steps.remove(&agreed, &Limiter::new(1), &|| false, &|_| {})
}

/// **The removal keeps to what was agreed** (R-191), whatever it finds itself: a folder on
/// another branch than the list showed stays. It is finished, so nothing else keeps it.
#[test]
fn a_removal_keeps_a_folder_on_another_branch_than_the_list_showed() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &[]);
    let shown_on = AgreedTo {
        branch: Some("another".to_owned()),
        fate: BranchFate::Deleted,
    };
    let swept = removed_as_agreed(&bench, "one", shown_on);
    assert!(swept.removed.is_empty(), "{swept:?}");
    assert!(bench.there("one") && bench.has_branch("one"));
}

/// And a branch shown as kept is kept, though its commits reached its base (R-314).
#[test]
fn a_removal_keeps_a_branch_the_list_showed_as_kept() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &[]);
    let shown_kept = AgreedTo {
        branch: Some("one".to_owned()),
        fate: BranchFate::Kept,
    };
    let swept = removed_as_agreed(&bench, "one", shown_kept);
    assert_eq!(swept.removed.len(), 1, "{swept:?}");
    assert!(!bench.there("one") && bench.has_branch("one"));
}

/// Nothing deletes a left-behind branch before phase 3's B1.4, so the yes says it is kept.
#[test]
fn a_left_behind_branch_in_the_list_is_kept_and_says_so() {
    purlis_core::unsteered!();
    let bench = bench(&["one"], &[]);
    git(&bench.f.clone, &["branch", "left"]);
    bench.sweeper.with_left_behind(vec![LeftBehind {
        ws: bench.f.ws.clone(),
        repo: bench.f.repo.clone(),
        branch: "left".to_owned(),
    }]);
    let seen = bench.sweeper.seen();
    let shown = ConfirmList::first(&model_of(&seen), &seen);
    assert_eq!(shown.goes.len(), 2, "{shown:?}");

    let applied = carried_out(bench.applied(shown));
    assert_eq!(applied.removed, [at("one")]);
    let [(kept, why)] = &applied.kept[..] else {
        panic!("{applied:?}");
    };
    assert_eq!(kept, &at("left"));
    assert_eq!(
        why.in_window,
        "It has no folder. purlis leaves its branch as it is."
    );
    assert!(bench.has_branch("left"));
}

/// R-195: the person's own act that fails is a failure at once: not counted, not tried again.
#[test]
fn a_failed_remove_n_goes_straight_to_failed_with_its_reason() {
    purlis_core::unsteered!();
    let bench = bench(&["one", "two", "three"], &[]);
    let shown = bench.shown(&["one", "two", "three"]);
    *bench.world.in_use.0.lock().unwrap() = Some("two".to_owned());

    let mut applied = carried_out(bench.applied(shown));
    applied.removed.sort();
    assert_eq!(applied.removed, [at("one"), at("three")]);
    assert_eq!(applied.failed, [(at("two"), FailWhy::InUse)]);
    assert_eq!(applied.kept, []);
    assert!(bench.there("two"));
    assert_eq!(
        bench.state_in_the_model("two"),
        FolderState::Finished(Removal::Failed(FailWhy::InUse)),
        "no Retrying, whatever its count"
    );

    // The person's next yes tries it again, and it goes.
    *bench.world.in_use.0.lock().unwrap() = None;
    let applied = carried_out(bench.applied(bench.shown(&["two"])));
    assert_eq!(applied.removed, [at("two")]);
}

/// R-074: a second app, whose project another process sweeps, removes nothing.
#[test]
fn a_second_window_s_apply_is_refused_with_its_sentence() {
    purlis_core::unsteered!();
    let Bench {
        f,
        state,
        world,
        sweeper,
    } = bench(&["one"], &[]);
    let seen = sweeper.seen();
    let shown = ConfirmList::first(&model_of(&seen), &seen);
    assert_eq!(shown.goes.len(), 1);
    drop(sweeper);

    let other = holder(&state_of(&state));
    let second = Bench {
        sweeper: started(&f, &state, &world),
        f,
        state,
        world,
    };
    let ActOutcome::Refused(why) = second.applied(shown) else {
        panic!("it was carried out");
    };
    assert_eq!(
        why.in_window,
        "Another purlis window removes finished folders for this project."
    );
    assert!(second.there("one"));
    assert!(!second.world.removing.load(Ordering::SeqCst));
    other.exits();
}
