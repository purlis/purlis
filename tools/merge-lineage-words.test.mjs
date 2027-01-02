// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The words a person or a chat reads about merges, vouches and gives use one vocabulary (#10647).
// Run with `node --test tools/`. A change that adds such sentences in a file of their own adds the
// file to `WORDED`.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The sources whose every sentence is about merging along the lineage. */
const WORDED = [
  "crates/purlis-core/src/forge/proxy/merging.rs",
  "crates/purlis-core/src/forge/mergeending.rs",
  "crates/purlis-core/src/forge/requestvouch.rs",
  "crates/purlis-core/src/forge/requestvouch/comment.rs",
  "crates/purlis-core/src/forge/requestvouch/posting.rs",
  "crates/purlis-core/src/requestended.rs",
  "crates/purlis-core/src/doctor/vouches.rs",
  "crates/purlis-core/src/doctor/fix/vouches_aside.rs",
  "app/src-tauri/src/forgeroute/vouching.rs",
  "crates/purlis-cli/src/vouching.rs",
  "crates/purlis-core/src/mergehold/recorded.rs",
  "app/src/MergeRecords.tsx",
  "app/src/settings/carriedSaid.ts",
  "app/src/settings/mergeLineageSaid.ts",
  "crates/purlis-core/src/waitingwords.rs",
  "crates/purlis-core/src/forge/branchgive.rs",
  "crates/purlis-core/src/forge/branchfree.rs",
  "app/src-tauri/src/branchgiving.rs",
  "app/src-tauri/src/forgeroute/giving.rs",
  "crates/purlis-cli/src/giving.rs",
];

/** What the window calls a place of its own, which a sentence may name. */
const WINDOW_NAMES = ["Review tab"];

/** Each word that is not said, and what is said for it. */
const BANNED = [
  [/\b(?:ancestor|descendant|parent|sibling|caller)s?\b|\bchild(?:ren)?\b/i, "above or below"],
  [/\btop chats?\b|\blineage roots?\b/i, "the chat the person started"],
  [/\bvouched not ready\b/i, "said not ready"],
  [/\bvouchers?\b/i, "the vouching chat"],
  [/\breviews?\b/i, "vouch"],
  [/\bapprovals?\b/i, "vouch, or the person's press"],
  [/\bland(?:s|ed|ing)?\b/i, "merge"],
  [/\bPRs?\b/, "request N of `<repo>`"],
];

/** The string literals of a Rust or TypeScript source, its comments and its test module left out,
 *  and what a template fills in left out of its text. */
function sentences(source) {
  const shipped = source.split(/^#\[cfg\(test\)\]\nmod \w+ \{/m)[0];
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|'(?:\\.|[^\\'])'|"((?:\\[\s\S]|[^"\\])*)"|`((?:\\[\s\S]|[^`\\])*)`/g;
  return [...shipped.matchAll(token)]
    .map(([, text, template]) => text ?? template?.replace(/\$\{[^}]*\}/g, "…"))
    .filter((text) => text !== undefined)
    .map((text) => text.replace(/\\\n\s*/g, "").replace(/\\"/g, '"'));
}

/** The strings and templates of a window source, its comments and imports left out. A template's
 *  names are read too: an over-reading finds a word that is not said, and never misses one. */
function windowSentences(source) {
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|^import [^;]*;|"((?:\\.|[^"\\\n])*)"|(`(?:\\[\s\S]|[^`\\])*`)/gm;
  return [...source.matchAll(token)]
    .map(([, text, template]) => text ?? template)
    .filter((text) => text !== undefined);
}

/** The sentences of the source at `path`, read as its language writes them. */
const sentencesOf = (path) => {
  const source = readFileSync(join(ROOT, path), "utf8");
  return path.endsWith(".tsx") ? windowSentences(source) : sentences(source);
};

/** Each banned word a sentence says, with what to say instead. */
function faults(sentence) {
  const read = WINDOW_NAMES.reduce((text, name) => text.replaceAll(name, ""), sentence);
  return BANNED.flatMap(([word, instead]) => {
    const said = read.match(word);
    return said ? [`"${said[0]}" (say ${instead}) in: ${sentence}`] : [];
  });
}

for (const path of WORDED) {
  test(`${path} says no banned word`, () => {
    assert.ok(existsSync(join(ROOT, path)), `${path} is not there, so its words are not read`);
    const read = sentencesOf(path);
    assert.ok(read.length > 0, `${path} holds no sentence`);
    assert.deepEqual(read.flatMap(faults), []);
  });
}

test("each banned word is found, in any sentence of a source, and nothing else is", () => {
  for (const said of [
    "its parent", "two children", "a sibling", "the caller", "an ancestor", "Descendants",
    "the top chat", "the lineage root", "vouched not ready", "the voucher", "a review",
    "an approval", "it landed", "PR 7",
  ]) {
    assert.equal(faults(`Held: ${said}.`).length, 1, said);
  }
  for (const said of ["Merge them in the Review tab.", "said not ready", "the island", "apparent"]) {
    assert.deepEqual(faults(said), [], said);
  }
});

test("a source's sentences are its literals, not its comments or its tests", () => {
  const source = [
    "// a \"parent\" in a comment",
    "const QUOTE: char = '\"';",
    'let one = "Held: \\',
    '           whole.";',
    "#[cfg(test)]",
    "mod tests {",
    '    const T: &str = "child";',
    "}",
  ].join("\n");
  assert.deepEqual(sentences(source), ["Held: whole."]);
  assert.deepEqual(sentences("const said = `The chat ${merge.voucher} \\`vouched\\`.`;"), [
    "The chat … \\`vouched\\`.",
  ]);
});

test("a window source's sentences are its strings and templates, not its comments or imports", () => {
  const source = [
    'import { parent } from "./parent";',
    "// a `child` in a comment",
    "const one = `Held by ${chat}.`;",
    'const two = <p>{"Held: whole."}</p>;',
  ].join("\n");
  assert.deepEqual(windowSentences(source), ["`Held by ${chat}.`", "Held: whole."]);
});
