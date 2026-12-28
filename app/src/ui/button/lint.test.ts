// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The button family's lint** (`lint.js` beside this file, #2904): what it refuses and what it
 * lets through, on code a screen would really write.
 */
import { ESLint } from "eslint";
import { describe, expect, it } from "vitest";
import { stillOff } from "../../../eslint.ui-rules.js";
import { rules, tester } from "../lint.testkit";

tester.run("purlis/button-family", rules["button-family"], {
  valid: [
    { code: `<Button variant="primary" className="notice-go">Go</Button>` },
    { code: `<div className="answer">x</div>` },
    { code: `<li className="ui-row">x</li>` },
  ],
  invalid: [
    {
      code: `<button className="ui-button">Save</button>`,
      errors: [{ messageId: "raw" }, { messageId: "oldClass" }],
    },
    {
      code: `<Button className="ui-button-primary">Save</Button>`,
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: "<a className={`go ${on ? 'ui-button-ghost' : ''}`}>Go</a>",
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: `<div className={clsx("x", on && "ui-button-sm")}>Go</div>`,
      errors: [{ messageId: "oldClass" }],
    },
    {
      code: `<div className={["ui-button-row", "x"].join(" ")}>Go</div>`,
      errors: [{ messageId: "oldClass" }],
    },
    // An action drawn by hand is an error now the button family has moved.
    { code: `<button onClick={go}>Delete</button>`, errors: [{ messageId: "raw" }] },
    {
      code: `<button className="tab-close" onClick={go}>×</button>`,
      errors: [{ messageId: "raw" }],
    },
    // No role or class lets a raw button through any more (#2930), not even a family's own.
    { code: `<button role="tab" aria-selected>Chats</button>`, errors: [{ messageId: "raw" }] },
    {
      code: `<button className={clsx("ui-tabs-control closer", { keeps })}>×</button>`,
      errors: [{ messageId: "raw" }],
    },
    { code: `<button className="bare">x</button>`, errors: [{ messageId: "raw" }] },
    { code: `<button className="closer">×</button>`, errors: [{ messageId: "raw" }] },
  ],
});

tester.run("purlis/button-at-work", rules["button-at-work"], {
  valid: [
    { code: `<Button pending={busy} pendingSays="Pushing…" onPress={push}>Push</Button>` },
    { code: `<Button unavailable={busy} onPress={cancel}>Cancel</Button>` },
    { code: `<Button isDisabled={name === ""} onPress={add}>Add</Button>` },
    // What a function in the expression does is not what disables the button.
    { code: `<Button isDisabled={rows.some((row) => row.busy)} onPress={add}>Add</Button>` },
    // Another element's own busy state is no button's.
    { code: `<p aria-busy="true">Reading…</p>` },
    { code: `<Row aria-disabled={busy}>x</Row>` },
  ],
  invalid: [
    {
      code: `<Button aria-busy={busy} aria-disabled={busy || undefined}>Allow</Button>`,
      errors: [{ messageId: "byHand" }, { messageId: "byHand" }],
    },
    {
      code: `<IconButton icon={<Send />} aria-label="Send" aria-disabled={empty} />`,
      errors: [{ messageId: "byHand", data: { name: "aria-disabled" } }],
    },
    {
      code: `<Button isDisabled={busy} onPress={push}>Push the branch</Button>`,
      errors: [{ messageId: "disabled", data: { name: "busy" } }],
    },
    {
      code: `<Button isDisabled={now.busy || name.trim() === ""}>Add</Button>`,
      errors: [{ messageId: "disabled" }],
    },
    { code: `<Button isDisabled={!saving}>Save</Button>`, errors: [{ messageId: "disabled" }] },
  ],
});

/** The most files `button-at-work` may still be off in: lowered as files move, never raised. */
const STILL_TO_MOVE = 85;

describe("the files purlis/button-at-work is still off in (#10789)", () => {
  it("are no more than were left at the last move, so no file joins them", () => {
    expect(stillOff["button-at-work"].length).toBeLessThanOrEqual(STILL_TO_MOVE);
  });

  it("each still has something to move, so the list only shrinks", async () => {
    const files: string[] = stillOff["button-at-work"];
    const eslint = new ESLint({
      cwd: process.cwd(),
      overrideConfig: { rules: { "purlis/button-at-work": "error" } },
      ruleFilter: ({ ruleId }) => ruleId === "purlis/button-at-work",
    });
    const read = await eslint.lintFiles(files);
    const moved = read.filter(
      (one) => !one.messages.some(({ ruleId }) => ruleId === "purlis/button-at-work"),
    );
    expect(moved.map((one) => one.filePath)).toEqual([]);
    expect(read).toHaveLength(files.length);
  }, 60_000);
});
