// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { WorkModel, WorkRow } from "./bindings";

/**
 * **Stand-in Work models** (W6, #737), as `work_model` answers them, for the Work view's stories
 * and tests: made-up repos on made-up hosts, and no person's name or address.
 */

const API = "github:github.com/acme/api";
const APP = "gitlab:gitlab.example.com/team/app";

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
        {
          id: "01KCHATPICKER",
          name: "Port the picker",
          branch: "port-the-picker",
          open: true,
          session: 4,
        },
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
        chats: [{ id: "01KCHATGONE", name: null, branch: null, open: false, session: null }],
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
