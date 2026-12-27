// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { everyCell, notRunOnce, problemsOfRun } from "./story-once.mjs";

// Every story file runs once in every cell, across a browser's shards (#10491): a pair two shards
// ran is one another pair lost its place to.
const TWO_FILES = {
  v: 5,
  entries: {
    "probe--a": { type: "story", id: "probe--a", importPath: "./src/A.stories.tsx", tags: ["test"] },
    "probe--a2": { type: "story", id: "probe--a2", importPath: "./src/A.stories.tsx", tags: ["test"] },
    "probe--docs": { type: "docs", id: "probe--docs", importPath: "./src/Docs.mdx", tags: [] },
    "other--b": { type: "story", id: "other--b", importPath: "./src/B.stories.tsx", tags: ["test"] },
  },
};
const pair = (file, cell) => ({ file: `src/${file}.stories.tsx`, cell });
const shardReport = (name, ...given) => ({ name: `report-${name}.json`, report: { given } });

test("shards that ran every story file once in every cell are no problem", () => {
  assert.deepEqual(
    notRunOnce(
      TWO_FILES,
      ["dark", "light"],
      [
        shardReport("webkit-1-of-2", pair("A", "dark"), pair("A", "light")),
        shardReport("webkit-2-of-2", pair("B", "dark"), pair("B", "light")),
      ],
      ["webkit"],
    ),
    [],
  );
});

test("a pair two shards ran and the pair no shard ran are both named", () => {
  assert.deepEqual(
    notRunOnce(
      TWO_FILES,
      ["dark", "light"],
      [
        shardReport("webkit-1-of-2", pair("A", "dark"), pair("A", "light")),
        shardReport("webkit-2-of-2", pair("A", "light"), pair("B", "light")),
      ],
      ["webkit"],
    ),
    [
      "webkit: src/A.stories.tsx in light ran 2 times, in shards 1 and 2",
      "webkit: src/B.stories.tsx in dark ran in no shard",
    ],
  );
});

test("each browser runs every pair itself: one browser's run does not stand for another's", () => {
  const found = notRunOnce(
    TWO_FILES,
    ["dark"],
    [
      shardReport("chromium-1-of-1", pair("A", "dark"), pair("B", "dark")),
      shardReport("webkit-1-of-1", pair("A", "dark")),
    ],
    ["chromium", "webkit"],
  );
  assert.deepEqual(found, ["webkit: src/B.stories.tsx in dark ran in no shard"]);
});

test("a shard that says nothing of what it ran is named, never read as having run it", () => {
  assert.deepEqual(notRunOnce(TWO_FILES, ["dark"], [{ name: "report-webkit-1-of-1.json", report: {} }], ["webkit"]), [
    "webkit 1 of 1 does not say which story files it ran",
  ]);
  // A shard with no report at all: its pairs are not listed one by one.
  assert.deepEqual(
    notRunOnce(TWO_FILES, ["dark"], [shardReport("webkit-1-of-2", pair("A", "dark"))], ["webkit"]),
    ["webkit 2 of 2 wrote no report"],
  );
});

test("the shards' report files are read by their names, against every cell of the app's matrix", () => {
  const app = join(dirname(fileURLToPath(import.meta.url)), "..", "app");
  const cells = everyCell(app);
  assert.equal(cells.length, 12);
  const dir = mkdtempSync(join(tmpdir(), "story-once-"));
  const all = ["A", "B"].flatMap((file) => cells.map((cell) => pair(file, cell)));
  const written = (name, given) => {
    writeFileSync(join(dir, name), JSON.stringify({ given }));
    return join(dir, name);
  };
  const before = process.env.STORY_BROWSERS;
  process.env.STORY_BROWSERS = '["webkit"]';
  try {
    const first = written("report-webkit-1-of-2.json", all.slice(0, 11));
    const second = written("report-webkit-2-of-2.json", all.slice(11));
    assert.deepEqual(problemsOfRun(app, TWO_FILES, [first, second]), []);
    const short = written("report-webkit-2-of-2.json", all.slice(12));
    assert.deepEqual(problemsOfRun(app, TWO_FILES, [first, short]), [
      `webkit: src/A.stories.tsx in ${cells[11]} ran in no shard: every story file runs once in every cell (#10491)`,
    ]);
    // A report by another name is no shard's, so nothing is asked of it.
    assert.deepEqual(problemsOfRun(app, TWO_FILES, [written("report.json", [])]), []);
  } finally {
    if (before === undefined) delete process.env.STORY_BROWSERS;
    else process.env.STORY_BROWSERS = before;
  }
});

test("a re-run cut into another number of parts is judged by its own reports alone", () => {
  const all = [pair("A", "dark"), pair("A", "light"), pair("B", "dark"), pair("B", "light")];
  const of = (attempt, name, ...given) => ({ name: `report-${name}.json`, report: { given, attempt } });
  const first = [of(1, "webkit-1-of-2", ...all.slice(0, 2)), of(1, "webkit-2-of-2", ...all.slice(2))];
  const again = [
    of(2, "webkit-1-of-3", all[0]),
    of(2, "webkit-2-of-3", all[1]),
    of(2, "webkit-3-of-3", all[2], all[3]),
  ];
  assert.deepEqual(notRunOnce(TWO_FILES, ["dark", "light"], [...first, ...again], ["webkit"]), []);
  // One of the new parts wrote nothing: the first attempt does not stand in for it.
  assert.deepEqual(
    notRunOnce(TWO_FILES, ["dark", "light"], [...first, ...again.slice(0, 2)], ["webkit"]),
    ["webkit 3 of 3 wrote no report"],
  );
});
