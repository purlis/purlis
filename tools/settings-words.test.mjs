// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// Nothing says "Settings tab" (#10008, spec #9987). Run with `node --test tools/`.
//
// Settings is shown over the window and is never a tab (ADR 0137), so no string the app shows, no
// comment and no doc calls it one. A tab an older launch's record holds is "a tab of Settings".
//
// Not read: the ADRs and the changelogs, which say what was so when they were written, and
// CONTEXT.md's _Avoid_ lines, which name the words to keep off.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const SELF = "tools/settings-words.test.mjs";
const READ = /\.(?:tsx?|rs|mjs|js|css|md|toml|ya?ml|html|swift|sh)$/;
const HISTORY = /^(?:docs\/adr\/|changes\/|CHANGELOG\.md$|docs\/changelog-)/;

/**
 * The words, on one line or wrapped onto the next, past a comment's own mark: "Settings" with its
 * capital anywhere, and "settings" in lower case only after "the", "a" or "its", so a browser's
 * settings tab is not read as ours.
 */
const TAB =
  /(?:\bSettings|(?<=\b(?:[Tt]he|[Aa]|[Ii]ts)\s+)settings)(?:[ \t-]|[ \t]*\r?\n[ \t]*(?:\/\/[/!]?|\*|#+|>)?[ \t]*)tabs?\b/g;

/**
 * `text` with each _Avoid_ line, and the lines it wraps onto, blank. The entry ends at a blank
 * line, a heading or the next entry's `**Term**:`.
 */
const withoutAvoid = (text) =>
  text.replace(/^_Avoid_:.*(?:\r?\n(?!\s*$|\*\*|#).*)*/gm, (one) => one.replace(/[^\n]/g, " "));

/** The lines of the file at `path` that call Settings a tab, as `path:line`. */
export function calledATab(path, text) {
  const read = path === "CONTEXT.md" ? withoutAvoid(text) : text;
  return [...read.matchAll(TAB)].map(
    (found) => `${path}:${read.slice(0, found.index).split("\n").length}`,
  );
}

test("a planted Settings tab is found, in a string, a comment, and across a wrap", () => {
  assert.deepEqual(calledATab("a.ts", 'const said = "Open the Settings tab";'), ["a.ts:1"]);
  assert.deepEqual(calledATab("a.rs", "fn a() {}\n/// its settings tab's\n"), ["a.rs:2"]);
  assert.deepEqual(calledATab("a.md", "the\nsettings tab"), ["a.md:2"]);
  assert.deepEqual(calledATab("a.md", "A Settings-tab save"), ["a.md:1"]);
  for (const wrap of ["the Settings\n/// tab", "the Settings\n * tab", "the Settings\n  tab"])
    assert.deepEqual(calledATab("a.rs", wrap), ["a.rs:1"], wrap);
});

test("a settings table, SettingsTab and a tab of Settings are none", () => {
  assert.deepEqual(calledATab("a.ts", "a settings table; SettingsTab; a tab of Settings"), []);
});

test("a browser's settings tab is none, in lower case after anything but the, a or its", () => {
  assert.deepEqual(calledATab("a.md", "Open your browser's settings tab, or each settings tab."), []);
  assert.deepEqual(calledATab("a.md", "Open its settings tab."), ["a.md:1"]);
});

test("CONTEXT.md's _Avoid_ lines are not read, and its other lines are", () => {
  const entry = "**Settings**:\nNever a tab.\n_Avoid_: options,\nSettings tab\n";
  assert.deepEqual(calledATab("CONTEXT.md", entry), []);
  assert.deepEqual(calledATab("CONTEXT.md", `${entry}\nThe Settings tab.\n`), ["CONTEXT.md:6"]);
  assert.deepEqual(calledATab("docs/a.md", entry), ["docs/a.md:4"]);
});

test("an _Avoid_ entry ends where the next entry starts, with no blank line between", () => {
  const two = "_Avoid_: options,\nSettings tab\n**Next**:\nThe Settings tab.\n";
  assert.deepEqual(calledATab("CONTEXT.md", two), ["CONTEXT.md:4"]);
  const heading = "_Avoid_: options\n### More\nThe Settings tab.\n";
  assert.deepEqual(calledATab("CONTEXT.md", heading), ["CONTEXT.md:3"]);
});

test("nothing in the repository calls Settings a tab", () => {
  const files = execFileSync("git", ["ls-files", "-z"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  })
    .split("\0")
    .filter((path) => READ.test(path) && !HISTORY.test(path) && path !== SELF);
  assert.ok(files.includes("CONTEXT.md") && files.includes("docs/plane-format.md"));
  assert.deepEqual(
    files.flatMap((path) => calledATab(path, readFileSync(root + path, "utf8"))),
    [],
    'Settings is shown over the window: say "Settings", or "a tab of Settings" of an old record',
  );
});
