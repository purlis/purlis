// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** PROTOTYPE, throwaway, never merged. The states the design has to show, each by place. */
import {
  PARTS,
  blank,
  begin,
  fail,
  suggested,
  undoes,
  type Draft,
  type PartId,
  type Place,
  type Pool,
  type SectionId,
  type Undoes,
  type WorkKind,
} from "./model";

export const SCENES = {
  new: "1. A new draft, just started",
  named: "2. A draft purlis named",
  two: "3. Two drafts beside working pools",
  reopened: "4. Settings closed, to reopen",
  change: "5. Changing an earlier answer",
  working: "6. Work in progress",
  failed: "7. A failure",
  admin: "8. Waiting on an admin (cluster)",
  last: "9. The last step, before it is a pool",
  pool: "10. It became a pool",
  discard: "11. Discarding a draft",
  none: "12. Working pools, no draft",
} as const;
export type Scene = keyof typeof SCENES;

const ALL: PartId[] = PARTS.map((one) => one.id);
const EKS = { file: "~/.kube/config", context: "team-eks" };

/** A draft at `place`, as far along as `to`. */
function at(place: Place, to: "chosen" | "ready" | "made" | "signed"): Draft {
  const d: Draft = { ...blank(), place };
  if (place === "cluster") {
    Object.assign(d, EKS, { checked: EKS.context, onlyMe: to === "signed" });
    if (to !== "chosen") d.installed = { "team-eks": ALL };
    if (to !== "chosen")
      d.took = {
        check: 2100,
        "part:upstream": 19_000,
        "part:definitions": 3200,
        "part:key": 1100,
        "part:operator": 41_000,
      };
    if (to === "made" || to === "signed") d.madeThere = { "team-eks": "team" };
  } else if (place !== "here") {
    const machine = place === "remote" ? "build-box" : "studio";
    Object.assign(d, { machine, met: machine, trusted: to !== "chosen", onlyMe: to === "signed" });
  }
  if (to === "made" || to === "signed") d.made = true;
  if (to === "signed" && place !== "native") d.signed = ["claude-work"];
  return d;
}

const named = (d: Draft, taken: string[]): Draft => ({ ...d, suggest: suggested(d, taken) });
const running = (d: Draft, kind: WorkKind, ago: number): Draft => ({
  ...begin(d, kind, Date.now() - ago),
  work: { kind, since: Date.now() - ago, lasts: Number.POSITIVE_INFINITY },
});

const WORKING: Pool[] = [
  { name: "docker", from: { ...at("here", "signed"), named: "docker" } },
  { name: "gpu-box", from: { ...at("native", "signed"), machine: "gpu-box", named: "gpu-box" } },
];

export type Start = {
  pools: Pool[];
  drafts: Draft[];
  shown: string;
  closed?: boolean;
  discarding?: boolean;
  asked?: { at: SectionId; patch: Partial<Draft>; undoes: Undoes };
  opened?: SectionId;
};

export function startOf(scene: Scene, place: Place): Start {
  const pools = WORKING.map((one) => ({ ...one }));
  const taken = pools.map((one) => one.name);
  const only = (d: Draft, more: Partial<Start> = {}): Start => {
    const draft = named(d, taken);
    return { pools, drafts: [draft], shown: draft.id, ...more };
  };
  const main: WorkKind =
    place === "cluster" ? "part:operator" : place === "native" ? "add" : "runner";
  const midway = (): Draft => {
    const d = at(place, "ready");
    if (place === "cluster") d.installed = { "team-eks": ALL.slice(0, 3) };
    return d;
  };
  switch (scene) {
    case "none":
      return { pools, drafts: [], shown: "docker" };
    case "new":
      return only(blank());
    case "named":
      return only(at(place, "chosen"));
    case "two": {
      const first = named(running(midway(), main, 48_000), taken);
      const other = at(place === "cluster" ? "remote" : "cluster", "chosen");
      const second = named(other, [...taken, first.suggest ?? ""]);
      return { pools, drafts: [first, second], shown: second.id };
    }
    case "reopened":
      return only(running(midway(), main, 31_000), { closed: true });
    case "change": {
      const d = at(place, "made");
      const [section, patch]: [SectionId, Partial<Draft>] =
        place === "cluster"
          ? ["cluster", { file: "~/.kube/staging.yaml", context: "staging" }]
          : place === "here"
            ? ["runner", { runs: "builds" }]
            : ["machine", { machine: place === "remote" ? "linux-vm" : "build-box" }];
      return only(d, {
        asked: { at: section, patch, undoes: undoes(d, section) },
        opened: section,
      });
    }
    case "working":
      return only(running(midway(), main, 48_000));
    case "failed":
      return only(
        fail(
          running(
            place === "cluster" ? at("cluster", "ready") : midway(),
            place === "cluster" ? "claim" : main,
            9000,
          ),
        ),
      );
    case "admin":
      return only({
        ...blank(),
        place: "cluster",
        file: "~/.kube/staging.yaml",
        context: "staging",
        checked: "staging",
        admin: {},
      });
    case "last":
      return only(at(place, "signed"));
    case "pool": {
      const from = named(at(place, "signed"), taken);
      const name = from.suggest ?? "pool";
      return { pools: [...pools, { name, from, fresh: true }], drafts: [], shown: name };
    }
    case "discard":
      return only(at(place, "made"), { discarding: true });
  }
}
