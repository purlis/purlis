// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { WorkChat, WorkItemDetail, WorkMay, WorkModel, WorkRow } from "./bindings";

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

/** A workspace of two repos: a few open items and one closed, with chats linked to two. */
export const SOME_WORK: WorkModel = {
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
};

/** 200 open rows of 431, and 200 closed of 250: the model's cap on each state. */
export const CAPPED_WORK: WorkModel = {
  rows: [
    ...Array.from({ length: 200 }, (_, at) => workRow(1000 - at)),
    ...Array.from({ length: 200 }, (_, at) => workRow(500 - at, { state: "closed" })),
  ],
  open_total: 431,
  closed_total: 250,
  unread: [],
};

/** A workspace whose only repo the forge has not answered for yet. */
export const UNREAD_WORK: WorkModel = {
  rows: [],
  open_total: 0,
  closed_total: 0,
  unread: [API],
};

/** A workspace whose repos the forge answered for, with no item in any. */
export const NO_WORK: WorkModel = { rows: [], open_total: 0, closed_total: 0, unread: [] };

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
export const LIVE_WORK: WorkModel = {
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
};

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
