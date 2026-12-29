// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The button family's lint** (`eslint.ui-rules.js` finds this file, #3387):
 *
 * `purlis/button-family` (error: the button family has moved): a raw `<button>` is an error,
 * whatever its role or class, since every family has moved and none lets one through any more
 * (#2930); and no control outside `src/ui` wears the
 * family's old classes (`ui-button`, `ui-button-primary`, `ui-button-row`, …), whose look the
 * family draws from its wrapper's attributes. A screen gives a `Button` a place (`className`
 * for margin, width, order), never a look.
 *
 * `purlis/button-at-work` (error, #10789): a button says it works by its
 * `pending`, and one beside it by its `unavailable`; never `aria-busy` or `aria-disabled` by hand,
 * nor an `isDisabled` that names a busy flag, which drops the keyboard to the page (#9835). A
 * press reaches the core through helpers and parents no rule here can follow, so this holds how a
 * button says it works, and not that every one does: a handler that returns its promise does.
 * A card button and a status item are read as a button is, and so are a dialog's or a review page's
 * `main`, `alternative` and `cancel`, where they are written as an object or a function of the file
 * gives them back or they spread what one does. A `disabled` a function was given is never handed
 * on to `isDisabled`, since what it is given is in another file; and a one-word button gives no
 * `pendingSays`.
 *
 * **What it can't read**, since one file is all a rule sees: props spread on a button
 * (`<Button {...rest}>`), an answer or a part of one that comes from a prop or another file
 * (`...props.main`), a `disabled` handed on under another name (`off={disabled}`), what a later
 * spread puts in place of an answer's own `isDisabled` (`{ isDisabled: lacks, ...atWork() }`),
 * and words that are not written out (`{label}`).
 */

import { attributeOf, classStrings } from "../familyLint.js";

/** The button family's old styling classes: `ui-button` and every `ui-button-*`. */
const BUTTON_CLASS = /(?:^|\s)ui-button(?:-[\w-]+)?(?=\s|$)/;

const buttonFamily = {
  meta: {
    type: "problem",
    docs: { description: "A button is the shared Button family, never a hand-drawn control" },
    messages: {
      oldClass:
        "`{{word}}` is the button family's old class: draw it as `<Button>`, `<IconButton>`, `<ToggleButton>` or `<ButtonRow>` from `ui/button/Button` with a `variant` and a `size` (docs/ui-primitives.md).",
      raw: "A raw `<button>` is the button family's `<Button>`, `<IconButton>` or `<ToggleButton>` (`ui/button/Button`), or the control of the family it belongs to (a tab's `TabCloser`, a list's row, a menu's item).",
    },
    schema: [],
  },
  create(context) {
    return {
      JSXAttribute(node) {
        if (node.name.name !== "className") return;
        for (const [at, text] of classStrings(node.value)) {
          const found = BUTTON_CLASS.exec(text);
          if (found)
            context.report({ node: at, messageId: "oldClass", data: { word: found[0].trim() } });
        }
      },
      JSXOpeningElement(node) {
        if (node.name.type !== "JSXIdentifier" || node.name.name !== "button") return;
        context.report({ node, messageId: "raw" });
      },
    };
  },
};

/** **An act under way, by its name's form**: `busy`, `pending`, or a word in -ing (`saving`,
 *  `savingLimit`, a phase's `"recording"`), so a flag nobody thought to list is caught too. */
const BUSY = /(?:^busy|Busy|^pending|Pending|[a-z]ing)(?=[A-Z]|$)/;

/** Words in -ing that name no act under way. */
const NO_ACT =
  /^(?:existing|heading|meaning|missing|nothing|remaining|setting|string|thing|warning)$/;

const saysBusy = (word) => BUSY.test(word) && !NO_ACT.test(word);

/** Where `id` is defined in the file: the nearest one, as the scope has it. */
function definitionOf(context, id) {
  for (let scope = context.sourceCode.getScope(id); scope !== null; scope = scope.upper) {
    const found = scope.set.get(id.name)?.defs[0];
    if (found !== undefined) return found;
  }
  return undefined;
}

/** What `id` holds, where it is a `const` of the file. */
function constOf(context, id) {
  const found = definitionOf(context, id);
  const isConst = found?.type === "Variable" && found.parent.kind === "const";
  return isConst && found.node.id.type === "Identifier" ? found.node.init : undefined;
}

/** Whether `node` is what a function was given, or was taken out of it: `props`, `props.reset`,
 *  or the `reset` of `const { reset } = props`. */
function isGiven(context, node) {
  if (node?.type === "MemberExpression") return isGiven(context, node.object);
  if (node?.type !== "Identifier") return false;
  const found = definitionOf(context, node);
  if (found?.type === "Parameter") return true;
  return found?.type === "Variable" && isGiven(context, found.node.init);
}

/** The name `id` had where it was taken out of an object: `disabled`, in `{ disabled: off }`. */
function takenAs(context, id) {
  const name = definitionOf(context, id)?.name;
  const from = name?.parent?.type === "AssignmentPattern" ? name.parent : name;
  return from?.parent?.type === "Property" ? from.parent.key.name : id.name;
}

/**
 * The name of a `disabled` or `isDisabled` a function was given that `node`'s expression hands on:
 * the prop itself, one renamed or taken out in the body, `props.disabled`, one beside something
 * else (`disabled || x`), or one folded into a `const`, one level down.
 */
function handedOnIn(context, node) {
  const read = (at, follow) => {
    if (!at || typeof at.type !== "string" || /Function/.test(at.type)) return undefined;
    if (at.type === "Identifier" || at.type === "MemberExpression") {
      const name = at.type === "Identifier" ? takenAs(context, at) : at.property.name;
      if (/^(?:isD|d)isabled$/.test(name) && isGiven(context, at)) return name;
      if (at.type === "Identifier") return follow ? read(constOf(context, at), false) : undefined;
      return undefined;
    }
    for (const [key, value] of Object.entries(at)) {
      if (key === "parent") continue;
      for (const child of [value].flat()) {
        const found = child && typeof child === "object" ? read(child, follow) : undefined;
        if (found !== undefined) return found;
      }
    }
    return undefined;
  };
  return read(node, true);
}

/**
 * The first busy flag `node`'s expression names, a member's name (`now.busy`) included, and one
 * folded into a `const` it names (`const ready = named && !making`), one level down. What a
 * function in it does is no part of what it is; what a call is given is (`Boolean(saving)`). `covered` is a name
 * the answer shows its tooltip for, which keeps the focus.
 */
function busyFlagIn(context, node, { covered } = {}) {
  const read = (at, follow) => {
    if (!at || typeof at.type !== "string" || /Function/.test(at.type)) return undefined;
    if (at.type === "Identifier") {
      if (at.name === covered) return undefined;
      if (saysBusy(at.name)) return at.name;
      return follow ? read(constOf(context, at), false) : undefined;
    }
    if (at.type === "Literal")
      return typeof at.value === "string" && saysBusy(at.value) ? at.value : undefined;
    // A hook's name says what it reads (`useSaving`), not that something is at work.
    if (at.type === "CallExpression" && /^use[A-Z]/.test(at.callee.name ?? "")) return undefined;
    // A flag has no members: `adding.length` and `editing.title` are of what is added or edited.
    // One looked up in it is the flag of that one: `busy[id]`, `deleting.has(id)`.
    if (at.type === "MemberExpression" && !at.computed && at.parent.callee !== at)
      return read(at.property, false);
    for (const [key, value] of Object.entries(at)) {
      if (key === "parent") continue;
      for (const child of [value].flat()) {
        const found = child && typeof child === "object" ? read(child, follow) : undefined;
        if (found !== undefined) return found;
      }
    }
    return undefined;
  };
  return read(node, true);
}

/** What the function `node` gives back: its expression, or what each `return` of its own does. */
function returnsOf(node) {
  if (node.body.type !== "BlockStatement") return [node.body];
  const found = [];
  const walk = (at) => {
    if (!at || typeof at.type !== "string" || /Function/.test(at.type)) return;
    if (at.type === "ReturnStatement") found.push(at.argument);
    for (const [key, value] of Object.entries(at))
      if (key !== "parent") for (const child of [value].flat()) walk(child);
  };
  walk(node.body);
  return found;
}

/** The object literals an answer is given as: itself, each branch of a condition, or what a
 *  function of the file it is asked of gives back (`main={main()}`). */
function literals(context, node) {
  const each = (...nodes) => nodes.flatMap((one) => literals(context, one));
  if (node?.type === "JSXExpressionContainer") return each(node.expression);
  if (node?.type === "ObjectExpression") return [node];
  if (node?.type === "ConditionalExpression") return each(node.consequent, node.alternate);
  if (node?.type === "LogicalExpression") return each(node.right);
  if (node?.type === "CallExpression" && node.callee.type === "Identifier") {
    const found = definitionOf(context, node.callee);
    const made = found?.type === "FunctionName" ? found.node : constOf(context, node.callee);
    return /Function/.test(made?.type ?? "") ? each(...returnsOf(made)) : [];
  }
  return [];
}

/** What an answer's object says for `key`: written in it, or in what it spreads (`...atWork()`)
 *  where that is read as {@link literals} reads one. */
function valueOf(context, object, key) {
  const own = object.properties.find((one) => one.type === "Property" && one.key.name === key);
  if (own !== undefined) return own.value;
  return object.properties
    .filter((one) => one.type === "SpreadElement")
    .flatMap((one) => literals(context, one.argument))
    .map((one) => valueOf(context, one, key))
    .find((value) => value !== undefined);
}

/** The name a tooltip is there for exactly when it holds: `why` itself, or the flag of
 *  `busy ? BUSY : undefined`. */
function tippedBy(tip) {
  if (tip?.type === "Identifier") return tip.name;
  return tip?.type === "ConditionalExpression" && tip.alternate.name === "undefined"
    ? tip.test.name
    : undefined;
}

/**
 * Whether a tooltip is always there, so its disabled answer keeps the focus (#3116): given, never
 * left out by a condition, and no bare name, which may hold `undefined`. A constant in capitals
 * is taken as there, as a string or a call is.
 */
function alwaysTipped(tip) {
  if (tip === undefined || tip.type === "ConditionalExpression") return false;
  if (tip.type === "LogicalExpression" || tip.type === "MemberExpression") return false;
  return tip.type !== "Identifier" || /^[A-Z][A-Z\d_]*$/.test(tip.name);
}

/** The families that are pressed and take `unavailable`. */
const PRESSED = /^(?:(?:Icon|Card)?Button|StatusItem)$/;

/** A dialog's or a review page's answers. */
const ANSWER = /^(?:main|alternative|cancel)$/;

/** The one word an element says, where its words are written out and are one, in any branch of a
 *  condition: at rest it is drawn in that one too. */
function oneWordOf(element) {
  const wordsOf = (at) => {
    if (at?.type === "JSXExpressionContainer") return wordsOf(at.expression);
    if (at?.type === "ConditionalExpression")
      return [...wordsOf(at.consequent), ...wordsOf(at.alternate)];
    return typeof at?.value === "string" ? [at.value.trim()] : [];
  };
  const said = element.children.filter((one) => one.type !== "JSXText" || one.value.trim() !== "");
  return said.length === 1 ? wordsOf(said[0]).find((words) => /^\S+$/.test(words)) : undefined;
}

const buttonAtWork = {
  meta: {
    type: "problem",
    docs: { description: "A button says it works by `pending`, never by hand" },
    messages: {
      byHand:
        "`{{name}}` by hand: the button whose press is at work is `pending`, and one off beside it is `unavailable` (docs/ui-primitives.md).",
      disabled:
        "`isDisabled` by the busy flag `{{name}}` drops the keyboard's focus: the button whose press is at work is `pending`, and one off beside it is `unavailable` (docs/ui-primitives.md).",
      handedOn:
        "`{{name}}` handed on to `isDisabled` hides why it is off, and a busy flag given there drops the keyboard's focus: take `unavailable` and hand that on (docs/ui-primitives.md).",
      oneWord:
        "`pendingSays` keeps its room at rest, so “{{word}}” is drawn wider than its word: a one-word button gives none, and its mark turns over the word (docs/ui-primitives.md).",
      answer:
        'This answer\'s `isDisabled` by the busy flag `{{name}}` drops the keyboard\'s focus, so a refusal finds it on the page: say `"aria-disabled"` and `"aria-busy"` while it works (a `cancel`, `unavailable`), and keep `isDisabled` for what the act lacks (#9835).',
    },
    schema: [],
  },
  create(context) {
    /** A dialog's or a review page's answer, given as an object. */
    const answers = (value) => {
      for (const answer of literals(context, value)) {
        const disabled = valueOf(context, answer, "isDisabled");
        const tip = valueOf(context, answer, "tooltip");
        if (disabled === undefined || alwaysTipped(tip)) continue;
        const given = handedOnIn(context, disabled);
        if (given !== undefined)
          context.report({ node: disabled, messageId: "handedOn", data: { name: given } });
        const name = busyFlagIn(context, disabled, { covered: tippedBy(tip) });
        if (name !== undefined)
          context.report({ node: disabled, messageId: "answer", data: { name } });
      }
    };
    return {
      JSXAttribute(node) {
        if (ANSWER.test(node.name.name)) answers(node.value);
      },
      Property(node) {
        if (ANSWER.test(node.key.name)) answers(node.value);
      },
      JSXOpeningElement(node) {
        if (node.name.type !== "JSXIdentifier" || !PRESSED.test(node.name.name)) return;
        for (const name of ["aria-busy", "aria-disabled"]) {
          const at = attributeOf(node, name);
          if (at) context.report({ node: at, messageId: "byHand", data: { name } });
        }
        const disabled = attributeOf(node, "isDisabled");
        const tip = attributeOf(node, "tooltip")?.value?.expression;
        const given = handedOnIn(context, disabled?.value?.expression);
        if (given !== undefined)
          context.report({ node: disabled, messageId: "handedOn", data: { name: given } });
        const says = attributeOf(node, "pendingSays");
        const word = says && oneWordOf(node.parent);
        if (word !== undefined)
          context.report({ node: says, messageId: "oneWord", data: { word } });
        const name = busyFlagIn(context, disabled?.value, { covered: tippedBy(tip) });
        if (name !== undefined)
          context.report({ node: disabled, messageId: "disabled", data: { name } });
      },
    };
  },
};

/** This folder's rules, by name: `purlis/<name>` in `eslint.config.js`, an error. */
export const rules = {
  "button-family": buttonFamily,
  "button-at-work": buttonAtWork,
};
