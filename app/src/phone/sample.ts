// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Sample data for the phone layout** (#9763): one computer with three asks, four chats and a
 * finished piece of work, as a home would send them. The stories and the tests draw it, and the
 * demo will (#9773). Nothing here is sent anywhere.
 */
import type {
  Acted,
  Ask,
  Changes,
  Chat,
  Entry,
  EntryKind,
  Home,
  Read,
  Report,
  Screen,
  Shown,
  Unlock,
} from "./home";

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

/** `GROUPED` on a home that takes a start from a phone, in both its projects (#9914). */
export const STARTS: Shown = {
  ...GROUPED,
  snapshot: {
    ...GROUPED.snapshot,
    projects: (GROUPED.snapshot.projects ?? []).map((one) => ({ ...one, starts: true })),
  },
};

export const ROUND_PRICES = "01J9ZQ3V7K8M2N4P6R8T0V2X24";
export const FOOTER_COLOURS = "01J9ZQ3V7K8M2N4P6R8T0V2X25";

/** `GROUPED` with a chat that may be stuck and one that failed (#10103). */
export const TROUBLED: Shown = {
  ...GROUPED,
  snapshot: {
    ...GROUPED.snapshot,
    chats: [
      {
        ...IN_SITE,
        chat: FOOTER_COLOURS,
        number: 14,
        state: "ended",
        name: "Footer colours",
        kind: "chat",
        chat_state: "failed",
        last: NOW - 8_000,
        line: "Changing the link colour in the footer.",
      },
      {
        ...IN_SHOP,
        ...RECEIPTS,
        chat: ROUND_PRICES,
        number: 13,
        state: "running",
        name: "Round prices to 0.05",
        kind: "chat",
        chat_state: "stuck",
        last: NOW - 2_700,
        line: "Running the price tests again.",
      },
      ...GROUPED.snapshot.chats,
    ],
  },
};

export const CARD_DECLINES = "01J9ZQ3V7K8M2N4P6R8T0V2X30";
export const RETRY_TIMING = "01J9ZQ3V7K8M2N4P6R8T0V2X31";
export const CLOCK = "01J9ZQ3V7K8M2N4P6R8T0V2X32";
export const REFUNDS = "01J9ZQ3V7K8M2N4P6R8T0V2X33";
export const EURO = "01J9ZQ3V7K8M2N4P6R8T0V2X34";
export const ADDRESS = "01J9ZQ3V7K8M2N4P6R8T0V2X35";
export const POSTCODE = "01J9ZQ3V7K8M2N4P6R8T0V2X36";

/** One chat of `NESTED`: a task where it has a `parent`. */
const nested = (
  chat: string,
  parent: string | undefined,
  name: string,
  chat_state: string,
  ago: number,
  line: string,
  where = CHECKOUT,
): Chat => ({
  ...IN_SHOP,
  ...where,
  chat,
  ...(parent === undefined ? {} : { parent }),
  state: chat_state === "ended" ? "ended" : "running",
  ...(chat_state === "ended" ? {} : { run: `run-of-${chat}` }),
  name,
  kind: parent === undefined ? "chat" : "task",
  chat_state,
  last: NOW - ago,
  line,
});

/**
 * **A chat whose tasks started tasks, five levels in** (the phone design's "The whole tree"): one
 * that waits for you four levels in, one that failed, one done, and one that works in another
 * workspace than its chat.
 */
export const NESTED: Shown = {
  ...SHOWN,
  snapshot: {
    ...SHOWN.snapshot,
    projects: [{ project: SHOP, name: "shop" }],
    asks: [],
    finished: [],
    chats: [
      nested(ORDER_PAGE, undefined, "Order page", "waiting", 120, "Waiting for three tasks."),
      nested(TAX_ROUNDING, ORDER_PAGE, "Tax rounding", "needs", 60, "Asks how totals round."),
      nested(PAYMENT_TESTS, ORDER_PAGE, "Payment tests", "waiting", 240, "Split into three tasks."),
      nested(CARD_DECLINES, PAYMENT_TESTS, "Card declines", "working", 180, "Adding the cases."),
      nested(RETRY_TIMING, CARD_DECLINES, "Retry timing", "needs", 300, "Asks to run the suite."),
      nested(CLOCK, RETRY_TIMING, "Clock in tests", "working", 20, "Replacing the wall clock."),
      nested(REFUNDS, PAYMENT_TESTS, "Refund totals", "failed", 720, "Two tests still fail."),
      nested(EURO, PAYMENT_TESTS, "Receipts in euro", "ended", 1_200, "Receipts show euro."),
      nested(ADDRESS, ORDER_PAGE, "Address form", "working", 30, "Checking every width."),
      nested(POSTCODE, ADDRESS, "Postcode lookup", "working", 70, "Reading the cases.", RECEIPTS),
      nested(CART_TOTALS, undefined, "Cart totals", "idle", 1_080, "The totals match now."),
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

/** `GROUPED` with Order page in its run, so it takes messages. */
export const RUNNING: Shown = {
  ...GROUPED,
  snapshot: {
    ...GROUPED.snapshot,
    chats: GROUPED.snapshot.chats.map((one) =>
      one.chat === ORDER_PAGE
        ? { ...one, run: "r4", turn: "t9", persona: "steward", harness: "Claude Code" }
        : one,
    ),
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

/** Entries from the oldest, their ids from 1, `ago` seconds before {@link NOW}. */
const entries = (...said: [ago: number, kind: EntryKind][]): Entry[] =>
  said.map(([ago, kind], n) => ({ id: n + 1, at: NOW - ago, turn: 1, kind }));

/** What the footer's chat, now ended, was asked, did and said. */
export const FOOTER_TALK: readonly Entry[] = entries(
  [9_000, { asked: { text: "The footer contact link goes to a page that is gone. Fix it." } }],
  [8_900, { ran: { line: "grep -rn contact-us site", failed: false } }],
  [7_500, { ran: { line: "npm test", exit: 0, failed: false } }],
  [
    7_300,
    {
      answered: {
        text: [
          "The footer links are fixed.",
          "",
          "- `footer.html` pointed at the old contact page. It now opens `/contact`.",
          "- The phone number is a link, so a phone can call it.",
          "",
          "All 14 tests pass.",
        ].join("\n"),
      },
    },
  ],
);

/** A running chat with one entry of each kind: a message that waits, an ask answered and one
 *  open, a task done and one at work, a command that failed and an entry not shown. */
export const ORDER_TALK: readonly Entry[] = entries(
  [3_000, { asked: { text: "After payment, show a link to the receipt on the order page." } }],
  [2_950, { ran: { line: "grep -rn receipt src/order", exit: 0, failed: false } }],
  [2_940, { ran: { line: "npm test -- order", exit: 1, failed: true } }],
  [
    2_900,
    {
      answered: {
        text: "The order page has **no receipt** yet. I will add the link, and start a task for the payment tests.",
      },
    },
  ],
  [2_850, { task: { chat: 5, name: "Payment tests" } }],
  [
    2_840,
    {
      task: {
        chat: 31,
        name: "Receipt wording",
        ended: { outcome: "done", says: "The wording is agreed." },
      },
    },
  ],
  [1_800, { sent: { text: "Task Receipt wording reported.", by: "purlis", state: "delivered" } }],
  [1_700, { withheld: {} }],
  [900, { ask: { ask: "01JOLD", title: "Push the branch to origin", outcome: "Deny" } }],
  [120, { ask: { ask: INSTALL.ask, title: "Install @shop/receipts in the shop folder" } }],
  [
    60,
    {
      sent: {
        text: "Also show the receipt number next to the link.",
        by: "phone",
        state: "waiting",
      },
    },
  ],
);

/** `count` turns of a conversation: what was asked, a command, and what the chat answered. */
export const longTalk = (count: number): Entry[] =>
  Array.from({ length: count }, (_, n) => n + 1).flatMap((n) => {
    const at = NOW - (count - n + 1) * 60;
    const id = (n - 1) * 3;
    return [
      { id: id + 1, at, turn: n, kind: { asked: { text: `Check page ${n} of the shop` } } },
      { id: id + 2, at, turn: n, kind: { ran: { line: `npm test -- page-${n}`, failed: false } } },
      {
        id: id + 3,
        at,
        turn: n,
        kind: { answered: { text: `Page ${n} is right, and its tests pass.` } },
      },
    ];
  });

/** **A home's pages of `talk`** (protocol 1.5), as it cuts them: the newest `most` entries, those
 *  before one, or the oldest after one. `talk` is asked for each time, so a test can move it. */
export const pagesOf =
  (talk: () => readonly Entry[], most = 50): Home["conversation"] =>
  (_chat, page) => {
    const all = talk();
    const taken =
      page === undefined
        ? all.slice(-most)
        : "before" in page
          ? all.filter((one) => one.id < page.before).slice(-most)
          : all.filter((one) => one.id > page.after).slice(0, most);
    const [first] = taken;
    const older = first !== undefined && first.id > (all[0]?.id ?? 0);
    return Promise.resolve({
      masked: true,
      shown: {
        entries: taken,
        from_start: true,
        ...(older ? { earlier: first.id } : {}),
      },
    });
  };

const TALKS: Readonly<Record<string, readonly Entry[]>> = {
  [FOOTER]: FOOTER_TALK,
  [ORDER_PAGE]: ORDER_TALK,
};

const DONE: Acted = { class: "done", outcome: { done: {} } };

/** A home that answers everything, with `over` in place of what it would say. */
export const sampleHome = (over: Partial<Home> = {}): Home => ({
  act: () => Promise.resolve(DONE),
  report: () => Promise.resolve(REPORT),
  changes: () => Promise.resolve(CHANGES),
  conversation: (chat, page) => pagesOf(() => TALKS[chat] ?? [])(chat, page),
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
