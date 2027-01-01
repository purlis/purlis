// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **Every story file runs once in every cell, across a browser's shards** (#10491): what
// `node tools/story-baselines.mjs check` asks of the shards' reports, which
// `tools/story-failures.mjs`'s reporter writes. `app/.storybook/shards.ts` cuts the shards.
import { existsSync, readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { cellsOf } from "../app/.storybook/matrix.ts";
import { browsersAsked, shardOf, shardProblems } from "./story-failures.mjs";

/** Every cell of the matrix the stories run in, pictured or not. */
export function everyCell(app) {
  const themes = readFileSync(join(app, ".storybook", "built-in-themes.json"), "utf8");
  return cellsOf(JSON.parse(themes), []).map(({ name }) => name);
}

/** `reports` without those of a browser's shards cut into another number of parts than its latest
 *  `attempt` cut them into. */
function asLastCut(reports) {
  const attempt = ({ report }) => report?.attempt ?? 1;
  const last = new Map();
  for (const one of reports) {
    const { browser, of } = shardOf(one.name) ?? {};
    const kept = last.get(browser);
    if (!kept || attempt(one) > kept.attempt) last.set(browser, { attempt: attempt(one), of });
  }
  return reports.filter(({ name }) => {
    const { browser, of } = shardOf(name) ?? {};
    return last.get(browser)?.of === of;
  });
}

/**
 * **What the shards did not run exactly once** (#10491), a line each: every story file of
 * Storybook's `index`, in each of `cells`, is run by one shard of each of `browsers`. `reports`
 * are the shards', each `{ name, report }` with its file's name, whose `given` says what the shard
 * ran. A stale picture in a pair no shard ran passes here and fails in a later run that is cut
 * elsewhere, so a run that skipped one has checked nothing. Where a browser's shard wrote no
 * report, or one says nothing of what it ran, that is said in place of the pairs it leaves out.
 *
 * "Re-run all jobs" may cut a browser into another number of parts, and the run keeps the reports
 * of the attempt before, so a browser's reports are those cut as its latest attempt cut them.
 */
export function notRunOnce(index, cells, every, browsers) {
  const reports = asLastCut(every);
  const files = new Set(
    Object.values(index.entries)
      .filter((entry) => entry?.type === "story")
      .map((entry) => String(entry.importPath).replace(/^\.\//, "")),
  );
  const shards = reports.flatMap(({ name, report }) => {
    const shard = shardOf(name);
    return shard ? [{ ...shard, given: report?.given }] : [];
  });
  return browsers.flatMap((browser) => {
    const missing = shardProblems(
      reports.map(({ name }) => name),
      [browser],
    );
    if (missing.length > 0) return missing;
    const its = shards.filter((one) => one.browser === browser);
    const silent = its.filter(({ given }) => !Array.isArray(given));
    if (silent.length > 0)
      return silent.map(
        ({ shard, of }) => `${browser} ${shard} of ${of} does not say which story files it ran`,
      );
    // Each pair, with the shards that ran it.
    const ran = new Map([...files].flatMap((file) => cells.map((cell) => [`${file} in ${cell}`, []])));
    for (const { shard, given } of its)
      for (const { file, cell } of given) {
        const pair = `${file} in ${cell}`;
        ran.set(pair, [...(ran.get(pair) ?? []), shard]);
      }
    return [...ran].flatMap(([pair, by]) => {
      if (by.length === 1) return [];
      if (by.length === 0) return [`${browser}: ${pair} ran in no shard`];
      const at = by.sort((a, b) => a - b).join(" and ");
      return [`${browser}: ${pair} ran ${by.length} times, in shards ${at}`];
    });
  });
}

/** {@link notRunOnce} of the shards' reports among `paths`, each named by its shard, as
 *  `stories.yml` names them, for the browsers the run was asked for. None where no path is a
 *  shard's: a report by another name is not of a whole run. */
export function problemsOfRun(app, index, paths) {
  const reports = paths
    .filter((path) => shardOf(basename(path)) && existsSync(resolve(path)))
    .map((path) => ({
      name: basename(path),
      report: JSON.parse(readFileSync(resolve(path), "utf8")),
    }));
  if (reports.length === 0) return [];
  return notRunOnce(index, everyCell(app), reports, browsersAsked()).map(
    (line) => `${line}: every story file runs once in every cell (#10491)`,
  );
}
