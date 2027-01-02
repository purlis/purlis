// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { PolicyLog, PolicyState } from "./bindings";

/**
 * **What a test or a story starts the project's policy from** (Q308a, instruction 45): a project
 * that names no template, so runs `watch`, the shipped default, with nothing set apart, nothing
 * waiting and its acceptance sealed.
 */
export const WATCH: PolicyState = {
  waiting: [],
  refused: [],
  merge_lineage_refused: null,
  merge_lineage: "off",
  merges_accepted: false,
  lineage_allowed: true,
  lineage_locked: false,
  merges_queued: 0,
  not_in_force: [],
  unsealed: false,
  key_foreign: false,
  new_key: false,
  nevers_new_key: false,
  nevers_to_keep: null,
  nevers_unshowable: false,
  nevers_unvouched: false,
  nevers_to_seal: null,
  digest: "d1",
  template: "watch",
  template_default: true,
  overrides: [],
  locked: [],
};

/** Two lines of the enforcement log as the app writes them: a known rule each, and a host:port. */
export const TWO_LINES: PolicyLog = {
  count: 2,
  dropped: 0,
  lines: [
    {
      at: "2026-11-17T11:00:00Z",
      rule: "A3",
      family: "guards.git",
      session: 12,
      host: null,
      carried: null,
      given: null,
      freed: null,
    },
    {
      at: "2026-11-17T10:00:00Z",
      rule: "host-ask",
      family: "asks",
      session: null,
      host: "example.com:443",
      carried: null,
      given: null,
      freed: null,
    },
  ],
};

/** What became of a carried merge (#10662), one row each, the last not known yet. */
export const ENDED_MERGES: PolicyLog = {
  count: 5,
  dropped: 0,
  lines: [
    { is: "merged" as const },
    { is: "queued" as const },
    { is: "refused" as const, reason: "Head branch was modified" },
    { is: "no-answer" as const },
    null,
  ].map((ending) => ({
    at: "2026-12-29T11:00:00Z",
    rule: "merge-hold",
    family: "guards.merge",
    session: 12,
    host: "github.com/acme/app",
    carried: {
      repo: "acme/app",
      request: 7,
      head: "1234567890ab",
      vouched: true,
      voucher: 9,
      ending,
    },
    given: null,
    freed: null,
  })),
};

/** A log of merges carried without the person (#10657): on a chat's vouch, on one by a chat that
 *  has closed since, and on none. */
export const CARRIED_MERGES: PolicyLog = {
  count: 3,
  dropped: 0,
  lines: [
    { vouched: true, voucher: 9 },
    { vouched: true, voucher: null },
    { vouched: false, voucher: null },
  ].map((vouch) => ({
    at: "2026-12-29T11:00:00Z",
    rule: "merge-hold",
    family: "guards.merge",
    session: 12,
    host: "github.com/acme/app",
    carried: { repo: "acme/app", request: 7, head: "1234567890ab", ending: null, ...vouch },
    given: null,
    freed: null,
  })),
};

const GIVEN: PolicyLog["lines"][number] = {
  at: "2027-01-02T11:00:00Z",
  rule: "branch-give",
  family: "guards.merge",
  session: 12,
  host: "github.com/acme/app",
  carried: null,
  given: {
    branch: "add-the-parser",
    giver: "steward",
    owner: "add the parser",
    receiver: "finish the parser",
    tip: "1234567890ab",
    given: true,
  },
  freed: null,
};

/** Branches given (#10674): one that was, one that was not, and one whose end is not known yet. */
export const GIVEN_BRANCHES: PolicyLog = {
  count: 3,
  dropped: 0,
  lines: [true, false, null].map((given) => ({
    ...GIVEN,
    given: GIVEN.given && { ...GIVEN.given, given },
  })),
};
