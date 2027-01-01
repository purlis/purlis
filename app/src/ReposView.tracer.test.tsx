// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import {
  REPOS_MODEL_CHANGED,
  type Reason,
  type ReasonKind,
  type ReposModel,
  type ReposModelChanged,
} from "./bindings";
import { ReposView } from "./ReposView";
import {
  aFolder,
  aModel,
  aRepo,
  aWorkspace,
  anEvent,
  PLANE as FIXTURE_PLANE,
  WORKSPACE as FIXTURE_WORKSPACE,
} from "./ReposView.fixtures";
import { EVERY_STATE } from "./reposModelStates.testkit";
import { unlike } from "./reposModelShape.testkit";

/**
 * **Phase 1's tracer, the window's half** (K1, #8136): what the app sent in its own half
 * (`reposevents/tests/tracer.rs`, which writes `ReposView.tracer.json`), drawn in the unmounted
 * `ReposView` over a mocked IPC, and checked field for field against V3's typed fixture.
 *
 * Its rows: `api`'s `held` (an open chat holds it), `on-base` and `squashed` (carried by a squash
 * merge), Finished; `web`'s `dirty`, Not finished; and three whose reading git never answered.
 */

type Sent = { model: ReposModel; events: ReposModelChanged[] };

const read = (name: string): Sent =>
  JSON.parse(readFileSync(join(process.cwd(), "src", name), "utf8")) as Sent;

const SENT = read("ReposView.tracer.json");

/** The workspace the app's half holds. */
const WORKSPACE = "alpha";

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The read rows in the model's order by the names core made (M1), then the three not read yet
 *  (V3's `S:OneRepo` order). */
const ORDER = ["Held", "On base", "Squashed", "Dirty", "Slow 1", "Slow 2", "Slow 3"];

const listIn = () => screen.getByRole("grid", { name: "Branch folders" });

/** Each row of the list that is a folder (not the "N not read yet" line), in order. */
const folderRows = (): HTMLElement[] =>
  within(listIn())
    .getAllByRole("row")
    .filter((row) => row.querySelector('[data-part="label"]') !== null);

const nameOf = (row: HTMLElement) => row.querySelector('[data-part="label"]')?.textContent;

/** **What V3's stories assert on the typed fixture**, asserted on what the app sent. */
async function the_view_draws_what_the_app_sent() {
  await waitFor(() => expect(folderRows().map(nameOf)).toEqual(ORDER));
  const rows = folderRows();
  // Each read row is its mark, then its name.
  const marks = rows
    .slice(0, 4)
    .map((row) => within(row).getByRole("img").getAttribute("aria-label"));
  expect(marks).toEqual(["Finished", "Finished", "Finished", "Not finished"]);
  expect(rows[3]).toHaveAccessibleName("Dirty");
  expect(rows[3]).toHaveAccessibleDescription("Not finished");
  // The reading line, and the list busy while three are not read.
  expect(screen.getByTestId("repos-reading")).toHaveTextContent(/^Reading 4 of 7 branches…$/);
  expect(listIn()).toHaveAttribute("aria-busy", "true");
  // The three not read are last, under their line, with no mark.
  const all = within(listIn()).getAllByRole("row");
  const line = within(listIn()).getByText("3 not read yet");
  expect(all.findIndex((row) => row.contains(line))).toBe(all.indexOf(rows[4]) - 1);
  for (const row of rows.slice(4)) expect(within(row).queryAllByRole("img")).toEqual([]);
}

describe("the tracer runs end to end (K1, design §13)", () => {
  it("the_tracer_runs_end_to_end_from_a_held_project_to_the_repos_view", async () => {
    // The view asks before the open sweep's event: the model the app held then, with no rows.
    const [first] = SENT.events;
    const before: ReposModel = { ...first.head, workspaces: [], generation: 0 };
    let asks = 0;
    mockIPC(
      (cmd) => {
        if (cmd !== "repos_model") return undefined;
        asks += 1;
        return before;
      },
      { shouldMockEvents: true },
    );
    render(<ReposView plane={first.plane} workspace={WORKSPACE} />);
    await waitFor(() => expect(asks).toBe(1));
    await waitFor(() => expect(screen.getByText("No repos in this workspace")).toBeTruthy());

    for (const event of SENT.events) await act(() => emit(REPOS_MODEL_CHANGED, event));
    await the_view_draws_what_the_app_sent();
    expect(asks).toBe(1);
  });

  it("repos_models_answer_after_the_timer_tick_draws_the_same", async () => {
    mockIPC((cmd) => (cmd === "repos_model" ? SENT.model : undefined), {
      shouldMockEvents: true,
    });
    render(<ReposView plane={SENT.events[0].plane} workspace={WORKSPACE} />);
    await the_view_draws_what_the_app_sent();
  });
});

describe("a row's name is core's alone (#9089)", () => {
  it("draws no title, branch or folder name of its own when core's name is empty", async () => {
    const row = aFolder("api", "feature", EVERY_STATE[0], { title: "A title" });
    const model = aModel([
      aWorkspace([
        aRepo("api", [
          { ...row, words: { ...row.words, name: "Core's words" } },
          {
            ...aFolder("api", "other", EVERY_STATE[0], { title: "Another" }),
            words: { ...row.words, name: "" },
          },
        ]),
      ]),
    ]);
    mockIPC((cmd) => (cmd === "repos_model" ? model : undefined), { shouldMockEvents: true });
    render(<ReposView plane={FIXTURE_PLANE} workspace={FIXTURE_WORKSPACE} />);

    await waitFor(() => expect(folderRows().map(nameOf)).toEqual(["Core's words", ""]));
  });
});

/**
 * **V3's typed fixture, holding every shape the app may send**: built with its own builders, a
 * row of each folder state core serializes and of the tracer's, one measured, and a workspace
 * being read beside one read, a proposal, and an event that upserts every row and names one gone.
 */
function typed(): { model: ReposModel; event: ReposModelChanged } {
  const rows = EVERY_STATE.map((state, n) => ({
    ...aFolder("api", `b${n}`, state, {
      title: n === 0 ? "A title" : null,
      bytes: n === 1 ? 1 : null,
    }),
    // A reason of every kind on each row (F2.1), one with its act: each row the app sends is
    // read against the typed row it is least unlike, whatever its state.
    reasons: EVERY_REASON,
    // The commit its listing read (#8995): a row on no branch is sent none.
    last_commit: { sha: "9f31e19d", subject: "Retry once", at: "2026-11-28T18:00:00Z" },
  }));
  const model: ReposModel = {
    ...aModel([
      aWorkspace([aRepo("api", rows)], { kind: "reading", done: 4, of: 7 }),
      aWorkspace([aRepo("web", [])], undefined, "beta"),
    ]),
    // What purlis proposes, and why (F2.2, R-190).
    proposal: {
      because: { kind: "not_chosen_yet" },
      folders: 2,
      bytes: 1,
      workspaces: 1,
      branches_left_behind: 0,
      still_checking: 0,
    },
  };
  return { model, event: anEvent(1, model, { upserted: rows, gone: [rows[0].id] }) };
}

/** A kind of reason a row may have: `list_changed` is an act's refusal, never a row's. */
type RowReason = Extract<ReasonKind, string>;

/** Every kind of reason, the record making the compiler hold the list to `ReasonKind`. */
const REASON_KINDS: Record<RowReason, true> = {
  uncommitted: true,
  ahead: true,
  ahead_unasked: true,
  closed_not_on_origin: true,
  ignored: true,
  own_state: true,
  linked_into: true,
  unread: true,
  task_running: true,
  open_request: true,
  held: true,
  held_not_known: true,
  locked: true,
  mount: true,
  other_disk: true,
  git_busy: true,
  gone: true,
  not_worked_in: true,
  young: true,
  restored: true,
  proposed: true,
  set_aside: true,
  failed: true,
  no_commit: true,
  cannot_restore: true,
};

const EVERY_REASON: Reason[] = (Object.keys(REASON_KINDS) as RowReason[]).map((kind) => ({
  kind,
  in_window: "Said.",
  next_step: kind === "failed" ? null : "Do this.",
  act: kind === "failed" ? { kind: "try_again" } : null,
}));

/** Where each of `sent`'s fields is unlike the typed fixture's. */
function unlikeTyped(sent: Sent): string[] {
  const { model, event } = typed();
  return [
    ...unlike(model, sent.model, "model"),
    ...sent.events.flatMap((one, n) => unlike(event, one, `events[${n}]`)),
  ];
}

describe("the window's fixture is what the app sends (K1, the contract)", () => {
  it("the_window_fixture_matches_what_the_app_sends", () => {
    expect(SENT.events.length).toBeGreaterThan(0);
    expect(unlikeTyped(SENT)).toEqual([]);
  });

  it("a_field_the_app_sends_and_the_fixture_lacks_is_named", () => {
    // The check's positive control: a field taken out of the typed side is seen.
    const lacking: Partial<ReposModel> = { ...typed().model };
    delete lacking.generation;
    expect(unlike(lacking, SENT.model, "model")).toEqual([
      "model.generation: sent, not in the typed fixture",
    ]);
  });

  // By hand (K1's live run): `repos_model`'s answer for smart-ide, saved from the dev console.
  //   REPOS_LIVE_JSON=/path/to/repos_model.json npx vitest run src/ReposView.tracer.test.tsx
  const live = process.env.REPOS_LIVE_JSON;
  it.runIf(live !== undefined)("the_live_answer_matches_the_typed_fixture", () => {
    const answer = JSON.parse(readFileSync(live ?? "", "utf8")) as ReposModel;
    expect(unlike(typed().model, answer, "live")).toEqual([]);
  });
});
