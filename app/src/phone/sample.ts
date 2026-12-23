// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Sample data for the phone layout** (#9763): one computer with three asks, four chats and a
 * finished piece of work, as a home would send them. The stories and the tests draw it, and the
 * demo will (#9773). Nothing here is sent anywhere.
 */
import type { Acted, Ask, Changes, Home, Read, Report, Screen, Shown, Unlock } from "./home";

/** The home's clock in every sample. */
export const NOW = 1_797_500_000;

const SHOP = "01J9PRJCT00000000000000001";
const SITE = "01J9PRJCT00000000000000002";

/** An ask this phone may allow once: its command is shown whole. */
export const INSTALL: Ask = {
  project: SHOP,
  ask: "01JB2Z3V5K7M9P1R3T5W7Y9A01",
  chat: 4,
  digest: "a1",
  chain: ["Order page"],
  says: "Run this command in the shop folder:\nnpm install --save-exact @shop/receipts@2.4.1",
  choices: [
    { id: "allow", label: "Allow once", allows: true },
    { id: "deny", label: "Deny", allows: false },
  ],
  answer_on_your_computer: true,
  since: NOW - 120,
  expires: NOW + 480,
};

/** A high-risk ask this phone may allow once. */
export const PUSH: Ask = {
  project: SITE,
  ask: "01JB2Z3V5K7M9P1R3T5W7Y9A02",
  chat: 7,
  digest: "b1",
  chain: ["Opening hours", "Release"],
  says: "Push the branch opening-hours to origin",
  choices: [
    { id: "allow", label: "Allow once", allows: true },
    { id: "deny", label: "Deny", allows: false },
  ],
  risk: "It publishes your commits.",
  since: NOW - 3_900,
};

/** An ask that could not be shown whole, so this phone may only refuse it. */
export const NOT_WHOLE: Ask = {
  project: SHOP,
  ask: "01JB2Z3V5K7M9P1R3T5W7Y9A03",
  chat: 9,
  digest: "c1",
  chain: ["Price import"],
  says: "Run a command that is too long to show here",
  choices: [{ id: "deny", label: "Deny", allows: false }],
  answer_on_your_computer: true,
  since: NOW - 600,
};

export const ORDER_PAGE = "01J9ZQ3V7K8M2N4P6R8T0V2X04";
export const OPENING_HOURS = "01J9ZQ3V7K8M2N4P6R8T0V2X07";
export const PRICE_IMPORT = "01J9ZQ3V7K8M2N4P6R8T0V2X09";
export const FOOTER = "01J9ZQ3V7K8M2N4P6R8T0V2X12";

const IN_SHOP = { project: SHOP, project_name: "shop" };
const IN_SITE = { project: SITE, project_name: "website" };

/** The home, with three asks waiting. */
export const SHOWN: Shown = {
  reached: true,
  snapshot: {
    home: "01J9HME0000000000000000001",
    store: "01JB2Z3V5K7M9P1R3T5W7Y9A1D",
    epoch: "01JB2Z3V5K7M9P1R3T5W7Y9A1E",
    revision: 12,
    now: NOW,
    chats: [
      { ...IN_SHOP, chat: ORDER_PAGE, number: 4, state: "running", name: "Order page" },
      { ...IN_SITE, chat: OPENING_HOURS, number: 7, state: "running", name: "Opening hours" },
      { ...IN_SHOP, chat: PRICE_IMPORT, number: 9, state: "running", name: "Price import" },
      { ...IN_SITE, chat: FOOTER, number: 12, state: "ended", name: "Footer links" },
    ],
    asks: [PUSH, NOT_WHOLE, INSTALL],
    finished: [{ chat: FOOTER, says: "The footer links are fixed.", at: NOW - 7_300 }],
  },
};

export const PAYMENT_TESTS = "01J9ZQ3V7K8M2N4P6R8T0V2X20";
export const CART_TOTALS = "01J9ZQ3V7K8M2N4P6R8T0V2X21";
export const TAX_ROUNDING = "01J9ZQ3V7K8M2N4P6R8T0V2X22";
export const OLD_CHECKOUT = "01J9ZQ3V7K8M2N4P6R8T0V2X23";

const CHECKOUT = { workspace: "checkout", workspace_name: "checkout" };
const RECEIPTS = { workspace: "receipts", workspace_name: "receipts" };
const HOURS = { workspace: "hours", workspace_name: "opening-hours" };

/**
 * **A home of protocol 1.4** (#10098), with all a chat may carry: two projects, their workspaces
 * and chats at a project's root, tasks under the chats that started them, a task that waits under
 * a chat that does not, and done chats. The asks are `SHOWN`'s.
 */
export const GROUPED: Shown = {
  ...SHOWN,
  snapshot: {
    ...SHOWN.snapshot,
    home_name: "Studio Mac",
    projects: [
      { project: SHOP, name: "shop" },
      { project: SITE, name: "website" },
    ],
    chats: [
      {
        ...IN_SHOP,
        ...CHECKOUT,
        chat: ORDER_PAGE,
        number: 4,
        state: "running",
        name: "Order page",
        kind: "chat",
        chat_state: "needs",
        last: NOW - 120,
        line: "Wants to install @shop/receipts before it goes on.",
      },
      {
        ...IN_SHOP,
        ...CHECKOUT,
        chat: PAYMENT_TESTS,
        number: 5,
        state: "running",
        name: "Payment tests",
        kind: "task",
        parent: ORDER_PAGE,
        chat_state: "working",
        last: NOW - 240,
        line: "Running the payment suite against the new receipts.",
      },
      {
        ...IN_SHOP,
        ...CHECKOUT,
        chat: CART_TOTALS,
        number: 6,
        state: "running",
        name: "Cart totals",
        kind: "chat",
        chat_state: "waiting",
        last: NOW - 60,
        line: "Waiting for its task's report on rounding.",
      },
      {
        ...IN_SHOP,
        ...CHECKOUT,
        chat: TAX_ROUNDING,
        number: 8,
        state: "running",
        name: "Tax rounding",
        kind: "task",
        parent: CART_TOTALS,
        chat_state: "needs",
        last: NOW - 90,
        line: "Asks whether totals round per line or per order.",
      },
      {
        ...IN_SHOP,
        ...CHECKOUT,
        chat: OLD_CHECKOUT,
        number: 2,
        state: "ended",
        name: "Old checkout",
        kind: "chat",
        chat_state: "ended",
        last: NOW - 86_400,
        line: "Removed the old checkout page.",
      },
      {
        ...IN_SHOP,
        ...RECEIPTS,
        chat: PRICE_IMPORT,
        number: 9,
        state: "running",
        name: "Price import",
        kind: "chat",
        chat_state: "needs",
        last: NOW - 600,
        line: "Needs a command run that is too long to show here.",
      },
      {
        ...IN_SITE,
        ...HOURS,
        chat: OPENING_HOURS,
        number: 7,
        state: "running",
        name: "Opening hours",
        kind: "chat",
        chat_state: "needs",
        last: NOW - 3_900,
        line: "Asks to push the holiday hours to origin.",
      },
      {
        ...IN_SITE,
        chat: FOOTER,
        number: 12,
        state: "ended",
        name: "Footer links",
        kind: "chat",
        chat_state: "ended",
        last: NOW - 7_300,
        line: "The footer links are fixed.",
      },
    ],
  },
};

/** `GROUPED` as the window sends it today (#10130): no Chat state, no time and no change. */
export const GROUPED_TODAY: Shown = {
  ...GROUPED,
  snapshot: {
    ...GROUPED.snapshot,
    chats: GROUPED.snapshot.chats.map((chat) => {
      const today = { ...chat };
      delete today.chat_state;
      delete today.last;
      delete today.changed;
      return today;
    }),
  },
};

/** `SHOWN` with `asks` waiting in place of its own. */
export const withAsks = (asks: Ask[], shown: Shown = SHOWN): Shown => ({
  ...shown,
  snapshot: { ...shown.snapshot, asks },
});

const REPORT: Read<Report> = {
  masked: true,
  shown: {
    at: NOW - 7_300,
    text: [
      "The footer links are fixed.",
      "",
      "- `footer.html` pointed at the old contact page. It now opens `/contact`.",
      "- The phone number is a link, so a phone can call it.",
      "",
      "All 14 tests pass.",
    ].join("\n"),
  },
};

const FOOTER_BEFORE = [
  "<footer>",
  '  <a href="/contact-us">Contact</a>',
  "  <p>020 7946 0000</p>",
  "</footer>",
];
const FOOTER_AFTER = [
  "<footer>",
  '  <a href="/contact">Contact</a>',
  '  <p><a href="tel:+442079460000">020 7946 0000</a></p>',
  "</footer>",
];

const CHANGES: Read<Changes> = {
  masked: true,
  shown: {
    base: "main",
    files: [
      {
        path: "site/footer.html",
        mark: "changed",
        diff: {
          kind: "text",
          base_lines: FOOTER_BEFORE.length,
          head_lines: FOOTER_AFTER.length,
          hunks: [
            {
              old_start: 1,
              old_lines: 4,
              new_start: 1,
              new_lines: 4,
              lines: [
                ` ${FOOTER_BEFORE[0]}`,
                `-${FOOTER_BEFORE[1]}`,
                `-${FOOTER_BEFORE[2]}`,
                `+${FOOTER_AFTER[1]}`,
                `+${FOOTER_AFTER[2]}`,
                ` ${FOOTER_BEFORE[3]}`,
              ],
            },
          ],
        },
      },
      { path: "site/images/map.png", mark: "added", diff: { kind: "binary" } },
    ],
  },
};

export const SCREEN: Screen = {
  columns: 56,
  rows: [
    "$ npm test",
    "",
    " ok  footer.test.js (14 tests)",
    "",
    "$ deploy --key *** --dry-run",
    "Would upload 3 files.",
    "$",
    "",
    "",
    "",
  ],
  cursor: { row: 6, column: 2 },
};

const DONE: Acted = { class: "done", outcome: { done: {} } };

/** A home that answers everything, with `over` in place of what it would say. */
export const sampleHome = (over: Partial<Home> = {}): Home => ({
  act: () => Promise.resolve(DONE),
  report: () => Promise.resolve(REPORT),
  changes: () => Promise.resolve(CHANGES),
  // No screen draws one yet (#10104).
  conversation: () => Promise.resolve({ masked: false }),
  screen: (_chat, told) => {
    told({ is: "shown", ...SCREEN });
    return () => undefined;
  },
  history: (_chat, before) =>
    Promise.resolve({
      masked: true,
      shown:
        before === undefined
          ? { rows: ["$ npm ci", "added 212 packages in 9s"], earlier: 2 }
          : { rows: ["$ git switch footer-links"] },
    }),
  ...over,
});

/** A phone that unlocks at once. */
export const sampleUnlock: Unlock = () => Promise.resolve({ is: "unlocked", proof: "sample" });
