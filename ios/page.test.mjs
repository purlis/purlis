// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The page is held still, as an app's screen is**: it never zooms and never scrolls as a whole,
 * and its words follow the iPhone's text size instead. This reads the page's own files as text;
 * `UITests/TouchTests.swift` pinches the page on a simulator.
 */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const css = read("web/phone.css").replace(/\/\*[\s\S]*?\*\//g, "");

/** What the rule written for exactly `selector` declares. */
function declared(selector) {
  const rule = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find(
    ([, of]) => of.trim().replace(/\s+/g, " ") === selector,
  );
  assert.ok(rule, `phone.css has no rule for ${selector}`);
  return Object.fromEntries(
    rule[2]
      .split(";")
      .map((one) => one.split(/:(.*)/s).map((part) => part.trim()))
      .filter(([name]) => name),
  );
}

test("the viewport is the screen's width at one scale, which no gesture changes", () => {
  const [, content] = /<meta\s+name="viewport"\s+content="([^"]*)"/.exec(read("web/index.html"));
  assert.deepEqual(
    content.split(",").map((one) => one.trim()),
    [
      "width=device-width",
      "initial-scale=1",
      "maximum-scale=1",
      "user-scalable=no",
      "viewport-fit=cover",
    ],
  );
});

test("the page itself neither zooms, scrolls nor bounces", () => {
  const page = declared("html, body");
  assert.equal(page["touch-action"], "pan-x pan-y");
  assert.equal(page.overflow, "hidden");
  assert.equal(page["overscroll-behavior"], "none");
});

test("the words are as large as the iPhone's text size says, up to 28px", () => {
  const root = declared(":root");
  assert.equal(root["font-size"], "calc(min(var(--phone-text, 17px), 28px) * 14 / 13)");
  assert.equal(root["-webkit-text-size-adjust"], "100%");
  assert.equal(declared(".phone-text-size").font, "-apple-system-body");
});

test("what is typed in is 16px or more, so the keyboard's coming never zooms the page", () => {
  assert.equal(declared("input, textarea, select")["font-size"], "max(16px, 1em)");
});
