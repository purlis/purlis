// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The `stories` test projects** (#2901, #2945): every story in `src/**\/*.stories.tsx` run as a
 * test, in real Chromium and real WebKit, through Storybook's Vitest addon, once in each cell of
 * the matrix (`matrix.ts`): each appearance of each built-in theme, in each density. One project
 * per cell and browser, named `stories <cell> (<browser>)`, so `--project "stories *"` runs them
 * all and `--project "stories purlis_*"` one theme's. `docs/component-stories.md` says what each
 * story is held to and how a baseline changes.
 *
 * A story fails when it does not render, when its `play` function fails (the keyboard path), when
 * axe finds a violation (`preview.tsx`), and, where pictures are taken, when it no longer draws
 * its baseline (`screenshots.setup.ts`).
 *
 * **Pictures are taken only where `PURLIS_STORY_PICTURES=1`**, which only the pinned Playwright
 * image of `.github/workflows/stories.yml` sets, and only in the cells `pictured.json` names: a
 * picture drawn on any other machine differs by its fonts and its rasteriser, so it is neither
 * compared nor kept anywhere else. There, Chromium's `monospace` is pinned to the one the
 * image's fontconfig names (`monospace.ts`), and the run stops when fontconfig names none.
 */
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { relative } from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { storybookTest } from "@storybook/addon-vitest/vitest-plugin";
import { playwright } from "@vitest/browser-playwright";
import type { TestProjectInlineConfiguration } from "vitest/config";
import type { BrowserCommand } from "vitest/node";
import { cellsOf, type BuiltInThemes, type Cell } from "./matrix.ts";
import { imageMonospace } from "./monospace.ts";
import { PICTURE_COMPARISON } from "./pictures.ts";
import { watchForStuck } from "./stuck.ts";

/** Chromium's flag for greyscale text, which draws the same whatever ran before it. */
const LCD_OFF = ["--disable-lcd-text"];

/** The environment variable that turns the screenshot gate on. */
export const PICTURES = "PURLIS_STORY_PICTURES";

const here = (file: string) => fileURLToPath(new URL(file, import.meta.url));

const json = (file: string): unknown => JSON.parse(readFileSync(here(file), "utf8"));

/** Every cell of the matrix: the built-in themes the core resolves (`built-in-themes.json`),
 *  pictured where `pictured.json` says. */
export function cells(): Cell[] {
  return cellsOf(json("built-in-themes.json") as BuiltInThemes, json("pictured.json") as string[]);
}

/**
 * **Playwright's own box of a story's element** (#5463), as its element picture is cut by it,
 * asked from the page by `screenshots.setup.ts` when a picture comes out another size than its
 * baseline: in the page's CSS pixels, the iframe the story runs in included.
 */
const pictureBox: BrowserCommand<[selector: string]> = async (context, selector) =>
  context.iframe.locator(selector).boundingBox();

/** What each watched page is on: its story file and cell. */
const watched = new WeakMap<object, string>();

/**
 * **Watches the page a story file runs on** (`stuck.ts`, #10979), asked by `stuck.setup.ts` before
 * the file's first story. A page runs many files, and is watched once.
 */
const watchPage: BrowserCommand<[cell: string]> = async ({ page, context, testPath }, cell) => {
  const known = watched.has(page);
  watched.set(page, `${relative(here(".."), testPath ?? "")} in ${cell}`);
  if (known) return;
  const session = await context.newCDPSession(page);
  void watchForStuck(
    session,
    () => watched.get(page) ?? cell,
    (line) => console.log(line),
  );
};

export function stories(): TestProjectInlineConfiguration[] {
  const pictures = process.env[PICTURES] === "1";
  // Where pictures are taken, Chromium's `monospace` is pinned to the image's own (`monospace.ts`).
  let monospace: string | undefined;
  if (pictures) {
    monospace = imageMonospace();
    if (monospace === undefined)
      throw new Error(`${PICTURES}=1, but fc-match names no monospace to pin Chromium's to`);
  }
  return cells().map((cell) => ({
    extends: true,
    plugins: [storybookTest({ configDir: here(".") })],
    // **A story draws in part as the window does** (#2947): React Stately's virtualizer draws
    // every row where `NODE_ENV` is `test` unless `VIRT_ON` is set, and reads that from
    // `process`, which a browser does not have. Set here, the stories measure what the window
    // draws, and no story reads a `process` that is not there.
    define: { "process.env.VIRT_ON": JSON.stringify("1") },
    test: {
      name: `stories ${cell.name}`,
      provide: { storyCell: cell, storyMonospace: monospace },
      setupFiles: [
        here("stuck.setup.ts"),
        here("cell.setup.ts"),
        here("at-rest.setup.ts"),
        here("faded.setup.ts"),
        here("parts.setup.ts"),
        here("frame-on-its-line.setup.ts"),
        ...(pictures && cell.pictured ? [here("screenshots.setup.ts")] : []),
      ],
      browser: {
        enabled: true,
        headless: true,
        provider: playwright({}),
        commands: { pictureBox, watchPage },
        // What a picture is compared with its baseline by (`pictures.ts`, #3178).
        expect: { toMatchScreenshot: PICTURE_COMPARISON },
        // The engine purlis ships in on macOS and Linux (WKWebView, WebKitGTK), and the one
        // Windows' WebView2 is.
        //
        // **Chromium draws its words greyscale** (`--disable-lcd-text`). Its subpixel text takes
        // each glyph from a cache every story file in the run shares, so a word could come out
        // a pixel apart depending on what the stories before it drew: the List family's
        // `ToChooseFrom` drew three different pictures in eight identical runs (one picture
        // whenever its file ran alone), and the same picture in all eight with greyscale text.
        instances: [
          { browser: "chromium", provider: playwright({ launchOptions: { args: LCD_OFF } }) },
          { browser: "webkit" },
        ],
      },
    },
  }));
}
