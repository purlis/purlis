// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The types of `eslint.ui-rules.js`, for the families' lint tests (`src/ui/<family>/lint.test.ts`). */
import type { Rule } from "eslint";

/** The words of an answer that grants, which no menu row says. */
export const GRANT_WORDS: RegExp;

/** Every family with a lint of its own (`src/ui/<family>/lint.js`), by name. */
export const LINTED_FAMILIES: readonly string[];

/** Every family's rules, by name, as one plugin. */
export const purlisUi: {
  meta: { name: string };
  rules: Record<string, Rule.RuleModule>;
};

/** The files a family's rule is still off in, by the rule's name (#10789). */
export const stillOff: Record<string, string[]>;
