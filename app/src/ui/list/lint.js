// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The list family's lint** (`eslint.ui-rules.js` finds this file, #3387):
 *
 * `purlis/list-family` (error: the list family has moved, #2911): a list's role written by hand
 * (`listbox`, `option`), its old class (`ui-list`) and its `data-scope`. A list to choose from
 * is the family's `ListBox`, a list of rows that act its `List` (`ui/list/List`); a list of
 * words (a sentence's bullets) is no collection and stays a `<ul>`.
 */

import { attributeOf, classWordsOf, moved } from "../familyLint.js";

const listFamily = moved({
  description: "A list is the shared list family",
  scopes: ["list"],
  classes: ["ui-list"],
  roles: ["listbox", "option"],
  message:
    "a list: draw it as `<ListBox>` and `<ListOption>` (a list to choose from) or `<List>` and `<ListRow>` (rows that act), with the row's slots, from `ui/list/List` (#2911).",
});

/** The classes that draw a CSS ellipsis: Tailwind's `truncate` and `text-ellipsis`. */
const ELLIPSIS_CLASSES = new Set(["truncate", "text-ellipsis", "overflow-ellipsis"]);

/** Whether a `style={{ … }}` sets `textOverflow: "ellipsis"`. */
function styleEllipsis(attribute) {
  const value = attribute?.value;
  if (value?.type !== "JSXExpressionContainer" || value.expression.type !== "ObjectExpression")
    return false;
  return value.expression.properties.some(
    (one) =>
      one.type === "Property" &&
      (one.key.name ?? one.key.value) === "textOverflow" &&
      one.value.type === "Literal" &&
      one.value.value === "ellipsis",
  );
}

/** Whether a JSX child draws a `<CutWords>` as the element's own: itself, or behind a fragment,
 *  a `cond && …`, a ternary or a `.map(…)` that returns one. */
function drawsCutWords(node) {
  if (!node) return false;
  switch (node.type) {
    case "JSXElement":
      return (
        node.openingElement.name.type === "JSXIdentifier" &&
        node.openingElement.name.name === "CutWords"
      );
    case "JSXFragment":
      return node.children.some(drawsCutWords);
    case "JSXExpressionContainer":
      return drawsCutWords(node.expression);
    case "LogicalExpression":
      return drawsCutWords(node.right) || drawsCutWords(node.left);
    case "ConditionalExpression":
      return drawsCutWords(node.consequent) || drawsCutWords(node.alternate);
    case "CallExpression":
      return node.arguments.some(drawsCutWords);
    case "ArrowFunctionExpression":
      return drawsCutWords(node.body);
    default:
      return false;
  }
}

/**
 * `purlis/cut-words-ellipsis` (#8116, design D8.8): a row's name is cut at whole words by
 * `CutWords`, never by a CSS ellipsis, which ends a name inside a word. Refused: an element that
 * draws a `<CutWords>` with Tailwind's `truncate` or `text-ellipsis`, or a `textOverflow` of
 * `"ellipsis"` in its `style`. The family's stylesheets are held to the same in `lint.test.ts`.
 */
const cutWordsEllipsis = {
  meta: {
    type: "problem",
    docs: { description: "A row's name is cut at whole words, never by a CSS ellipsis" },
    messages: {
      ellipsis:
        "a CSS ellipsis on a name `CutWords` draws ends it inside a word: let `CutWords` cut it at whole words (`ui/list/CutWords`, #8116).",
    },
    schema: [],
  },
  create(context) {
    return {
      JSXElement(node) {
        if (!node.children.some(drawsCutWords)) return;
        const opening = node.openingElement;
        const classed = classWordsOf(attributeOf(opening, "className")).some((word) =>
          ELLIPSIS_CLASSES.has(word),
        );
        if (classed || styleEllipsis(attributeOf(opening, "style")))
          context.report({ node: opening, messageId: "ellipsis" });
      },
    };
  },
};

/** This folder's rules, by name: `purlis/<name>` in `eslint.config.js`, an error. */
export const rules = {
  "list-family": listFamily,
  "cut-words-ellipsis": cutWordsEllipsis,
};
