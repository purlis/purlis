// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { WorkChat, WorkGroup, WorkItemDetail, WorkMay, WorkModel, WorkRow } from "./bindings";

/**
 * **Stand-in Work models** (W6, #737), as `work_model` answers them, for the Work view's stories
 * and tests: made-up repos on made-up hosts, and no person's name or address.
 */

const API = "github:github.com/acme/api";
const APP = "gitlab:gitlab.example.com/team/app";

/** Every control of the detail pane offered: the person may push to the repo (W12). */
export const MAY_ALL: WorkMay = { body: true, labels: true, milestone: true };

/** No control offered: the person has neither push nor triage rights on the repo (W12). */
export const MAY_NOTHING: WorkMay = { body: false, labels: false, milestone: false };

/** Triage rights alone, on GitHub: labels and milestone, not the description (W12). */
export const MAY_TRIAGE: WorkMay = { body: false, labels: true, milestone: true };

/** One row of `acme/api`, as the model draws it; `over` changes any field. */
export function workRow(number: number, over: Partial<WorkRow> = {}): WorkRow {
  return {
    key: `${API}#${number}`,
    title: `Item ${number}`,
    state: "open",
    kind: "issue",
    forge: "github",
    repo: API,
    visibility: "public",
    labels: [],
    milestone: null,
    assignees: [],
    updated_at: "2026-12-01T10:00:00Z",
    url: `https://github.com/acme/api/issues/${number}`,
    linked: false,
    chats: [],
    may: MAY_ALL,
    ...over,
  };
}

/** A chat linked to an item, open in this app as session `session` and in no live state yet;
 *  `over` changes any field. */
export function workChat(session: number, over: Partial<WorkChat> = {}): WorkChat {
  return {
    id: `01KCHAT${session}`,
    name: `Chat ${session}`,
    branch: `${session}-work`,
    open: true,
    session,
    running: false,
    needs_you: false,
    request: null,
    ci_red: false,
    ...over,
  };
}

/**
 * **A stand-in model's groups** (W7), as `board.rs` would answer them for `model`'s rows: the
 * board's Open and Closed (counted by the model's totals), and a group per milestone, those with
 * open items first, each the soonest due first, then no milestone; a milestone counts its rows and
 * names their repos. A stand-in for stories and tests only: the window draws the
 * core's groups and never works them out itself.
 */
export function withGroups(model: Omit<WorkModel, "groups">): WorkModel {
  const of = (key: string, title: string, due: string | null, rows: WorkRow[], total: number) =>
    ({
      key,
      title,
      due,
      closed: rows.filter((row) => row.state === "closed").length,
      total,
      held: total,
      repos: [] as string[],
      rows: rows.map((row) => row.key),
    }) satisfies WorkGroup;
  const open = model.rows.filter((row) => row.state === "open");
  const closed = model.rows.filter((row) => row.state === "closed");
  const milestones = new Map<string, { due: string | null; rows: WorkRow[] }>();
  for (const row of model.rows) {
    const title = row.milestone?.title ?? "";
    const group = milestones.get(title) ?? { due: row.milestone?.due ?? null, rows: [] };
    group.rows.push(row);
    milestones.set(title, group);
  }
  const rank = ([title, { due, rows }]: [string, { due: string | null; rows: WorkRow[] }]) => {
    const finished = rows.every((row) => row.state === "closed") ? 2 : 0;
    return [title === "" ? 4 : finished + (due === null ? 1 : 0), due ?? "", title].join("\u0000");
  };
  return {
    ...model,
    groups: {
      state: [
        { ...of("open", "Open", null, open, model.open_total), closed: 0 },
        { ...of("closed", "Closed", null, closed, model.closed_total), closed: model.closed_total },
      ],
      milestone: [...milestones]
        .sort((a, b) => (rank(a) < rank(b) ? -1 : 1))
        .map(([title, { due, rows }]) =>
          title === ""
            ? of("none", "No milestone", null, rows, rows.length)
            : {
                ...of("milestone:" + title, title, due, rows, rows.length),
                repos: [...new Set(rows.map((row) => row.repo))].sort(),
              },
        ),
    },
  };
}

/** A workspace of two repos: a few open items and one closed, with chats linked to two. */
export const SOME_WORK: WorkModel = withGroups({
  rows: [
    workRow(12, {
      title: "Port the picker",
      labels: ["ui", "picker"],
      milestone: { title: "1.0", due: "2026-12-20" },
      assignees: ["dev-one"],
      updated_at: "2026-12-03T09:30:00Z",
      linked: true,
      chats: [
        workChat(4, { id: "01KCHATPICKER", name: "Port the picker", branch: "port-the-picker" }),
      ],
    }),
    {
      ...workRow(3, {
        key: `${APP}#3`,
        repo: APP,
        forge: "gitlab",
        title: "Fix the sign-in page",
        visibility: "internal",
        labels: ["bug"],
        updated_at: "2026-12-02T15:00:00Z",
        url: "https://gitlab.example.com/team/app/-/issues/3",
        chats: [
          workChat(0, { id: "01KCHATGONE", name: null, branch: null, open: false, session: null }),
        ],
      }),
    },
    workRow(14, { title: "Tabs keep their order", visibility: null }),
    workRow(9, {
      title: "Drop the old setting",
      state: "closed",
      visibility: "private",
      updated_at: "2026-11-20T08:00:00Z",
    }),
  ],
  open_total: 3,
  closed_total: 1,
  unread: [],
});

/** 200 open rows of 431, and 200 closed of 250: the model's cap on each state. */
export const CAPPED_WORK: WorkModel = withGroups({
  rows: [
    ...Array.from({ length: 200 }, (_, at) => workRow(1000 - at)),
    ...Array.from({ length: 200 }, (_, at) => workRow(500 - at, { state: "closed" })),
  ],
  open_total: 431,
  closed_total: 250,
  unread: [],
});

/** A workspace whose only repo the forge has not answered for yet. */
export const UNREAD_WORK: WorkModel = withGroups({
  rows: [],
  open_total: 0,
  closed_total: 0,
  unread: [API],
});

/** A workspace whose repos the forge answered for, with no item in any. */
export const NO_WORK: WorkModel = withGroups({
  rows: [],
  open_total: 0,
  closed_total: 0,
  unread: [],
});

/**
 * **A workspace whose items are in milestones** (W7): `1.0`, due first, two of its three items
 * closed, one of them in the GitLab project, so the title spans both repos (#9510); `1.1` with no
 * due day, one open; and two items in no milestone.
 */
export const MILESTONE_WORK: WorkModel = withGroups({
  rows: [
    workRow(31, {
      title: "Ship the board",
      milestone: { title: "1.0", due: "2026-12-31" },
      updated_at: "2026-12-04T10:00:00Z",
    }),
    workRow(32, { title: "Say the due day", milestone: { title: "1.1", due: null } }),
    workRow(33, { title: "Sort by number", updated_at: "2026-11-28T10:00:00Z" }),
    workRow(34, {
      title: "Draw the progress",
      state: "closed",
      milestone: { title: "1.0", due: "2026-12-31" },
      updated_at: "2026-12-02T10:00:00Z",
    }),
    workRow(35, {
      key: `${APP}#35`,
      repo: APP,
      forge: "gitlab",
      url: "https://gitlab.example.com/team/app/-/issues/35",
      title: "Count every item",
      state: "closed",
      milestone: { title: "1.0", due: "2026-12-31" },
      updated_at: "2026-11-30T10:00:00Z",
    }),
    workRow(36, {
      title: "Drop the old list",
      state: "closed",
      updated_at: "2026-11-25T10:00:00Z",
    }),
  ],
  open_total: 3,
  closed_total: 3,
  unread: [],
});

/**
 * **A milestone none of whose items is among the rows** (W7): {@link MILESTONE_WORK} with `0.9`,
 * all twelve of its items closed and older than the latest 200 the model keeps, so its group has
 * a count and full progress but no row.
 */
export const PAST_CAP_MILESTONE_WORK: WorkModel = {
  ...MILESTONE_WORK,
  closed_total: MILESTONE_WORK.closed_total + 12,
  groups: {
    ...MILESTONE_WORK.groups,
    milestone: [
      // The model's order: those with open items first, then the finished 0.9, no milestone last.
      ...MILESTONE_WORK.groups.milestone.filter((group) => group.key !== "none"),
      {
        key: "milestone:0.9",
        title: "0.9",
        due: null,
        closed: 12,
        total: 12,
        held: 12,
        repos: ["github:github.com/acme/api"],
        rows: [],
      },
      ...MILESTONE_WORK.groups.milestone.filter((group) => group.key === "none"),
    ],
  },
};

/** One issue of GitLab's `team/app`, as the model draws it; `over` changes any field. */
function gitlabRow(number: number, over: Partial<WorkRow> = {}): WorkRow {
  return workRow(number, {
    key: `${APP}#${number}`,
    repo: APP,
    forge: "gitlab",
    visibility: "private",
    url: `https://gitlab.example.com/team/app/-/issues/${number}`,
    ...over,
  });
}

/**
 * **Each state a linked chat's card shows** (W15, #739), one row each: running, needs you, a pull
 * request open and CI failing on it on GitHub; and on GitLab (W17a, #740) the same in GitLab's
 * words: running, needs you, a merge request open and its pipeline failed.
 */
export const LIVE_WORK: WorkModel = withGroups({
  rows: [
    workRow(21, {
      title: "Speed up the search",
      chats: [workChat(21, { name: "Runs", branch: "21-running", running: true })],
    }),
    workRow(22, {
      title: "Choose a default theme",
      chats: [workChat(22, { name: "Asks", branch: "22-needs-you", needs_you: true })],
    }),
    workRow(23, {
      title: "Add the export button",
      chats: [workChat(23, { name: "Opened", branch: "23-pull-request-open", request: 41 })],
    }),
    workRow(24, {
      title: "Fix the flaky upload",
      chats: [workChat(24, { name: "Red", branch: "24-ci-failing", request: 42, ci_red: true })],
    }),
    gitlabRow(5, {
      title: "Rename the settings page",
      chats: [workChat(25, { name: "Merges", branch: "5-merge-request-open", request: 7 })],
    }),
    gitlabRow(6, {
      title: "Trim the release notes",
      chats: [workChat(26, { name: "Writes", branch: "6-running", running: true })],
    }),
    gitlabRow(8, {
      title: "Pick the icon set",
      chats: [workChat(28, { name: "Waits", branch: "8-needs-you", needs_you: true })],
    }),
    gitlabRow(9, {
      title: "Mend the nightly build",
      chats: [
        workChat(29, {
          name: "Broken",
          branch: "9-pipeline-failed",
          request: 11,
          ci_red: true,
        }),
      ],
    }),
  ],
  open_total: 8,
  closed_total: 0,
  unread: [],
});

/**
 * **Issue 12 of `acme/api` as the pane reads it** (W12, #738): its description in Markdown, its
 * labels and milestone, and the repo's open milestones to move it between.
 */
export const PICKER_DETAIL: WorkItemDetail = {
  item: {
    title: "Port the picker",
    body: "The picker still draws its own list.\n\n- Keys stay as they are\n- **Search** keeps its place",
    labels: ["ui", "picker"],
    milestone: "1.0",
    assignees: ["dev-one"],
    url: "https://github.com/acme/api/issues/12",
  },
  milestones: [
    { number: 3, title: "1.0" },
    { number: 4, title: "1.1" },
  ],
  milestones_trouble: null,
};
