// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { browser } from "@wdio/globals";
import { nextLoad } from "../load.js";
import { arm, job, openTab, panes, ready, record, sleep } from "./window.js";

/**
 * Many panes on screen at once, which is where the WebGL arm can run out: WebKit gives a page
 * a limited number of WebGL contexts (research §5.1). Every pane still has to draw.
 *
 * Each new shell opens in a tab of its own and is moved beside the biggest pane of the first
 * tab (placement mode, #4764), so the panes stay big enough to draw a terminal, and it records
 * how many it reached: a pane that never paints, or a drop the window refuses, ends the count
 * instead of the run. Not split: this plane declares no harness, so Split right asks for one
 * and opens no pane (#8367). What is measured is the panes on screen, not how they got there,
 * so no time per pane is recorded.
 */
const VISIBLE = 20;

describe(`${VISIBLE} panes on screen at once`, () => {
  const results: Record<string, unknown> = {};

  before(ready);
  after(() => record("panes", results));

  it("places panes until there are that many, and says what each is drawing with", async () => {
    await browser.setWindowSize(1600, 1000);
    nextLoad(["--synthetic", "4096", "--sentinel", "PANE-0", "--interactive"]);
    const { tab } = await openTab();

    let placed = 0;
    let trouble: string | undefined;
    for (let n = 1; n < VISIBLE && !trouble; n++) {
      // Read before the new tab comes forward: every pane drawn now is the first tab's.
      const biggest = (await panes()).reduce((one, other) =>
        other.columns * other.rows > one.columns * one.rows ? other : one,
      );
      nextLoad(["--synthetic", "4096", "--sentinel", `PANE-${n}`, "--interactive"]);
      try {
        const { session } = await openTab();
        await job({
          kind: "move beside",
          session,
          // Named for its first pane at top left (#5342), which no drop right or below moves.
          tab,
          beside: biggest.session,
          // A cell is about twice as tall as it is wide.
          place: biggest.columns > biggest.rows * 2 ? "right" : "bottom",
        });
        placed += 1;
      } catch (err) {
        trouble = String(err);
      }
    }
    await sleep(2000);

    const all = await panes();
    results["panes on screen at once"] = {
      arm,
      asked: VISIBLE,
      panesThatDrew: placed + 1,
      stoppedBecause: trouble,
      drawingWithTheArm: all.filter((one) => one.active).length,
      fellBack: all.filter((one) => !one.active).map((one) => one.trouble),
      everyPaneWasSentOutput: all.every((one) => one.characters > 0),
      smallest: all.reduce((one, other) =>
        other.columns * other.rows < one.columns * one.rows ? other : one,
      ),
    };
  });
});
