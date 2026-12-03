// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The list family's lint** (`lint.js` beside this file, #2904): what it refuses and what it
 * lets through, on code a screen would really write; and no stylesheet putting a CSS ellipsis
 * on a name `CutWords` cuts at whole words (#8116).
 */
/// <reference types="node" />
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";
import { rules, tester } from "../lint.testkit";

tester.run("purlis/list-family", rules["list-family"], {
  valid: [
    { code: `<ListBox aria-label="Personas" selectionMode="single">{rows}</ListBox>` },
    { code: `<List aria-label="Todos" size="sm">{rows}</List>` },
    // A list of words is no collection: a sentence's bullets stay a list.
    { code: `<ul className="contributes"><li>a theme</li></ul>` },
    { code: `<div role="list"><span role="listitem">x</span></div>` },
  ],
  invalid: [
    {
      code: `<div role="listbox" aria-label="Search results">{hits}</div>`,
      errors: [{ messageId: "role" }],
    },
    { code: `<li role="option" aria-selected>x</li>`, errors: [{ messageId: "role" }] },
    { code: `<ul role={"listbox"}>{rows}</ul>`, errors: [{ messageId: "role" }] },
    { code: `<li role={on ? "option" : "none"}>x</li>`, errors: [{ messageId: "role" }] },
    { code: `<ul className="ui-list">{rows}</ul>`, errors: [{ messageId: "oldClass" }] },
    { code: `<div data-scope="list">x</div>`, errors: [{ messageId: "scope" }] },
  ],
});

tester.run("purlis/cut-words-ellipsis", rules["cut-words-ellipsis"], {
  valid: [
    { code: `<RowLabel><CutWords text={row.name} /></RowLabel>` },
    { code: `<h2 className="head"><CutWords text={title} /></h2>` },
    // An ellipsis on words `CutWords` does not draw is another family's business.
    { code: `<span className="truncate">{path}</span>` },
  ],
  invalid: [
    {
      code: `<span className="truncate"><CutWords text={row.name} /></span>`,
      errors: [{ messageId: "ellipsis" }],
    },
    {
      code: `<RowLabel className={clsx("name", "text-ellipsis")}><CutWords text={name} /></RowLabel>`,
      errors: [{ messageId: "ellipsis" }],
    },
    {
      code: `<div style={{ textOverflow: "ellipsis" }}><CutWords text={name} /></div>`,
      errors: [{ messageId: "ellipsis" }],
    },
    {
      code: `<span className="truncate">{row.cut && <CutWords text={row.name} />}</span>`,
      errors: [{ messageId: "ellipsis" }],
    },
    {
      code: `<span className="truncate">{wide ? name : <><CutWords text={name} /></>}</span>`,
      errors: [{ messageId: "ellipsis" }],
    },
    {
      code: `<ul className="truncate">{rows.map((row) => <CutWords text={row.name} />)}</ul>`,
      errors: [{ messageId: "ellipsis" }],
    },
  ],
});

/** A stylesheet's rules, each as its selector and its declarations, comments dropped. */
function rulesOf(css: string): { selector: string; body: string }[] {
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, "");
  return [...bare.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({
    selector: selector.trim(),
    body,
  }));
}

/** Every stylesheet under `dir`. */
function sheetsUnder(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return entry.name === "node_modules" ? [] : sheetsUnder(path);
    return entry.name.endsWith(".css") ? [path] : [];
  });
}

/** The rules of `css` that put a CSS ellipsis on a name `CutWords` draws. */
const ellipsisOnANameIn = (css: string): string[] =>
  rulesOf(css)
    .filter(
      ({ selector, body }) =>
        /cut-words/.test(selector) && /text-overflow\s*:\s*ellipsis/.test(body),
    )
    .map(({ selector }) => selector);

describe("a row's name in the window's stylesheets", () => {
  it("row_names_never_use_a_css_ellipsis (R-338, R-449)", () => {
    const SRC = join(process.cwd(), "src");
    const found = sheetsUnder(SRC).flatMap((sheet) =>
      ellipsisOnANameIn(readFileSync(sheet, "utf8")).map(
        (selector) => `${relative(SRC, sheet)}: ${selector}`,
      ),
    );
    expect(found).toEqual([]);
  });

  it("finds an ellipsis a stylesheet puts on the cut words, and only there", () => {
    const css = `
      /* [data-part="cut-words"] { text-overflow: ellipsis } */
      [data-scope="list"][data-part="label"] { text-overflow: ellipsis; }
      .rows [data-scope="list"][data-part="cut-words"] > span { overflow: hidden; text-overflow:ellipsis }
    `;
    expect(ellipsisOnANameIn(css)).toEqual([
      '.rows [data-scope="list"][data-part="cut-words"] > span',
    ]);
  });
});
