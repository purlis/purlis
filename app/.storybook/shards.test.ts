// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import type { TestSpecification, Vitest } from "vitest/node";
import { StoriesSequencer } from "./shards";

const ROOT = "/repo/app";

const spec = (file: string, project: string) =>
  ({ moduleId: `${ROOT}/${file}`, project: { name: project } }) as TestSpecification;

/** What part `index` of `count` runs of `files`, each as `<file> <project>`. */
async function part(files: TestSpecification[], index: number, count: number) {
  const ctx = { config: { root: ROOT, shard: { index, count } } } as Vitest;
  const ran = await new StoriesSequencer(ctx).shard(files);
  return ran.map((one) => `${one.moduleId.slice(ROOT.length + 1)} ${one.project.name}`);
}

const CELLS = ["dark", "dark_compact", "light", "light_compact", "contrast"];
const STORIES = ["src/B.stories.tsx", "src/a/C.stories.tsx", "src/A.stories.tsx"].flatMap((file) =>
  CELLS.map((cell) => spec(file, `stories ${cell} (webkit)`)),
);

describe("the stories' shards (#10491)", () => {
  it("run every file and cell once, though each job is handed them in another order", async () => {
    const count = 4;
    // Each job globs its projects in an order of its own.
    const rotated = (by: number) => [...STORIES.slice(by), ...STORIES.slice(0, by)];
    const ran = [
      ...(await part(rotated(0), 1, count)),
      ...(await part(rotated(4), 2, count)),
      ...(await part(rotated(7).reverse(), 3, count)),
      ...(await part(rotated(11), 4, count)),
    ];
    expect(ran).toHaveLength(15);
    expect(new Set(ran).size).toBe(15);
  });

  it("are cut in the order of the file's path, then the project's name", async () => {
    expect(await part([...STORIES].reverse(), 1, 5)).toEqual([
      "src/A.stories.tsx stories contrast (webkit)",
      "src/A.stories.tsx stories dark (webkit)",
      "src/A.stories.tsx stories dark_compact (webkit)",
    ]);
  });

  it("leave the unit tests in Vitest's own shards", async () => {
    const units = ["src/a.test.ts", "src/b.test.ts", "src/c.test.ts"].map((f) => spec(f, "unit"));
    // By the hash of the path, `b` before `a` and `c`.
    const whole = [...(await part(units, 1, 2)), ...(await part(units, 2, 2))];
    expect([...whole].sort()).toEqual(
      units.map((u) => `${u.moduleId.slice(ROOT.length + 1)} unit`),
    );
    expect(whole).not.toEqual([...whole].sort());
  });
});
