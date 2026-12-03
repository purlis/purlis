// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { FolderState } from "./bindings";

/** A time `seconds` after the snapshot's epoch, as core's serde writes it. */
export const at = (seconds: number): string =>
  new Date((1_764_000_000 + seconds) * 1000).toISOString().replace(".000Z", "Z");

/** **Every folder state core serializes** (V2.2, #8131), each variant once: the states core's
 *  `reposModel.rows.json` snapshot holds, which K1's contract check reads the app's JSON against. */
export const EVERY_STATE: FolderState[] = [
  { kind: "not_read" },
  {
    kind: "needs_you",
    of: [
      { kind: "conflict", request: 8015 },
      { kind: "check_failed", request: 8016, check: "rust", at: at(0) },
      { kind: "behind_dirty", behind: 3, changed: 2 },
      { kind: "unwired", layer: "skills" },
      { kind: "merge_waiting", request: 8017 },
    ],
  },
  { kind: "working" },
  { kind: "unfinished" },
  { kind: "finished", of: { kind: "due" } },
  { kind: "finished", of: { kind: "proposed", of: { kind: "turned_off", of: { by: "local" } } } },
  { kind: "finished", of: { kind: "proposed", of: { kind: "setting_unsaved", of: "full" } } },
  { kind: "finished", of: { kind: "proposed", of: { kind: "not_chosen_yet" } } },
  { kind: "finished", of: { kind: "not_worked_in", of: { restored: true } } },
  { kind: "finished", of: { kind: "young", of: { until: at(86_400), restored: false } } },
  { kind: "finished", of: { kind: "held", of: { by: "Fix the merge queue" } } },
  { kind: "finished", of: { kind: "other_disk" } },
  { kind: "finished", of: { kind: "retrying", of: 2 } },
  { kind: "finished", of: { kind: "failed", of: { kind: "no_permission", of: "/x" } } },
  {
    kind: "finished",
    of: {
      kind: "set_aside",
      of: { why: { kind: "could_not_finish", of: { kind: "disk_full" } }, path: "/trash/01J" },
    },
  },
  { kind: "removing", of: { by_you: true } },
  { kind: "dormant", of: { has_folder: false } },
  { kind: "gone" },
];
