// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { REPOS_MODEL_CHANGED, type ReposModel, type ReposModelChanged } from "./bindings";
import { countReactsCommits, renderedBy } from "./reactCommits.testkit";
import { ReposView } from "./ReposView";
import { FINISHED, PLANE, WORKSPACE, anEvent, smartIde } from "./ReposView.fixtures";

/**
 * **What the Repos view costs the window, the same at 10 and at 168 folders** (V3, #8135; R-001,
 * R-305's view part; ADR 0086 2026-11-27's rows W1 and W2): W1, what it draws for one event
 * that upserts one row (the view once, and one row); W2, the Tauri listeners it holds for
 * `repos-model-changed` (one) and the `repos_model` asks it makes at mount (one). Counts, not
 * timings, the same on every machine. K1 collects them.
 *
 * A count that goes up is a regression. One that goes down: lower it here, and say why.
 */

countReactsCommits();

afterEach(() => {
  cleanup();
  clearMocks();
});

/** A stand-in core that answers `model`, counts each command by name (a listen by its event's),
 *  and says events to the listeners it holds. */
function aCore(model: ReposModel) {
  const asked = new Map<string, number>();
  const listening = new Map<string, number[]>();
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    const name = cmd.startsWith("plugin:event|") ? `${cmd} ${String(given.event)}` : cmd;
    asked.set(name, (asked.get(name) ?? 0) + 1);
    if (cmd === "plugin:event|listen") {
      const { event, handler } = given as { event: string; handler: number };
      listening.set(event, [...(listening.get(event) ?? []), handler]);
      return handler;
    }
    if (cmd === "plugin:event|unlisten") {
      const { event, eventId } = given as { event: string; eventId: number };
      listening.set(
        event,
        (listening.get(event) ?? []).filter((one) => one !== eventId),
      );
      return null;
    }
    if (cmd === "repos_model") return model;
    return undefined;
  });
  return {
    asked: (name: string) => asked.get(name) ?? 0,
    listeners: (event: string) => listening.get(event)?.length ?? 0,
    say: (event: ReposModelChanged) =>
      act(() => {
        for (const handler of listening.get(REPOS_MODEL_CHANGED) ?? [])
          window.__TAURI_INTERNALS__.runCallback(handler, {
            event: REPOS_MODEL_CHANGED,
            id: 1,
            payload: event,
          });
      }),
  };
}

/** The view's W1 and W2 over `folders` folders, for one event that finishes the first row. */
async function costAt(folders: number) {
  const model = smartIde({ folders });
  const core = aCore(model);
  render(<ReposView plane={PLANE} workspace={WORKSPACE} />);
  const list = await screen.findByRole("grid", { name: "Branch folders" });
  await waitFor(() => expect(within(list).getAllByRole("img")).toHaveLength(folders));
  const first = model.workspaces[0].repos[0].folders[1];
  const finishedFirst = { ...first, state: FINISHED };
  const after: ReposModel = {
    ...model,
    workspaces: [
      {
        ...model.workspaces[0],
        repos: model.workspaces[0].repos.map((repo, i) =>
          i === 0
            ? {
                ...repo,
                folders: repo.folders.map((row) => (row.id === first.id ? finishedFirst : row)),
              }
            : repo,
        ),
      },
    ],
  };

  renderedBy.clear();
  await core.say(anEvent(1, after, { upserted: [finishedFirst] }));
  await waitFor(() =>
    expect(within(list).getAllByRole("img", { name: "Finished" })).toHaveLength(
      model.workspaces[0].repos
        .flatMap((repo) => repo.folders)
        .filter((row) => row.state.kind === "finished").length + 1,
    ),
  );
  const cost = {
    "W1 the view drawn per event": renderedBy.get("ReposOf") ?? 0,
    "W1 rows drawn per upserted row": renderedBy.get("ReposRow") ?? 0,
    "W2 listeners for repos-model-changed": core.listeners(REPOS_MODEL_CHANGED),
    "W2 listens asked for repos-model-changed": core.asked(
      `plugin:event|listen ${REPOS_MODEL_CHANGED}`,
    ),
    "W2 repos_model asks at mount": core.asked("repos_model"),
  };
  cleanup();
  return cost;
}

const RECORDED = {
  "W1 the view drawn per event": 1,
  "W1 rows drawn per upserted row": 1,
  "W2 listeners for repos-model-changed": 1,
  "W2 listens asked for repos-model-changed": 1,
  "W2 repos_model asks at mount": 1,
};

describe("the Repos view's W1 and W2 (R-001)", () => {
  it("the_repos_view_draws_and_listens_the_same_at_10_and_168_folders", async () => {
    const ten = await costAt(10);
    const all = await costAt(168);
    expect(ten).toEqual(RECORDED);
    expect(all).toEqual(RECORDED);
  });
});
