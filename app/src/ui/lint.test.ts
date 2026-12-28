// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
/**
 * **Every family's lint is found, and on** (`eslint.ui-rules.js`, #3387): each family's rules are
 * in its own folder (`src/ui/<family>/lint.js`), tested beside it (`lint.test.ts`), and the
 * window's lint (`eslint.config.js`) turns each on as an error in every file. A family once said
 * which files its rule was still off in while its lane moved them (`off`); every family has moved
 * (#2930), so a family's lint names none (#6029), but for the one rule whose files are still
 * moving: the button family's `button-at-work` (#10789), until its list is empty.
 */
import { ESLint } from "eslint";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { LINTED_FAMILIES, purlisUi } from "../../eslint.ui-rules.js";

const UI = join(process.cwd(), "src", "ui");
const eslint = new ESLint({ cwd: process.cwd() });

describe("the families' lint", () => {
  it("is found in each family's folder, and tested beside it", () => {
    expect(LINTED_FAMILIES.length).toBeGreaterThan(0);
    expect(Object.keys(purlisUi.rules).length).toBeGreaterThanOrEqual(LINTED_FAMILIES.length);
    for (const family of LINTED_FAMILIES)
      expect(existsSync(join(UI, family, "lint.test.ts")), family).toBe(true);
  });

  it("turns every family's rule on, as an error, on a screen", async () => {
    const config = await eslint.calculateConfigForFile("src/Planted.tsx");
    for (const name of Object.keys(purlisUi.rules)) {
      const level = [config.rules?.[`purlis/${name}`]].flat()[0];
      expect([2, "error"], name).toContain(level);
    }
  });

  it("turns no family's rule off in any file (#6029), but the one still moving (#10789)", async () => {
    for (const family of LINTED_FAMILIES) {
      const lint: { off?: Record<string, unknown> } = await import(
        /* @vite-ignore */ pathToFileURL(join(UI, family, "lint.js")).href
      );
      expect(Object.keys(lint.off ?? {}), family).toEqual(
        family === "button" ? ["button-at-work"] : [],
      );
    }
  });
});
