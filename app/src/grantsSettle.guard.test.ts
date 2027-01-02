// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";
import type { AskSource } from "./bindings";

/**
 * **Every row that grants waits to settle** (#11015, ADR 0097, #1695): a press on something drawn
 * or moved just now answers nothing, so a quick second click never lands on what took its place.
 * The held forge acts' rows were drawn without it, and no test said so.
 *
 * Two readings, each naming the file that breaks the rule:
 *
 * - **by the kind of ask**: each kind the core can send names the file that draws its row in
 *   Asks, and that file uses `useSettledPlace`. A kind the core adds fails `tsc` here until
 *   someone says where it is drawn;
 * - **by the look of a grant**: a file that draws a button of the `grants` variant, or one marked
 *   `allows` for the guard, asks a settle guard, or is in {@link NOT_ROWS} with why.
 *
 * Read as text, so it holds that a file has the guard, not that each press asks it: that is
 * `Inbox.guard.window.test.tsx`'s, `HeldActsSettle.test.tsx`'s and `UnderNoticeSettle.test.tsx`'s,
 * by pressing, `settings/Phones.test.tsx`'s for `settings/olderChats.tsx`, `UnderLineSettle.test.tsx`'s
 * for what a Notice draws under its line, and `heldUpPress.settle.test.tsx`'s for a press the page
 * came to late.
 *
 * And **no guard reads a clock of its own for the press** (#11194): each file that measures with
 * `SETTLE_MS` asks `pressBegan()`, and takes the settle time from nothing else.
 */

const SRC = join(process.cwd(), "src");

const ROW = "InboxAsks.tsx";

/** The file that draws each kind of ask's row in Asks. */
const DRAWN_IN = {
  permission: ROW,
  dispatch: ROW,
  "sandbox-host": ROW,
  "sandbox-write": ROW,
  "sandbox-local": ROW,
  "workspace-removal": ROW,
  "proposed-change": ROW,
  "runner-write": ROW,
  "runner-dispatch": ROW,
  "pool-move": ROW,
  terminal: ROW,
  question: ROW,
  "task-question": ROW,
  "sign-in": ROW,
  "sandbox-only": ROW,
  "old-harness-plugins": ROW,
  signing: ROW,
  "pool-setup": ROW,
  browser: ROW,
  "browser-needs-you": ROW,
  "browser-site": ROW,
  "browser-login": ROW,
  "secret-fill": ROW,
  vault: ROW,
  "pool-login": ROW,
  "pool-tool": ROW,
  secret: ROW,
  "run-grant": ROW,
  "sandbox-expects": ROW,
  "persona-allow": ROW,
  confirmation: ROW,
  budget: ROW,
  looping: ROW,
  "merge-hold": ROW,
  "trust-clone": ROW,
  "trust-clones": ROW,
  "let-chat-push": ROW,
  "held-act": "HeldActAsks.tsx",
  "pass-on": ROW,
} as const satisfies Record<AskSource, string>;

const DIALOG =
  "an answer of a dialog the person opened: it opens on Cancel, and Return never grants";
const SETTINGS = "a setting on a page the person opened, not an ask that comes and goes";
const TAB = "the one answer of a tab the person opened to read it, with nothing listed above it";
const FAMILY = "the component family's own code: whoever draws a grant with it asks the guard";

/** Each file that draws a grant and asks no settle guard, with why. */
const NOT_ROWS: Record<string, string> = {
  "ApproveExtension.tsx": DIALOG,
  "ArtifactLinks.tsx": DIALOG,
  "ArtifactRegenerate.tsx": DIALOG,
  "RestartWithoutSandbox.tsx": DIALOG,
  "VaultTab.tsx": DIALOG,
  "settings/PairPhone.tsx": DIALOG,
  "settings/ShowPhonesAgain.tsx": DIALOG,
  "PrerequisiteDialog.tsx": "a raised alert, whose family holds its answers (`RaisedAlert.tsx`)",
  "ArtifactQueries.tsx": TAB,
  "ArtifactTab.tsx": TAB,
  "ProposedChangeTab.tsx": TAB,
  "RunnerWriteTab.tsx": TAB,
  "settings/DispatchGrants.tsx": SETTINGS,
  "settings/NetworkLists.tsx": SETTINGS,
  "settings/phones.tsx": SETTINGS,
  "settings/sandbox.tsx": SETTINGS,
  "settings/teamPolicy.tsx": SETTINGS,
  "SecretAskNotice.tsx": "drawn by a row or a form that takes its answers, and asks its own guard",
  "ui/button/Button.tsx": FAMILY,
  "ui/dialog/Dialog.tsx": FAMILY,
  "ui/review-page/ReviewPage.tsx": FAMILY,
};

/** `text` without its comments, which name the guard and the variant freely. */
const code = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");

/** Whether `text` draws an answer that grants: by its variant, or by the guard's mark. */
export const drawsAGrant = (text: string) =>
  /"grants"/.test(code(text)) || /className=[^\n]*\ballows\b/.test(code(text));

/** Whether `text` asks a settle guard: the hook, or the one handed to it. */
export const asksTheGuard = (text: string) =>
  /\b(useSettledPlace|useNoticeSettle)\b[^;\n]*\(|\bmayAct\b|\bSETTLE_MS\b/.test(code(text));

function files(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path);
    return /\.tsx$/.test(entry.name) && !/\.(test|stories|testkit)\.tsx$/.test(entry.name)
      ? [path]
      : [];
  });
}

/** The lines of `text` that compare how long something stood with the settle time. */
const measures = (text: string) =>
  code(text)
    .split("\n")
    .filter((line) => /[<>]=? (SETTLE_MS|settleMs)\b/.test(line))
    .map((line) => line.trim());

const noticeSettle = () =>
  // When a band last held something, which is no press's time.
  readFileSync(join(SRC, "noticeSettle.ts"), "utf8").replace(
    "now - kept.emptiedAt < SETTLE_MS",
    "",
  );

const sources = () =>
  files(SRC).map((path) => ({ file: relative(SRC, path), text: readFileSync(path, "utf8") }));

describe("every row that grants waits to settle (#11015)", () => {
  it("tells a row with the guard from one that only names it", () => {
    const row = `<Button className="allows" onPress={onPress}>Yes</Button>`;
    expect(drawsAGrant(row)).toBe(true);
    expect(drawsAGrant(`<Button variant={on ? "grants" : "secondary"} />`)).toBe(true);
    expect(drawsAGrant(`// "grants"\n<Button>Go to chat</Button>`)).toBe(false);
    expect(asksTheGuard(`/** See \`useSettledPlace\`. */\n${row}`)).toBe(false);
    expect(asksTheGuard(`const { tooSoon } = useSettledPlace<HTMLElement>(here);\n${row}`)).toBe(
      true,
    );
  });

  it("holds for every kind of ask's row in Asks", () => {
    const without = Object.entries(DRAWN_IN)
      .filter(
        ([, file]) => !/useSettledPlace<\w+>\(/.test(code(readFileSync(join(SRC, file), "utf8"))),
      )
      .map(([kind, file]) => `${kind}: its row in ${file} does not use useSettledPlace`);
    expect(without).toEqual([]);
  });

  it("counts every press from when it was made, by the one place that says so (#11194)", () => {
    const ownClock = [...sources(), { file: "noticeSettle.ts", text: noticeSettle() }]
      .filter(({ text }) => measures(text).some((one) => !/pressBegan\(\) - /.test(one)))
      .map(({ file }) => file);
    expect(ownClock).toEqual([]);
    // It reads what it says it does: each guard there is, and one with a clock of its own.
    expect(sources().filter(({ text }) => measures(text).length > 0).length).toBeGreaterThan(7);
    const own = "if (performance.now() - drawn.at < SETTLE_MS) return;";
    expect(measures(own)).toEqual([own]);
  });

  it("holds for every file that draws a grant, but those listed with why", () => {
    const unguarded = sources()
      .filter(({ text }) => drawsAGrant(text) && !asksTheGuard(text))
      .map(({ file }) => file);
    // Exactly: a new one fails until it asks the guard, and one that now does is crossed off.
    expect(unguarded.sort()).toEqual(Object.keys(NOT_ROWS).sort());
  });
});
