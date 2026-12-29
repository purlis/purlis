// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Which story files each shard runs** (#10491): the stories in the order of their file's path
 * and then their project's name, cut into `--shard`'s parts.
 *
 * A story file runs in every cell of the matrix, each a project of its own. Vitest's own
 * `shard()` sorts by a hash of the file's path alone, so a file's cells tie and stay in the order
 * the projects happened to be globbed in, which differs from one job to the next: where a cut
 * fell inside a file, two shards ran one cell and none ran another. With no ties, every job cuts
 * the same list in the same places. `tools/story-baselines.mjs check` holds a run to it.
 *
 * Any other test keeps Vitest's own order: `npm test -- --shard` is one project, with no ties.
 */
import { relative } from "node:path";
import { BaseSequencer, type TestSpecification } from "vitest/node";

const before = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export class StoriesSequencer extends BaseSequencer {
  override async shard(files: TestSpecification[]): Promise<TestSpecification[]> {
    if (!files.every(({ project }) => project.name.startsWith("stories ")))
      return super.shard(files);
    const { root, shard } = this.ctx.config;
    if (!shard) return files;
    const inOrder = files
      .map((spec) => ({ spec, path: relative(root, spec.moduleId), cell: spec.project.name }))
      .sort((a, b) => before(a.path, b.path) || before(a.cell, b.cell));
    // [DEBUG-10979] Only the loop, in three Chromium cells a shard, a different three in each.
    const loop = inOrder.filter(
      ({ path, cell }) => path.endsWith("FoldLoop.stories.tsx") && cell.includes("(chromium)"),
    );
    if (loop.length > 0)
      return [0, 1, 2].map((at) => loop[(shard.index - 1 + at * 4) % loop.length].spec);
    // Part `index` of `count`, from 1: each part ends where the next begins, whatever the rest.
    const cut = (part: number) => Math.floor((part * files.length) / shard.count);
    return inOrder.slice(cut(shard.index - 1), cut(shard.index)).map(({ spec }) => spec);
  }
}
