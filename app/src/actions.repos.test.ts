// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it, vi } from "vitest";
import {
  perform,
  REPOS_ACTS,
  REPOS_ACTS_NOT_YET,
  reposActDoes,
  type Doing,
  type Offer,
  type ReposActAt,
} from "./actions";
import type { FolderRow } from "./bindings";

/** A Doing whose every carrier is a spy, made on first use and kept by name. */
function spies(): { doing: Doing; carrier: (name: string) => ReturnType<typeof vi.fn> } {
  const made = new Map<string, ReturnType<typeof vi.fn>>();
  const carrier = (name: string) => {
    let spy = made.get(name);
    if (spy === undefined) {
      spy = vi.fn(async () => ({ ok: true as const }));
      made.set(name, spy);
    }
    return spy;
  };
  const doing = new Proxy({} as Doing, { get: (_, name) => carrier(String(name)) });
  return { doing, carrier };
}

/** A row of the Repos view's model, as the core sends it, with what a test names. */
function row(more: Partial<FolderRow> = {}): FolderRow {
  return {
    id: "alpha/api/fix-login",
    kind: "branch",
    repo: "api",
    piece: "fix-login",
    branch: "purlis/alpha/fix-login",
    path: "/plane/.worktrees/api/fix-login",
    title: null,
    state: { kind: "unfinished" },
    reasons: [],
    size: { kind: "not_measured" },
    untouched_since: null,
    owner: null,
    last_commit: { sha: SHOWN, subject: "Fix the login", at: "2026-12-01T00:00:00Z" },
    request: { number: 12, open: true },
    ahead: 2,
    behind: 0,
    changed: 1,
    settling: null,
    busy: null,
    words: {
      name: "fix login",
      short: null,
      second: null,
      trail: null,
      tip: [],
      act: null,
      clamp: 1,
    },
    working: null,
    stale: false,
    ...more,
  } as FolderRow;
}

/** The commit a row showed, the one Merge when checks pass is pinned to. */
const SHOWN = "1111111111111111111111111111111111111111";

const at = (more: Partial<FolderRow> = {}): ReposActAt => ({
  plane: "/plane",
  workspace: "alpha",
  repo: "api",
  row: row(more),
});

/** Presses the act `act` at `where` and answers the one carrier called, with its arguments. */
async function pressed(act: string, where: ReposActAt) {
  const { doing, carrier } = spies();
  const does = reposActDoes(act, where);
  if (does === undefined) throw new Error(`${act} is carried by nothing`);
  const offer: Offer = { id: act, title: act, available: true, reason: "", does };
  await perform(offer, doing);
  return carrier;
}

const cut = {
  workspace: "alpha",
  repo: "api",
  piece: "fix-login",
  branch: "purlis/alpha/fix-login",
};

describe("each_act_calls_its_carrier (R-300, design §7.1's act table)", () => {
  it("Merge on a branch folder calls mergeWorktree with its folder", async () => {
    const carrier = await pressed("mergeWorktree", at());
    expect(carrier("mergeWorktree")).toHaveBeenCalledWith(cut);
  });

  it("Merge on a task's folder calls the taskBranch merge with the task's id", async () => {
    const carrier = await pressed("mergeWorktree", at({ owner: { kind: "task", of: "01TASK" } }));
    expect(carrier("taskBranch")).toHaveBeenCalledWith("01TASK", "merge");
    expect(carrier("mergeWorktree")).not.toHaveBeenCalled();
  });

  it("Land the change… calls the change's landing for the row's branch", async () => {
    const carrier = await pressed("landChange", at());
    expect(carrier("landChange")).toHaveBeenCalledWith("alpha", "api", "purlis/alpha/fix-login");
  });

  it("Clone again calls cloneMissing with the repo", async () => {
    const carrier = await pressed("cloneAgain", { ...at(), row: undefined });
    expect(carrier("cloneMissing")).toHaveBeenCalledWith("alpha", ["api"]);
  });

  it("Resolve and Start a chat start a chat in the folder, with a reference to it typed", async () => {
    for (const act of ["resolve", "startChat"]) {
      const carrier = await pressed(act, at());
      expect(carrier("startChatHere"), act).toHaveBeenCalledWith({
        workspace: "alpha",
        repo: "api",
        piece: "fix-login",
        path: "",
      });
    }
  });

  it("See check calls openCheck with the row's request", async () => {
    const carrier = await pressed("openCheck", at());
    expect(carrier("openCheck")).toHaveBeenCalledWith("alpha", "api", 12);
  });

  it("Wire again calls wireAgain with the folder", async () => {
    const carrier = await pressed("wireAgain", at());
    expect(carrier("wireAgain")).toHaveBeenCalledWith(cut);
  });

  it("Pull N commits calls pullCommits with the repo's clone", async () => {
    const carrier = await pressed("pullCommits", { ...at(), row: undefined });
    expect(carrier("pullCommits")).toHaveBeenCalledWith("alpha", "api");
  });

  it("Push N commits calls pushCommits with the folder", async () => {
    const carrier = await pressed("pushCommits", at());
    expect(carrier("pushCommits")).toHaveBeenCalledWith(cut);
  });

  it("Merge when checks pass calls mergeWhenChecksPass with the row's branch and the commit it showed", async () => {
    const carrier = await pressed("mergeWhenChecksPass", at());
    expect(carrier("mergeWhenChecksPass")).toHaveBeenCalledWith(
      "alpha",
      "api",
      "purlis/alpha/fix-login",
      SHOWN,
    );
  });

  it("Add a repo… opens the workspace's repos settings, the existing offer", async () => {
    const carrier = await pressed("addRepo", { ...at(), row: undefined });
    expect(carrier("openWorkspaceSettings")).not.toHaveBeenCalled();
    // `openSettingsGroup` runs through the window's link into Settings, not a carrier of
    // Doing's, so the table's Does is what is pinned.
    expect(reposActDoes("addRepo", { ...at(), row: undefined })).toEqual({
      verb: "openSettingsGroup",
      group: "workspace.repos",
      plane: "/plane",
      workspace: "alpha",
    });
  });

  it("every act the core's rows offer is in the table: NeedsAct's verbs, one list", () => {
    // `reposmodel::NeedsAct::verb`, which the core's own test pins (words/tests.rs).
    for (const verb of [
      "resolve",
      "openCheck",
      "startChat",
      "wireAgain",
      "mergeWorktree",
      "landChange",
    ])
      expect(Object.keys(REPOS_ACTS)).toContain(verb);
  });

  it("an act whose command is not built yet is mapped and offered on no row", () => {
    for (const act of Object.keys(REPOS_ACTS_NOT_YET)) {
      expect(Object.keys(REPOS_ACTS)).not.toContain(act);
      expect(reposActDoes(act, at()), act).toBeUndefined();
    }
    expect(Object.keys(REPOS_ACTS_NOT_YET)).toEqual([
      "tryAgain",
      "finishRemoving",
      "restoreFolder",
      "forgetIt",
      "newFolder",
      "putItBack",
      "deleteIt",
      "reveal",
      "startAnyway",
      "remove",
      "putAway",
      "clearBuildOutputs",
      "markDone",
    ]);
  });

  it("an act a row cannot carry is offered nowhere: no request, no See check; no folder, no Push", () => {
    expect(reposActDoes("openCheck", at({ request: null }))).toBeUndefined();
    expect(reposActDoes("pushCommits", at({ piece: null }))).toBeUndefined();
    expect(reposActDoes("mergeWhenChecksPass", at({ branch: null }))).toBeUndefined();
    expect(reposActDoes("mergeWhenChecksPass", at({ last_commit: null }))).toBeUndefined();
    expect(reposActDoes("nonsense", at())).toBeUndefined();
  });
});
