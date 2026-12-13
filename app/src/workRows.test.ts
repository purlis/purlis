// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  KEPT,
  cappedSaid,
  changeOf,
  draftOf,
  editable,
  labelsTyped,
  chatSaid,
  chatShows,
  chatStatesSaid,
  emptySaid,
  groupCappedSaid,
  groupCountSaid,
  groupNoneSaid,
  groupReposSaid,
  groupRows,
  keySaid,
  milestoneSaid,
  repoSaid,
  rowsByKey,
  rowsShown,
  startable,
  unreadSaid,
  updatedSaid,
  visibilitySaid,
} from "./workRows";
import {
  CAPPED_WORK,
  MILESTONE_WORK,
  MAY_ALL,
  MAY_NOTHING,
  MAY_TRIAGE,
  NO_WORK,
  PAST_CAP_MILESTONE_WORK,
  PICKER_DETAIL,
  SOME_WORK,
  UNREAD_WORK,
  workChat,
  workRow,
} from "./workRows.fixtures";

describe("what the Work view says of its model (W6, #737)", () => {
  it("shows one state's rows, in the model's order", () => {
    expect(rowsShown(SOME_WORK, "open").map((row) => row.title)).toEqual([
      "Port the picker",
      "Fix the sign-in page",
      "Tabs keep their order",
    ]);
    expect(rowsShown(SOME_WORK, "closed").map((row) => row.title)).toEqual([
      "Drop the old setting",
    ]);
  });

  it("says 200 of N where the cap left items out, and nothing where it holds them all", () => {
    expect(cappedSaid(CAPPED_WORK, "open")).toBe("200 of 431");
    expect(cappedSaid(CAPPED_WORK, "closed")).toBe("200 of 250");
    expect(cappedSaid(SOME_WORK, "open")).toBeUndefined();
  });

  it("names a repo and an item as their people do", () => {
    expect(repoSaid("github:github.com/acme/api")).toBe("acme/api");
    expect(repoSaid("gitlab:gitlab.example.com/team/app")).toBe("team/app");
    expect(keySaid(workRow(12))).toBe("acme/api#12");
    const epic = workRow(5, {
      key: "gitlab:gitlab.example.com/team&5",
      repo: "gitlab:gitlab.example.com/team",
      kind: "epic",
    });
    expect(keySaid(epic)).toBe("team&5");
  });

  it("says unknown visibility as unknown, never as private or public", () => {
    expect(visibilitySaid(null)).toBe("visibility unknown");
    expect(visibilitySaid(null)).not.toMatch(/private|public/);
    expect(visibilitySaid("internal")).toBe("internal");
    expect(visibilitySaid("private")).toBe("private");
  });

  it("says a milestone with its due day, and the day an item last changed", () => {
    expect(milestoneSaid(SOME_WORK.rows[0])).toBe("1.0, due 2026-12-20");
    expect(milestoneSaid(workRow(1, { milestone: { title: "Later", due: null } }))).toBe("Later");
    expect(milestoneSaid(workRow(1))).toBe("");
    expect(updatedSaid("2026-12-03T09:30:00Z")).toBe("2026-12-03");
  });

  it("names a linked chat, and shows only one this app has open", () => {
    const [open] = SOME_WORK.rows[0].chats;
    const [gone] = SOME_WORK.rows[1].chats;
    expect(chatSaid(open)).toBe("Port the picker (port-the-picker)");
    expect(chatShows(open)).toBe(true);
    expect(chatSaid(gone)).toBe("a chat not open here");
    expect(chatShows(gone)).toBe(false);
  });

  it("says which repos the forge hasn't answered for yet", () => {
    expect(unreadSaid([])).toBeUndefined();
    expect(unreadSaid(["github:github.com/acme/api"])).toMatch(
      /^Not read from the forge yet: acme\/api\./,
    );
    expect(
      unreadSaid([
        "github:github.com/acme/api",
        "github:github.com/acme/web",
        "gitlab:x.example/t/a",
      ]),
    ).toMatch(/acme\/api, acme\/web and t\/a\./);
  });

  it("tells an unread tracker from an empty one", () => {
    expect(emptySaid(UNREAD_WORK).headline).toBe("Not read from the forge yet");
    expect(emptySaid(NO_WORK).headline).toBe("No issues in this workspace's repos");
  });
});

describe("Start a chat on this, and a linked chat's live state (W15, #739)", () => {
  it("is offered on an open issue, never on a closed one or an epic", () => {
    expect(startable(workRow(1))).toBe(true);
    expect(startable(workRow(2, { state: "closed" }))).toBe(false);
    expect(startable(workRow(3, { kind: "epic" }))).toBe(false);
  });

  it("says nothing of a chat in no live state", () => {
    expect(chatStatesSaid(workChat(1), "github")).toEqual([]);
  });

  it("says each state the model gives, needs you first", () => {
    const all = workChat(1, { running: true, needs_you: true, request: 31, ci_red: true });
    expect(chatStatesSaid(all, "github")).toEqual([
      { state: "needs-you", said: "Needs you" },
      { state: "running", said: "Running" },
      { state: "request", said: "PR #31 open" },
      { state: "ci-red", said: "CI failing" },
    ]);
  });

  it("names a request in its forge's words", () => {
    expect(chatStatesSaid(workChat(1, { request: 7 }), "gitlab")).toEqual([
      { state: "request", said: "MR !7 open" },
    ]);
  });
});

describe("the detail pane's change (W12, #738)", () => {
  const item = PICKER_DETAIL.item;
  const listed = PICKER_DETAIL.milestones;

  it("starts the edit from the item, its milestone chosen by its number", () => {
    expect(draftOf(item, listed)).toEqual({
      body: item.body,
      labels: "ui, picker",
      milestone: "3",
    });
    expect(draftOf({ ...item, milestone: null }, listed).milestone).toBe("");
    expect(draftOf({ ...item, milestone: "0.9" }, listed).milestone).toBe(KEPT);
  });

  it("reads typed labels trimmed, each once, none empty", () => {
    expect(labelsTyped(" ui , bug,, ui ,")).toEqual(["ui", "bug"]);
    expect(labelsTyped("")).toEqual([]);
  });

  it("sends nothing where nothing changed, and only what changed", () => {
    const draft = draftOf(item, listed);
    expect(changeOf(draft, item, listed, MAY_ALL)).toBeUndefined();
    expect(changeOf({ ...draft, labels: "ui,  picker " }, item, listed, MAY_ALL)).toBeUndefined();
    expect(changeOf({ ...draft, labels: "ui, bug" }, item, listed, MAY_ALL)).toEqual({
      body: null,
      labels: ["ui", "bug"],
      milestone: null,
    });
    expect(changeOf({ ...draft, milestone: "" }, item, listed, MAY_ALL)).toEqual({
      body: null,
      labels: null,
      milestone: { number: null },
    });
    expect(changeOf({ ...draft, milestone: "4", body: "x" }, item, listed, MAY_ALL)).toEqual({
      body: "x",
      labels: null,
      milestone: { number: 4 },
    });
  });

  it("never sends a field the person has no rights for", () => {
    const draft = { body: "x", labels: "bug", milestone: "4" };
    expect(changeOf(draft, item, listed, MAY_NOTHING)).toBeUndefined();
    expect(changeOf(draft, item, listed, MAY_TRIAGE)).toEqual({
      body: null,
      labels: ["bug"],
      milestone: { number: 4 },
    });
  });

  it("offers the pane's controls only where some right allows one", () => {
    expect(editable(MAY_NOTHING)).toBe(false);
    expect(editable(MAY_TRIAGE)).toBe(true);
  });
});

describe("a group with no row (W7, #737)", () => {
  const milestone = (key: string) => {
    const group = PAST_CAP_MILESTONE_WORK.groups.milestone.find((each) => each.key === key);
    if (group === undefined) throw new Error(`no group ${key}`);
    return group;
  };

  it("says none of its items is shown, not that it has none, where the cap left them all out", () => {
    const past = milestone("milestone:0.9");
    expect(past.rows).toEqual([]);
    expect(past.total).toBe(12);
    expect(groupNoneSaid(past)).toBe("None of its items is among the latest 200 shown");
  });

  it("says it has no item where it holds none", () => {
    const empty = { ...milestone("milestone:0.9"), closed: 0, total: 0, held: 0 };
    expect(groupNoneSaid(empty)).toBe("No items in 0.9");
  });

  it("says none of its items is shown where the forge counts items purlis holds none of", () => {
    const counted = { ...milestone("milestone:0.9"), closed: 380, total: 384 };
    expect(groupNoneSaid(counted)).toBe("None of its items is among the latest 200 shown");
  });
});

describe("a group's counts and repos (#9510)", () => {
  const milestone = (key: string) => {
    const group = MILESTONE_WORK.groups.milestone.find((each) => each.key === key);
    if (group === undefined) throw new Error(`no group ${key}`);
    return group;
  };

  it("says its count in words, for the badge's bare number", () => {
    expect(groupCountSaid(milestone("milestone:1.0"))).toBe("3 items");
    expect(groupCountSaid(milestone("milestone:1.1"))).toBe("1 item");
  });

  it("names the repos a milestone shared by title spans, and none for one repo", () => {
    expect(groupReposSaid(milestone("milestone:1.0"))).toBe("In acme/api and team/app");
    expect(groupReposSaid(milestone("milestone:1.1"))).toBeUndefined();
    expect(
      groupReposSaid({
        ...milestone("milestone:1.0"),
        repos: [
          "github:github.com/acme/api",
          "github:github.com/acme/web",
          "github:github.com/acme/app",
        ],
      }),
    ).toBe("In acme/api, acme/web and acme/app");
  });

  it("says the cap left rows out only of the items purlis holds, not of the forge's count", () => {
    const counted = { ...milestone("milestone:1.0"), closed: 40, total: 43 };
    expect(groupCappedSaid(counted)).toBeUndefined();
    expect(groupCappedSaid({ ...counted, held: 205 })).toBe("3 of 205");
  });

  it("reads each group's rows from one map of the model's rows", () => {
    const byKey = rowsByKey(MILESTONE_WORK);
    expect(byKey.size).toBe(MILESTONE_WORK.rows.length);
    expect(groupRows(byKey, milestone("milestone:1.0")).map((row) => row.title)).toEqual([
      "Ship the board",
      "Draw the progress",
      "Count every item",
    ]);
  });
});

describe("A linked chat's live state on GitLab, in GitLab's words (W17a, #740)", () => {
  it("says a chat on GitLab is running", () => {
    expect(chatStatesSaid(workChat(1, { running: true }), "gitlab")).toEqual([
      { state: "running", said: "Running" },
    ]);
  });

  it("says a chat on GitLab needs you", () => {
    expect(chatStatesSaid(workChat(1, { needs_you: true }), "gitlab")).toEqual([
      { state: "needs-you", said: "Needs you" },
    ]);
  });

  it("names its merge request by its iid, never a pull request", () => {
    expect(chatStatesSaid(workChat(1, { request: 11 }), "gitlab")).toEqual([
      { state: "request", said: "MR !11 open" },
    ]);
  });

  it("says its pipeline failed, never that CI is failing", () => {
    expect(chatStatesSaid(workChat(1, { request: 11, ci_red: true }), "gitlab")).toEqual([
      { state: "request", said: "MR !11 open" },
      { state: "ci-red", said: "Pipeline failed" },
    ]);
  });

  it("says a failed pipeline on a branch with no merge request open", () => {
    expect(chatStatesSaid(workChat(1, { ci_red: true }), "gitlab")).toEqual([
      { state: "ci-red", said: "Pipeline failed" },
    ]);
  });

  it("says every state, needs you first", () => {
    const all = workChat(1, { running: true, needs_you: true, request: 11, ci_red: true });
    expect(chatStatesSaid(all, "gitlab").map(({ said }) => said)).toEqual([
      "Needs you",
      "Running",
      "MR !11 open",
      "Pipeline failed",
    ]);
  });
});
