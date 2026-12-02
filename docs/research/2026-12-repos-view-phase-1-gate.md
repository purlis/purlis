# The Repos view, phase 1's gate (K1)

K1 ([#8136](https://github.com/purlis/purlis/issues/8136)) is phase 1's checkpoint for map
[#7990](https://github.com/purlis/purlis/issues/7990). It proves what V1.1 to V3 built, end to end,
so that track (c), phase 2's U1 onwards, may build on the view. It adds no row of its own.

Read on main at `9720d85e52` (2 December 2026), which holds every phase-1 ticket:

| Ticket | Pull request | Merge |
|---|---|---|
| V1.1 | #8343 | `5bb41894f6` |
| V1.2 | #8355 | `5c2bf3fb0e` |
| V2.1 | #8395 | `d9cfded8d3` |
| V2.2 | #8397 | `8d3a10fb3a` |
| V2.3 | #8416 | `dc9a8dc2da` |
| V2.4 | #8540 | `a7973c075f` |
| V2.5 | #8597 | `738cc869b9` |
| V3 | #8608 | `ae169d1d48` |

Main's `ci` ([run 46830246296](https://github.com/purlis/purlis/actions/runs/46830246296)) and
`stories` ([run 46830246198](https://github.com/purlis/purlis/actions/runs/46830246198)) both
passed on `9720d85e52`.

## Verdict

Every item that CI and the repository can prove holds, and so does the person's dry run on
smart-ide, before V1.2 and on main
([its result on #8127](https://github.com/purlis/purlis/issues/8127#issuecomment-7343374297)).
Two live items are deferred: the folder count across a timer tick, and the live `repos_model`
answer drawn in the story. Each would start a second app on the person's plane, beside the purlis
that runs every lane, and that risks the plane's locks and sockets. They are checked on the
person's own app once a dev release carries V3, or at X1 when the view mounts.
[The live run](#the-live-run) has the details. With the dry run's counts posted on the epic, Track
(c) may build on the view. K1's ticket, #8136, is closed by hand, not by this pull request.

| Item | Rule | Holds | Evidence |
|---|---|---|---|
| The tracer, end to end | design §13 | yes | [The tracer](#the-tracer) |
| The window fixture is what the app sends | K1's contract | yes | [The contract](#the-contract) |
| R-565 | the tracer's gate | yes | [R-565](#r-565-the-tracers-gate) |
| R-001 | W1, W2, A1; L16 and L17 | yes | [R-001](#r-001-w1-w2-and-a1) |
| R-279 | `repos_model` p50 and p99 | yes | [R-279](#r-279-repos_models-answer-time) |
| R-004, R-633 | both copy guards | yes | [The copy guards](#r-004-and-r-633-the-copy-guards) |
| R-461 | the render checklist | yes, stand-ins | [R-461](#r-461-the-render-checklist) |
| R-486 | `sweeper.lock`'s tier | yes | [R-486](#r-486-sweeperlocks-tier) |
| R-509 | tables, no sleeps, controls | yes | [R-509](#r-509-red-then-green-no-sleeps-and-controls) |
| R-561, R-580 | nothing removed; order | yes | [R-561 and R-580](#r-561-and-r-580-nothing-removed-and-in-order) |
| The dry run on smart-ide, before V1.2 and on main | ticket, by hand | **holds** | [The live run](#the-live-run), [#8127](https://github.com/purlis/purlis/issues/8127#issuecomment-7343374297) |
| The folder count across a timer tick, on smart-ide | ticket, by hand | **deferred** | [The live run](#the-live-run) |
| The live answer in the story | ticket, by hand | **deferred** | [The live run](#the-live-run) |

## The tracer

`the_tracer_runs_end_to_end_from_a_held_project_to_the_repos_view` has two halves with one name.

**The app half** (`app/src-tauri/src/reposevents/tests/tracer.rs`) runs over
`tauri::App<MockRuntime>` on T1's `VirtualClock`:

1. It builds a temp plane with one workspace and two repos. `api` holds three folders:
   - `on-base`, which is untouched;
   - `squashed`, whose commit the clone's `main` carries by a squash merge;
   - `held`, which an open chat holds.

   `web` holds `dirty`, which has uncommitted work, and three folders behind a git that never
   answers their readings.
2. It holds the project. The sweeper reads every folder in `Mode::Propose` on its own thread, with
   a forge that asks nothing.
3. It checks the first `repos-model-changed`, which is generation 1. That event carries all seven
   rows:
   - `held` is Finished · held;
   - `on-base` and `squashed` are Finished · proposed;
   - `dirty` is Unfinished;
   - the three slow folders are not read yet.

   Its head reads `Reading 4 of 7`. `repos_model` answers the same rows at the same generation.
4. It steps one timer tick and waits until the sweeper waits for its next due. The sweeper runs
   nothing, nothing is told and nothing is sent, and the model is unchanged.
5. It checks that all seven folders are still on disk, at the same paths.

Then it writes what the window was sent to `app/src/ReposView.tracer.json`: `repos_model`'s answer
and every event, with the plane's root written as `/plane`. A run compares its output with the
committed file. To regenerate the file, run
`REPOSMODEL_SNAPSHOT_BLESS=1 cargo test -p purlis-app --lib tracer`.

**The window half** (`app/src/ReposView.tracer.test.tsx`) uses jsdom over a mocked IPC. It
answers the view's first ask with a model that has no rows, then says each recorded event. It
asserts what V3's `S:OneRepo` asserts:

- the rows in the model's order;
- Finished, Finished, Finished, then Not finished, each mark before its name;
- "Reading 4 of 7 branches…" with the list `aria-busy`;
- "3 not read yet" just above the three rows that have no mark.

A second case draws `repos_model`'s recorded answer directly and gets the same view.

| Test | Red before | Green after |
|---|---|---|
| app half | The ticket's mutation was applied to `reposmodel::changed::changes`, so the first event upserts nothing (`last.is_some() && …`). The run failed with `the open sweep's rows are in the first event: … rows_upserted: []`. | reverted: green, twice |
| app half, the tick | A mutation made the timer alone start a run (`pending.timer_only()` became `false` in `sweeper.rs`). The run failed with `runs` at `Some(2)`, not `Some(1)`. | reverted: green |
| window half | The JSON's first event had its `rows_upserted` emptied. Then `folderRows()` stayed `[]` and the test failed. | restored: green |

## The contract

`the_window_fixture_matches_what_the_app_sends` reads the app's JSON field for field against V3's
typed fixture. The typed side is built with V3's own builders (`aFolder`, `aRepo`, `aWorkspace`,
`aModel`, `anEvent`). It has a row in every folder state core serializes (`EVERY_STATE`, the
states core's `reposModel.rows.json` holds, Finished · proposed · not chosen yet among them), a workspace
being read beside one read, and an event with every row upserted and one gone.

The check is `unlike()` in `app/src/reposModelShape.testkit.ts`:

- The same field names are required in both directions, with the same JSON type.
- Each item of a list is read against the typed item it is least unlike.
- A sent value the typed side cannot be read against is named as not covered: a list the typed
  side leaves empty, an object where it has `null`, and a `kind` it never shows.
- Only what the app sent is read. A list it sent empty (in the tracer, `rows_gone`, `acts`,
  `disks` and `notices`) says nothing about its items' fields. `bindings.ts` types those, and
  `reposModel.bindings.test.ts` holds the rows against core's snapshot.

| Test | Red before | Green after |
|---|---|---|
| `the_window_fixture_matches_what_the_app_sends` | The ticket's mutation dropped `generation` from the typed fixture (`aModel` and `anEvent`). The test failed with `model.generation: sent, not in the typed fixture` and `events[0].generation: …`. | restored: green |
| same, after review | `held`'s `of.by` was renamed `who` in the JSON. The test failed, naming the row's `state`. | restored: green |
| same, after #8639's review | With the typed side's own Finished · proposed · not chosen yet taken out, the test failed on `on-base`'s and `squashed`'s `state`. | that state added to core's `every_folder_state()` (so `reposModel.rows.json` and the 168-folder `model.json`, now on an 18-state cycle) and to `EVERY_STATE`: green |
| `a_field_the_app_sends_and_the_fixture_lacks_is_named` | This is the check's own positive control, and it runs on every build. | green |

The same check runs on the live answer when `REPOS_LIVE_JSON` names a saved file. In that case
`the_live_answer_matches_the_typed_fixture` runs; otherwise it is skipped.

## R-565, the tracer's gate

Each of these was green on main at `9720d85e52`, in the `ci` and `stories` runs above:

- V1.2's `prune_dry_run_prints_from_swept` (`crates/purlis-core/tests/it/sweep/`)
- V2.1's `the_schedule_answers_each_trigger_on_a_virtual_clock` (same folder)
- V2.5's `an_on_base_folder_arrives_as_finished_proposed` (`app/src-tauri/src/reposevents/tests.rs`)
- V3's `OneRepo`, `Empty` and `NoFolders` stories (`app/src/ReposView.stories.tsx`), in Chromium
  and WebKit

## R-001, W1, W2 and A1

| Row | Test | Bound | Recorded |
|---|---|---|---|
| W1: the view drawn per event | `the_repos_view_draws_and_listens_the_same_at_10_and_168_folders` | 1 at 10 and at 168 folders | 1 |
| W1: rows drawn per upserted row | same | 1 | 1 |
| W2: listeners for `repos-model-changed` | same | 1 | 1 |
| W2: listens asked | same | 1 | 1 |
| W2: `repos_model` asks at mount | same | 1 | 1 |
| A1: `repos_model` processes started (ceiling 0) | `the_repos_reads_start_no_process` | 0 started, 1 door, cold and warm | 0 started, 1 door, cold and warm |

**L16 and L17: none before X1.** Their only producer is X1's `felt.bench.ts` phase, which runs the
real app, and the view is not mounted there yet. As a note in their place, here is the app test's
answer time for `repos_model` on the 168-folder fixture. It is the same run as R-279:
p50 0.52 ms, p99 0.62 ms.

## R-279, `repos_model`'s answer time

`repos_model_answers_within_l17_on_the_168_folder_fixture`
(`app/src-tauri/src/off_the_main_thread/tests/repos_model_times.rs`) is ignored in CI, because it
reads the real clock. It was run by hand on 2 December 2026, in a debug build on the operator's
Mac:

```text
repos_model, 168 folders, 1000 asks through the door: p50 517.5µs, p99 619.875µs, max 749.917µs
```

ADR 0086 (2026-11-27) sets 50 ms and 200 ms, so these are about a hundred times under the p50
bound and three hundred times under the p99 bound. V2.4's `the_repos_reads_start_no_process` is
the count test: zero processes per model read.

To run it again:

```bash
cargo test -p purlis-app --lib -- --ignored repos_model_answers_within_l17_on_the_168_folder_fixture --nocapture
```

## R-004 and R-633, the copy guards

`npx vitest run --project unit src/copy.test.ts src/copy.rust.test.ts` passes: 88 tests.

- **A planted "worktree" in a `Because` constant fails the build.** The plant changed
  `sweep::said::ANOTHER_WINDOW_SWEEPS` to "Another purlis window removes finished worktree folders
  for this project." Then `copy.rust.test.ts` failed in
  `says no retired term but the ones listed as debt or as the terminal's words (#602)`, naming
  `crates/purlis-core/src/sweep.rs: "Another purlis window removes finished worktree folders for this project."`.
  Reverted, it passes: 49 tests.
- **The window's guard reads phase 1's strings.** The plant changed `ReposView.tsx`'s "No repos in
  this workspace" to "No worktree repos…". Then `copy.test.ts` failed in
  `says no retired term but the ones listed as debt (#602)`, naming that string. Reverted, it
  passes: 39 tests.

A finding for whoever reads the guard: the planted word was not caught by the per-place test
`follows the copy guide's rules: the sweep's sentences…`. It was caught by the whole-repo
retired-term test. The per-place test checks `copyFaults` (stock phrases, capitals and the like).
Retired terms are one test over every place. That is fine, but a filtered run (`-t sweep`) shows
the plant as green.

## R-461, the render checklist

V3's pull request, [#8608](https://github.com/purlis/purlis/pull/8608), records its automated
stand-ins, all green in its stories run:

- `AtTwiceTheTextInThePanel` (260 px) and `AtTwiceTheTextInTheSidebar` (300 px), through
  `atTwiceTheText` and `expectReadableAtTwiceTheText`, in each theme;
- the keyboard plays in `OneRepo` (the rows) and `Empty` (it reaches **Add a repo…**);
- axe in every story (R-464).

Phase 1 makes no surface live, so no person check is owed here (D24.16). These items of design
UI.10 are owed at X1's pull request, as X1's merge gate, for this view:

- the real Panel at 260 px and the sidebar at 300 px: the frame bounds the list, and no dialog is
  covered;
- the light theme, the other themes and 200% text, with rows unbroken and no sideways scroll;
- VoiceOver: each row is heard as its name, then its mark's word ("Finished" or "Not finished"),
  and the "N not read yet" line is heard once;
- 150 or more rows open at once (scroll speed), and a workspace with three or more repos.

## R-486, `sweeper.lock`'s tier

`docs/plane-format.md` has the heading ``### `<data>/app-state/<clone key>/sweeper.lock` `` with
the line "**Tier:** Machine, device-bound, transient". V2.3's pull request added it. The guard
`every_store_the_plane_format_names_has_a_tier` passes.

## R-509, red then green, no sleeps, and controls

- **Each phase-1 pull request has its table.** All eight (#8343, #8355, #8395, #8397, #8416,
  #8540, #8597, #8608) have an `R-ID | Test | Red before | Green after` table, with 7 to 23 rows
  each.
- **T2's lint passes over phase 1's modules and tests, K1's included.**
  `no_effort_test_sleeps_or_reads_the_real_clock` passes. It reads `sweep`, `reposmodel`, and the
  app's `sweeper`, `reposmodel` and `reposevents`; K1's `reposevents/tests/tracer.rs` is under the
  last. K1's tests wait only on the `VirtualClock` and the emitter's condition variable.
- **Every zero count has its positive control in the same scope.** A1's zero processes is paired
  with one door. K1's "nothing sent after the tick" is paired with the one event of the open
  sweep, in the same run. R-561's grep, below, is run on a commit that does remove.

## R-561 and R-580, nothing removed, and in order

This grep was run over each phase-1 merge's added Rust lines, with tests and comment lines left
out:

```text
remove_dir_all|remove_file|fs::remove|drop_carried|worktree::remove|delete_branch|branch", "-D|"-D"|git_remove|trash::|::remove\(|Mode::Auto
```

It finds 0 lines in each of the eight merges. As the control, the same grep finds 10 lines in A1
(`31544a202b`, phase 2), which does delete branches. K1's app test also finds all seven folders on
disk after the open sweep and the tick.

The merges are in design §13's order: V1.1, V1.2, V2.1, V2.2, V2.3, V2.4, V2.5, V3 (the table at
the top). Each ticket's Blocked by is satisfied by the merges before it.

## The live run

These items need the person's real smart-ide plane (168 folders, 253 GB; R-569), which a sandboxed
chat cannot open. Nothing here fakes them.

**Holds: the dry run.** The script `workspaces/smart-ide/work/repos-view/k1-live.sh` is in the
plane, outside this repo. The person runs it read-only in their own terminal, and it removes
nothing. It builds `purlis` at `5bb41894f6` (the last main before V1.2) and at `origin/main`, each
into a new temp folder. It runs `purlis worktree prune --dry-run -w smart-ide` with each build and
diffs their sorted `Kept <folder>: <why>` lines, then prints the "Would remove …" line and the
counts of Kept lines, by why. It also counts the folders before and after both dry runs; no folder
gone is the dry run's own evidence that it removes nothing.

The person ran it on 2026-12-02, and its result is
[on the epic, #8127](https://github.com/purlis/purlis/issues/8127#issuecomment-7343374297):

| | Before V1.2 (`5bb41894f6`) | Main |
|---|---|---|
| `Kept` lines | 204 | 205: all 204 from before, word for word, and one more |
| Branches it would delete / keep | 31 / 60 | 30 / 61 |
| "Would remove … finished folders and keep …" | remove 0, keep 144 | remove 0, keep 144 |
| Folders before and after both dry runs | 149 | 149: none gone |

The one difference is meant (D9.1): main keeps a branch whose pull request (#5143) closed without
merging, whose commits have not reached its base, where the build before V1.2 would have deleted
it.

**Deferred: the folder count across a timer tick, and the live answer in the story.** Both need a
dev build of main holding smart-ide. Started beside the person's purlis, which runs every lane on
that plane, it risks the plane's locks and sockets. They are checked on the person's own app once
a dev release carries V3, or at X1 when the view mounts. The check is ready for then: save
`repos_model`'s answer from the dev console, and run

```bash
cd app && REPOS_LIVE_JSON=/path/to/repos_model.json npx vitest run src/ReposView.tracer.test.tsx
```

so `the_live_answer_matches_the_typed_fixture` reads it field for field against the typed
fixture. Then open the same JSON in `OneRepo`'s story in place of the typed fixture.

Until then, the tracer covers the tick in CI: a temp plane across the open sweep and one timer tick,
with every folder still on disk at the same path.
