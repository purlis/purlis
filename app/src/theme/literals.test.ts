// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * The guard on the whole layer: **no colour is written anywhere but a theme file.**
 *
 * Without this the token layer rots in a week, and the evidence that it does is the state this
 * repo was in before it: five custom properties, thirty hex literals scattered through
 * `App.css`, and a terminal drawn from two more written out in `SessionPane.tsx`. Every one of
 * those was added by somebody who only needed one colour, once.
 *
 * So the rule is mechanical and this test is where it is enforced. It reads the real source
 * tree — not a fixture — and it fails on a literal, on a Tailwind arbitrary value, on a
 * `var(--x)` that is not a token, and on a token nothing uses. `docs/design-system.md` is the
 * same rule in prose, for whoever hits this test and wants to know why.
 */

/// <reference types="vite/client" />
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { builtStyles, isForcedColoursSheet } from "../ui/stylesheets";
import { GEOMETRY_PROPERTIES } from "./geometry";
import { LITERALS, dataUrls, mixesNoColourOfItsOwn } from "./literal";
import { MOTION_TOKENS, motionProperty } from "./motion";
import { PLATFORM_DRAWN, SYNTAX_FACE_PROPERTIES, TOKENS, property, type Token } from "./theme";

/**
 * Every file the window is built from, as text, keyed by its path from `src`.
 *
 * **Vite's `import.meta.glob` says which files exist and Node says what is in them**, which is
 * two mechanisms for one job and is not a preference. The glob is resolved at build time
 * against this file's own directory, so a file added to `src` is covered by this guard without
 * anybody remembering to list it — that is the half worth having. The contents cannot come the
 * same way: vitest does not process CSS (`test.css` is off by default and turning it on would
 * change how every other test renders), so `?raw` hands back an empty string for exactly the
 * two files the rule is most about. An empty string passes every check below, silently.
 *
 * So each path is read off disk, and `nonEmpty` refuses a file that came back empty rather
 * than letting a hollow guard report success.
 */
const SOURCES: Record<string, string> = Object.fromEntries(
  Object.keys({
    ...import.meta.glob("../**/*.css"),
    ...import.meta.glob("../**/*.ts"),
    ...import.meta.glob("../**/*.tsx"),
  }).map((path) => [
    // The glob is written from `src/theme`, so Vite hands back `../App.css` for a file beside
    // `src` and collapses this directory's own back to `./theme.test.ts`. Both are said here
    // as the path from `app`, which is what a complaint should print and what `join` below
    // should take.
    path.startsWith("../") ? `src/${path.slice("../".length)}` : `src/theme/${path.slice(2)}`,
    "",
  ]),
);
// The pages themselves, which are not under `src` and are exactly where somebody fixing a
// flash of white at launch would reach for a colour: the window's, and the theme specimen's
// (#2330). Named by hand because there are two of them.
SOURCES["index.html"] = "";
SOURCES["specimen.html"] = "";
for (const path of Object.keys(SOURCES)) {
  SOURCES[path] = readFileSync(join(process.cwd(), path), "utf8");
}

/** A file that came back with nothing in it is a guard that checked nothing. */
function nonEmpty(path: string): string {
  const text = SOURCES[path];
  expect(text?.length ?? 0, `${path} read as empty`).toBeGreaterThan(0);
  return text;
}

/** The files the rule covers: everything but the theme's own, which is the exception it makes,
 *  and a family's forced-colours sheet, which draws in the system's colours alone (#3387). */
function sources(...extensions: string[]): [string, string][] {
  const covered = Object.entries(SOURCES)
    .filter(([path]) => !path.startsWith("src/theme/") && !isForcedColoursSheet(path))
    .filter(([path]) => extensions.some((extension) => path.endsWith(extension)))
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([path]) => [path, nonEmpty(path)] as [string, string]);
  // A glob that matched nothing would make every case below pass by having no case to fail,
  // which is the one way a guard shaped like this dies quietly.
  expect(covered.length, `no ${extensions.join(" or ")} source was found`).toBeGreaterThan(0);
  return covered;
}

/** A file's text with its comments taken out, so that `charter-app#130` in a sentence is not
 *  read as the colour `#130`. That confusion is not hypothetical: `App.css` cites eleven
 *  issue numbers, and a guard that tripped on them would have been turned off on day one. */
function withoutComments(text: string, kind: "css" | "ts"): string {
  let stripped = text.replace(/\/\*[\s\S]*?\*\//g, " ").replace(/<!--[\s\S]*?-->/g, " ");
  // `[^:]` before the slashes so a `https://` in a sentence is not read as the start of one.
  if (kind === "ts") stripped = stripped.replace(/(^|[^:])\/\/[^\n]*/g, "$1 ");
  return stripped;
}

/** Where a complaint is, said the way an editor jumps to it. */
function at(path: string, text: string, index: number): string {
  return `${path}:${text.slice(0, index).split("\n").length}`;
}

/**
 * Every colour literal in a stylesheet's (or a page's) text, comments already out — by the
 * definition `literal.ts` holds for this guard and the rendered one alike.
 *
 * A hex value and a colour function are refused wherever they are; hex is matched with a
 * boundary at each end so `#f0883e` is caught and `#1330` in `(charter-app#1330)` — already
 * removed with the comments — could not sneak back as a prefix of a longer word. A colour's
 * NAME is refused only where it is a value — after a property's colon, or in a page's attribute — because the full list
 * holds words that are also selectors: `mark` is an element, `field` a class. And a data URL is
 * decoded and read whole, so an inlined SVG's `fill='%23fff'` is the `#fff` it is.
 */
function cssComplaints(path: string, text: string): string[] {
  const complaints: string[] = [];
  const [hex, fn, named] = LITERALS;
  for (const { what, pattern } of [hex, fn]) {
    for (const hit of text.matchAll(pattern)) {
      if (pattern === fn.pattern && mixesNoColourOfItsOwn(text, hit.index)) continue;
      complaints.push(`${at(path, text, hit.index)} has ${what}: ${hit[0]}`);
    }
  }
  // A declaration's value, and — in a page — an attribute's. In a stylesheet a quoted value
  // after `=` is a selector's (`[data-scope="field"]`, #2905), never a colour.
  const values = [
    ...text.matchAll(/[\w-]+\s*:\s*([^;{}]+?)\s*(?=[;}]|$)/gm),
    ...(path.endsWith(".html") ? text.matchAll(/=\s*"([^"]*)"/g) : []),
  ];
  for (const value of values) {
    for (const hit of value[1].matchAll(named.pattern)) {
      complaints.push(`${at(path, text, value.index)} has ${named.what}: ${hit[0]}`);
    }
  }
  for (const decoded of dataUrls(text)) {
    for (const { what, pattern } of LITERALS) {
      for (const hit of decoded.matchAll(pattern)) {
        complaints.push(`${path} has ${what} in a data URL: ${hit[0]}`);
      }
    }
  }
  return complaints;
}

describe("the stylesheet guard", () => {
  // Probes for the loopholes the first version of the list had: each is a colour a theme could
  // not change, and each was let through.
  it("refuses every named CSS colour, in any case", () => {
    expect(cssComplaints("a.css", ".a { color: rebeccapurple; }")).not.toEqual([]);
    expect(cssComplaints("a.css", ".a { color: DarkSlateGray; }")).not.toEqual([]);
  });

  it("refuses a system colour", () => {
    expect(cssComplaints("a.css", ".a { background: Canvas; }")).not.toEqual([]);
  });

  it("refuses a colour inside a data URL", () => {
    expect(
      cssComplaints(
        "a.css",
        `.a { background-image: url("data:image/svg+xml,%3Csvg fill='%23fff'/%3E"); }`,
      ),
    ).not.toEqual([]);
  });

  it("refuses a named colour in a page's attribute", () => {
    expect(cssComplaints("index.html", '<meta name="theme-color" content="black" />')).not.toEqual(
      [],
    );
  });

  it("lets a mix of only currentcolor, transparent and tokens through, and nothing else", () => {
    // Dimming in a colour's own place, not by `opacity` (#891, #1017): no colour of its own.
    expect(
      cssComplaints("a.css", ".a { color: color-mix(in srgb, currentcolor 85%, transparent); }"),
    ).toEqual([]);
    expect(
      cssComplaints(
        "a.css",
        ".a { color: color-mix(in oklab, var(--text-muted) 70%, transparent); }",
      ),
    ).toEqual([]);
    expect(
      cssComplaints("a.css", ".a { color: color-mix(in srgb, currentcolor 85%, red); }"),
    ).not.toEqual([]);
    expect(
      cssComplaints("a.css", ".a { color: color-mix(in srgb, #fff 50%, transparent); }"),
    ).not.toEqual([]);
    expect(
      cssComplaints("a.css", ".a { color: color-mix(in srgb, rgb(0 0 0) 50%, currentcolor); }"),
    ).not.toEqual([]);
  });

  it("reads a word that is a colour only where it is a value", () => {
    // `mark` and `field` are system colours and also an element and a class charter has; a
    // selector naming one is not a colour.
    expect(cssComplaints("a.css", "mark, .field { color: var(--text-primary); }")).toEqual([]);
    expect(cssComplaints("a.css", '[data-scope="field"] { color: var(--text-primary); }')).toEqual(
      [],
    );
    expect(cssComplaints("a.css", ".a { color: field; }")).not.toEqual([]);
  });
});

describe("no colour is written outside a theme file", () => {
  it.each(sources(".css", ".html"))("%s holds no colour literal", (path, raw) => {
    const text = withoutComments(raw, "css");
    expect(
      cssComplaints(path, text),
      "put the colour in src/theme/ and use var(--<token>)",
    ).toEqual([]);
  });

  it.each(sources(".ts", ".tsx"))("%s holds no colour literal", (path, raw) => {
    const text = withoutComments(raw, "ts");
    const complaints: string[] = [];
    // In TypeScript a colour is only a colour inside a string — `#f85149` is not otherwise
    // valid code, and a bare `red` is an identifier. A quoted one is what reaches the DOM,
    // which is how the terminal's hardcoded theme got in.
    for (const hit of text.matchAll(/(["'`])(#[0-9a-fA-F]{3,8}|(?:rgba?|hsla?)\([^)]*\))\1/g)) {
      complaints.push(`${at(path, text, hit.index)} has a colour literal: ${hit[0]}`);
    }
    expect(complaints, "put the colour in src/theme/ and read it through theme.ts").toEqual([]);
  });
});

/**
 * **The same rule for motion (M7.2): no time and no easing is written outside a theme file.**
 *
 * Colour rotted into thirty literals because each one was one somebody needed once; motion rots
 * the same way, faster, because `transition: 150ms ease` is the first thing anybody types. The
 * window had two before the motion layer and each carried its own reduced-motion block — so
 * this refuses both halves: a timing written by hand, and a second place that decides what
 * reduced motion means. `src/theme/motion.ts` is the one place for each.
 */
describe("no motion is written outside a theme file", () => {
  /** A CSS time: `150ms`, `.2s`, `1s`. Not preceded by a word character, a dot or a dash, so
   *  `h2s` in a class name and `1.5rem` are not read as one. */
  const TIME = /(?<![\w.-])(?:\d+\.?\d*|\.\d+)m?s\b/g;
  /** A timing function written out: CSS's keywords and its two functions. `linear-gradient(`
   *  is a colour matter and not this, hence the lookahead. */
  const EASING =
    /(?<![\w-])(?:ease|ease-in|ease-out|ease-in-out|linear|step-start|step-end)(?![\w(-])|\b(?:cubic-bezier|steps)\s*\(/g;

  it.each(sources(".css", ".html"))("%s holds no time and no easing literal", (path, raw) => {
    const text = withoutComments(raw, "css");
    const complaints: string[] = [];
    for (const [what, pattern] of [
      ["a time", TIME],
      ["an easing", EASING],
    ] as const) {
      for (const hit of text.matchAll(pattern)) {
        complaints.push(`${at(path, text, hit.index)} has ${what}: ${hit[0]}`);
      }
    }
    expect(complaints, "use var(--motion-duration-*) and var(--motion-easing-*)").toEqual([]);
  });

  it.each(sources(".ts", ".tsx"))("%s holds no time and no easing literal", (path, raw) => {
    const text = withoutComments(raw, "ts");
    const complaints: string[] = [];
    const say = (index: number, what: string) =>
      complaints.push(`${at(path, text, index)} has ${what}`);
    // A string that is a CSS time, or that carries an easing: what an inline `style` or a
    // `setProperty` would hand the DOM.
    for (const hit of text.matchAll(/(["'`])(?:\d+\.?\d*|\.\d+)m?s\1/g)) {
      say(hit.index, `a time: ${hit[0]}`);
    }
    for (const hit of text.matchAll(/(["'`])[^"'`\n]*\b(?:cubic-bezier|steps)\s*\(/g)) {
      say(hit.index, `an easing: ${hit[0]}`);
    }
    // An inline style that sets motion from anything but a custom property.
    for (const hit of text.matchAll(
      /\b(?:transition|animation)(?:Duration|Delay|TimingFunction)?\s*:\s*(?!["'`]?var\()["'`\d]/g,
    )) {
      say(hit.index, `an inline motion: ${hit[0]}`);
    }
    // The Web Animations API takes its timing as numbers in script, where no theme reaches.
    for (const hit of text.matchAll(/\.animate\s*\(/g)) say(hit.index, "a scripted animation");
    // Tailwind makes `duration-150` and `delay-75` from any integer, and no `@theme` entry can
    // switch that off (`styles.css`).
    for (const hit of text.matchAll(/(?<![\w-])(?:duration|delay)-\d+\b/g)) {
      say(hit.index, `a Tailwind time: ${hit[0]}`);
    }
    expect(complaints, "read motion from a --motion-* token").toEqual([]);
  });

  it.each(sources(".css", ".html", ".ts", ".tsx"))(
    "%s leaves reduced motion to the motion layer",
    (path, raw) => {
      // One place decides what reduced motion means, so no component can forget it or mean
      // something else by it. A second place is how the layer becomes a suggestion.
      const kind = path.endsWith(".ts") || path.endsWith(".tsx") ? "ts" : "css";
      const text = withoutComments(raw, kind);
      const hits = [...text.matchAll(/prefers-reduced-motion/g)].map((hit) =>
        at(path, text, hit.index),
      );
      expect(hits, "src/theme/motion.ts collapses every duration; do not add a second").toEqual([]);
    },
  );
});

/**
 * **No stylesheet lands outside the layer stack** (M6.8).
 *
 * CSS outside every `@layer` outranks every layer at any specificity, so a stylesheet imported
 * from a component beats `App.css` and every utility, silently. xterm's was, from
 * `SessionPane.tsx`, and its `#000` viewport put a black band under every terminal that no rule
 * in `App.css` could reach (charter-app#193) — and the colours a dependency ships are invisible
 * to the literal guard above, which reads only charter's own sources. So the rule is structural:
 * the window has ONE stylesheet entry, `styles.css`, imported once from `App.tsx`, and every
 * `@import` in it names a layer. A library's stylesheet goes there, in `vendor`.
 *
 * The theme specimen (#2330) is a second page of the same build, drawn in a window of its own:
 * its entry, `specimen/main.tsx`, imports the same `styles.css` and its own layout,
 * `specimen.css`, whose every rule is in the `charter` layer.
 */
describe("every stylesheet is in a layer", () => {
  /** A stylesheet pulled in from script: `import "x.css"`, `import a from "x.css?inline"`, or
   *  `import("x.css")`. */
  /** Each page's stylesheets, from its entry: the window's, and the theme specimen's. */
  const ENTRIES = [
    "src/App.tsx: ./styles.css",
    "src/specimen/main.tsx: ../styles.css",
    "src/specimen/main.tsx: ./specimen.css",
  ];
  const IMPORTED =
    /\bimport\s*(?:\(\s*|[\w{}*\s,]+\s+from\s+)?["'`]([^"'`]+\.css(?:\?[^"'`]*)?)["'`]/g;

  it.each(sources(".ts", ".tsx"))("%s imports no stylesheet but the window's own", (path, raw) => {
    const text = withoutComments(raw, "ts");
    const complaints = [...text.matchAll(IMPORTED)]
      .filter((hit) => !ENTRIES.includes(`${path}: ${hit[1]}`))
      .map((hit) => `${at(path, text, hit.index)} imports ${hit[1]}`);
    expect(
      complaints,
      'import it from styles.css instead, as `@import "..." layer(vendor);`',
    ).toEqual([]);
  });

  it("imports the window's stylesheet exactly once", () => {
    const imports = sources(".ts", ".tsx").flatMap(([path, raw]) =>
      [...withoutComments(raw, "ts").matchAll(IMPORTED)].map((hit) => `${path}: ${hit[1]}`),
    );
    expect(imports).toEqual(ENTRIES);
  });

  it("holds the specimen's own layout wholly in a layer", () => {
    const text = withoutComments(SOURCES["src/specimen/specimen.css"], "css").trim();
    expect(text.startsWith("@layer charter {")).toBe(true);
    // One block: the layer's own brace closes at the file's end, and nothing follows it.
    let depth = 0;
    const closes = [...text].flatMap((char, n) => {
      if (char === "{") depth++;
      if (char === "}" && --depth === 0) return [n];
      return [];
    });
    expect(closes).toEqual([text.length - 1]);
  });

  it.each(sources(".css"))("%s gives every @import a layer", (path, raw) => {
    const text = withoutComments(raw, "css");
    const complaints = [...text.matchAll(/@import\s+[^;]+;/g)]
      .filter((hit) => !/\blayer\(\s*[\w-]+\s*\)/.test(hit[0]))
      .map((hit) => `${at(path, text, hit.index)}: ${hit[0]}`);
    expect(complaints, "add layer(vendor) — or the layer the stylesheet belongs in").toEqual([]);
  });
});

describe("a Tailwind class cannot reach past the tokens", () => {
  /** Tailwind v4's escape hatch: `text-[13px]`, `bg-[#fff]`, `w-[calc(100%-2rem)]`. Every one
   *  of them is a value a theme cannot change, which is the same defect as a hex literal with
   *  a different spelling. `(--var)` is the *other* v4 syntax and is fine: it names a custom
   *  property, so a theme still owns the value. */
  const ARBITRARY = /\b[a-z][a-z0-9-]*-\[[^\]\s]+\]/g;

  /** A design guard's own tests plant the values it refuses, to see each one fail. */
  const unplanted = sources(".tsx", ".ts", ".css", ".html").filter(
    ([path]) => !/\.guard\.test\.tsx?$/.test(path),
  );

  it.each(unplanted)("%s uses no arbitrary value", (path, raw) => {
    const text = withoutComments(raw, path.endsWith(".ts") || path.endsWith(".tsx") ? "ts" : "css");
    const complaints = [...text.matchAll(ARBITRARY)].map(
      (hit) => `${at(path, text, hit.index)} has ${hit[0]}`,
    );
    expect(complaints, "add a token or a Tailwind theme value; do not inline one").toEqual([]);
  });
});

describe("the stylesheet and the vocabulary agree", () => {
  const bridge = nonEmpty("src/styles.css");
  /** Every stylesheet of the window's own that `styles.css` imports, outside `theme/`: App.css,
   *  the control baseline and each primitive's sheet (ADR 0094). A new sheet is read here by
   *  being imported, so none can draw outside this check. */
  // As the window is built from it: a family the `@families` line brings in is read too.
  const ownSheets = [
    ...builtStyles(join(process.cwd(), "src")).matchAll(/@import "\.\/([^"]+\.css)"/g),
  ]
    .map((hit) => hit[1])
    .filter((path) => !path.startsWith("theme/") && !isForcedColoursSheet(path));
  const css = ownSheets.map((path) => nonEmpty(`src/${path}`)).join("\n");

  it("reads App.css and every other sheet of the window's own", () => {
    expect(ownSheets).toContain("App.css");
    expect(ownSheets).toContain("base.css");
  });
  /** The light editor's look (RC-5). CodeMirror's own stylesheet is put in the page outside
   *  every layer, where `App.css` cannot outrank it, so the editor's colours are written
   *  through `EditorView.theme` there, as tokens, and are read here as `App.css` is. */
  const editor = nonEmpty("src/editor/look.ts");
  /** The core geometry reads one theme colour: `overlay.shadow`, which every elevation is drawn
   *  in (ADR 0094). A sheet that lifts a surface draws with it through the elevation token, and
   *  since every overlay is one surface at one lift (#1845) none names it directly. */
  const geometry = nonEmpty("src/theme/geometry.css");
  /** The native window's drawer (#2328): what the operating system draws of the window is
   *  handed a token's value by name, `values["window.background"]`, rather than read by a sheet. */
  const native = [...nonEmpty("src/theme/native.ts").matchAll(/values\["([a-z0-9.-]+)"\]/g)].map(
    (hit) => property(hit[1] as Token),
  );
  const used = new Set([
    ...[css, editor, geometry].flatMap((text) =>
      [...text.matchAll(/var\((--[a-z0-9-]+)/g)].map((hit) => hit[1]),
    ),
    ...native,
  ]);
  /** A theme's colour and motion tokens, and the core geometry (ADR 0094), which
   *  `geometry.css` declares and `geometry.test.ts` holds to exactly this list. */
  const declared = new Set([
    ...TOKENS.map(property),
    ...MOTION_TOKENS.map(motionProperty),
    ...GEOMETRY_PROPERTIES,
    // Each syntax role's italic and bold, written from the theme's flags (#2327).
    ...SYNTAX_FACE_PROPERTIES,
  ]);
  /** Custom properties the window's sheets declare for themselves, a primitive's component
   *  tokens (`--ui-*`, ADR 0094 §1) among them. A colour may not be one of these — the tests
   *  above fail on a literal — so what is left is a length or a count. */
  const ownProperties = new Set([...css.matchAll(/^\s+(--[a-z0-9-]+):/gm)].map((hit) => hit[1]));

  /**
   * The custom properties the WINDOW sets rather than the stylesheet.
   *
   * - `--least`: how narrow a tab of a strip may be drawn (`src/fits.ts`).
   * - `--chip`: how wide a wrapping-up chat's chip is drawn (`src/fits.ts`, `LEAST_CHIP`,
   *   SI-8f) — the same number the chat strip's arithmetic counts a chip at.
   * - `--window-controls`: how much of the title bar the operating system's own window
   *   controls have already spent (`src/TitleBar.tsx`, `title_bar_room`). macOS's traffic
   *   lights float over charter's bar under `titleBarStyle: "Overlay"` and no other platform
   *   has them there at all, so the number is `cfg!(target_os)`'s and cannot be written in a
   *   stylesheet that is built once for every target.
   *
   * - `--dialog-height`: the height a dialog of the family is given by its call site
   *   (`ui/dialog/Dialog.tsx`, `height`, #2910), at most the room between the dialog's fixed top
   *   (6vh, never under 24 px) and 24 px above the window's bottom. It differs from dialog to
   *   dialog.
   * - `--tree-depth`: how deep a tree's row is, its level less one (`ui/tree/Tree.tsx`, #2911),
   *   which React Aria knows once it has built the collection. It differs from row to row.
   * - `--list-rows-size`: how tall the whole of a list drawn in part is (`ui/list/virtualRows.tsx`,
   *   #5501), its rows' count times their pitch as the virtualizer sums them. It differs from
   *   list to list and with every row that comes or goes.
   * - `--list-step`, `--list-line-…` and `--list-leads`: how far in a row of a list drawn as a tree
   *   stands, and which guides pass it (`ui/list/Row.tsx`, `placed`, #9915), worked out from the levels of
   *   the rows around it. They differ from row to row.
   *
   * Each is here rather than in `TOKENS` because neither is a colour and a theme has no
   * business with either, and neither is in `App.css` because the Rust that decides the number
   * is the only honest source — two copies of a number that must agree is how they come to
   * differ. Listed by hand, so that adding one is a decision somebody makes in this file
   * rather than a hole that opens quietly; the test below holds each to being really set.
   */
  const fromTheWindow = [
    "--least",
    "--chip",
    "--window-controls",
    "--dialog-height",
    "--tree-depth",
    // How tall the whole of a list drawn in part is (#5501).
    "--list-rows-size",
    // How tall the block its view pins over a list is, and its selection bar (#8117,
    // `listScroller()`): the view's to measure, 0 while it has none.
    "--list-pinned-size",
    "--list-bar-size",
    // Where a row of a list drawn as a tree stands, and the guides that pass it (#9915).
    "--list-step",
    "--list-line-0",
    "--list-line-1",
    "--list-line-2",
    "--list-line-3",
    "--list-leads",
    // How tall a terminal's line is, as `SessionPane` measures it, for the pane's three-line floor.
    "--terminal-row",
  ];

  /**
   * **What the primitives measure and set** on the content of an overlay they position: a
   * select's list is at least as wide as its button (React Aria's `--trigger-width`,
   * `ui/select/select.css`, #2906). The primitive sets each on the element it draws, so no
   * stylesheet can declare it; listed by hand, one at a time, as the window's are.
   */
  const fromThePrimitives = ["--trigger-width"];

  it("every custom property the stylesheet reads is a token, its own, a primitive's, or the window's", () => {
    // A `var(--typo)` resolves to nothing and the rule silently disappears, which is the one
    // failure mode of a token layer that no screenshot catches.
    const known = new Set([...declared, ...ownProperties, ...fromTheWindow, ...fromThePrimitives]);
    expect([...used].filter((name) => !known.has(name))).toEqual([]);
  });

  it("every custom property the window is trusted to set is set by it", () => {
    // The exemption above is a hole unless something checks the other end of it: a property
    // exempted here and set nowhere is exactly the silently-missing rule the test guards.
    const window = sources(".tsx")
      .map(([, raw]) => raw)
      .join("\n");
    expect(fromTheWindow.filter((name) => !window.includes(`"${name}"`))).toEqual([]);
  });

  it("every token the window has is drawn with", () => {
    // A token nobody reads is a promise to a theme author that charter does not keep.
    const terminal = (token: Token) => token.startsWith("terminal.");
    const unread = TOKENS.filter((token) => !terminal(token) && !used.has(property(token)));
    expect(unread).toEqual([]);
  });

  it("every motion token the window has is moved with", () => {
    // The same promise as above, for timing: a duration nothing reads is one a theme author
    // would set and see nothing change.
    const unread = MOTION_TOKENS.map(motionProperty).filter((name) => !used.has(name));
    expect(unread).toEqual([]);
  });

  it("every motion token Tailwind offers is a motion token, and every one is offered", () => {
    const offered = new Set(
      [
        ...bridge.matchAll(/--(?:transition-duration|ease)-([a-z0-9-]+):\s*var\((--[a-z0-9-]+)\)/g),
      ].map((hit) => hit[2]),
    );
    expect([...offered].sort()).toEqual(MOTION_TOKENS.map(motionProperty).sort());
  });

  it("every token Tailwind offers as a colour is a token, and every token is offered", () => {
    // The bridge is hand-written, so this is what keeps it from drifting from the vocabulary
    // in either direction — a Tailwind colour purlis does not have, or a charter token no
    // utility can reach.
    const offered = new Set(
      [...bridge.matchAll(/--color-([a-z0-9-]+):\s*var\((--[a-z0-9-]+)\)/g)].map((hit) => hit[2]),
    );
    // Not offered (#2327): a token the platform may draw holds "platform" rather than a colour,
    // and `window.background` is the native window's, which nothing in the page paints.
    const notOffered = (token: Token) =>
      (PLATFORM_DRAWN as readonly string[]).includes(token) || token === "window.background";
    const wanted = TOKENS.filter(
      (token) => !token.startsWith("terminal.") && !notOffered(token),
    ).map(property);
    expect([...offered].sort()).toEqual([...wanted].sort());
    expect(TOKENS.filter(notOffered).filter((token) => offered.has(property(token)))).toEqual([]);
  });
});
