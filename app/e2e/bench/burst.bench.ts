// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { nextLoad, scrollingLines, synchronizedFrame } from "../load.js";
import { roomForTwoPanes } from "../paneRoom.js";
import {
  CORPUS_BYTES,
  closeEverything,
  corpus,
  frame,
  frames,
  job,
  openTab,
  paneOf,
  ready,
  record,
  sleep,
  type,
  watchFrames,
} from "./window.js";

/**
 * One visible pane under a burst, and the moves a person makes between panes.
 *
 * Spec limits: 2 MB and 13 MB bursts never freeze the UI, and input and other panes stay
 * responsive · tab or pane switch ≤ 100 ms · a `?2026` animation stays ≥ 30 fps.
 */
describe("bursts and switches", () => {
  const results: Record<string, unknown> = {};

  before(ready);
  // Every test opens the sessions it needs: none may outlive it, least of all the animations,
  // which run for as long as anything lets them.
  afterEach(closeEverything);
  after(() => record("burst", results));

  const bursts: [string, number][] = [
    ["corpus once (132 KB)", 1],
    ["2 MB (corpus x16)", 16],
    ["13 MB (corpus x99)", 99],
  ];
  for (const [name, loops] of bursts) {
    it(`${name}: first byte to the sentinel painted, and the longest frame meanwhile`, async () => {
      const sentinel = `BURST-DONE-${loops}`;
      nextLoad(
        ["--corpus", corpus, "--loops", `${loops}`, "--wait-for-input"].concat([
          "--sentinel",
          sentinel,
          "--interactive",
        ]),
      );
      const { session } = await openTab();
      await frame(session);
      await sleep(500);

      await watchFrames();
      const painted = await job({
        kind: "painted",
        sentinel,
        bytes: CORPUS_BYTES * loops,
        type: "\r",
      });
      const drawn = await frames();

      const pane = await paneOf(session);
      results[name] = {
        ...painted,
        longestFrameGapMs: drawn.longestGapMs,
        framesPerSecond: drawn.framesPerSecond,
        columns: pane.columns,
        rows: pane.rows,
      };
    });
  }

  // L3's "other panes responsive": a pane on screen beside the burst, typed into while it lands.
  // The typing pane is opened in a tab of its own and moved beside the bursting one (placement
  // mode, #4764), as the pane switch below has it: this plane declares no harness, so Split
  // right asks for one and opens no pane (#8367). What is measured is the pane beside, not how
  // it got there.
  it("13 MB in one pane: typing in the pane beside it, and the longest frame", async () => {
    nextLoad(
      ["--corpus", corpus, "--loops", "99", "--wait-for-input"].concat([
        "--sentinel",
        "BESIDE-DONE",
        "--interactive",
      ]),
    );
    const { session: bursting, tab } = await openTab();
    nextLoad(["--synthetic", "4096", "--sentinel", "BESIDE-READY", "--interactive"]);
    const { session: typing } = await openTab();
    // Two panes side by side need the room a split does, or the drop beside is refused.
    await roomForTwoPanes();
    await job({ kind: "move beside", session: typing, tab });
    await frame(bursting);
    await sleep(500);

    const before = await paneOf(bursting);
    await watchFrames();
    await type(bursting, "\r");
    const keys = await job({ kind: "keystrokes", count: 20, session: typing });
    const drawn = await frames();
    const after = await paneOf(bursting);

    results["13 MB beside: keystrokes in the other pane"] = {
      ...keys,
      longestFrameGapMs: drawn.longestGapMs,
      // How much of the burst arrived while the typing went on: if the burst had already
      // finished, these keystrokes were not measured under it.
      burstCharactersArrivedDuringTyping: after.characters - before.characters,
    };
  });

  // A `?2026` animation, offered at 60 frames a second. xterm.js skips a render that falls
  // while a synchronized update is open, so how the frames arrive decides what is drawn:
  // A `?2026` animation, offered at 60 frames a second. xterm.js skips a render that falls
  // while a synchronized update is open, so how the repaints arrive decides what is drawn.
  // Each case says how big one repaint is, because that is what the writes carry.
  const animations: [string, () => { args: string[]; bytes: number }][] = [
    [
      // one repaint per write, as a harness drawing a frame writes it
      "a repaint written whole",
      () => {
        const frame = synchronizedFrame("small");
        return {
          args: ["--corpus", frame.path, "--chunk", `${frame.bytes}`, "--loops", "100000"],
          bytes: frame.bytes,
        };
      },
    ],
    [
      // a full screen with colour through it, still one write
      "a full-screen repaint written whole",
      () => {
        const frame = synchronizedFrame("full", { rows: 42, columns: 150, runs: 6 });
        return {
          args: ["--corpus", frame.path, "--chunk", `${frame.bytes}`, "--loops", "100000"],
          bytes: frame.bytes,
        };
      },
    ],
    [
      // repaints cut at 4 KB wherever they fall, with a pause in between, so a render lands
      // while an update is open
      "repaints split across writes, 16 ms apart",
      () => ({ args: ["--synthetic", "400000", "--loops", "1000"], bytes: 4096 }),
    ],
  ];
  for (const [name, output] of animations) {
    it(`${name}: how often the pane draws`, async () => {
      const load = output();
      nextLoad([...load.args, "--interval-ms", "16", "--wait-for-input"]);
      const { session } = await openTab();
      await frame(session);
      await sleep(500);
      await type(session, "\r");
      await sleep(1000);

      await watchFrames();
      const rate = await job({ kind: "draw rate", ms: 5000, session });
      const drawn = await frames();
      const pane = await paneOf(session);
      results[name] = {
        bytesPerWrite: load.bytes,
        ...rate,
        longestFrameGapMs: drawn.longestGapMs,
        // How much arrived per message: a repaint handed over in pieces is the case that
        // xterm.js skips renders for.
        charactersPerChunk: Math.round(pane.characters / Math.max(1, pane.chunks)),
      };
    });
  }

  it("tab switch: back to a light tab, and to one with its whole history", async () => {
    nextLoad(["--synthetic", "4096", "--sentinel", "LIGHT-TAB", "--interactive"]);
    const light = await openTab();

    const history = scrollingLines(6000);
    nextLoad(
      ["--corpus", history.path, "--wait-for-input", "--sentinel", "HEAVY-TAB"].concat([
        "--interactive",
      ]),
    );
    const heavy = await openTab();
    await frame(heavy.session);
    await sleep(500);
    await job({ kind: "painted", sentinel: "HEAVY-TAB", bytes: history.bytes, type: "\r" });

    nextLoad(["--synthetic", "4096", "--sentinel", "AWAY-TAB", "--interactive"]);
    const away = await openTab();

    const toLight: number[] = [];
    const toHeavy: number[] = [];
    for (let n = 0; n < 10; n++) {
      const l = await job<{ ms: number }>({
        kind: "switch",
        tab: light.tab,
        sentinel: "LIGHT-TAB",
      });
      toLight.push(l.ms);
      await job({ kind: "switch", tab: away.tab, sentinel: "AWAY-TAB" });
      const h = await job<{ ms: number }>({
        kind: "switch",
        tab: heavy.tab,
        sentinel: "HEAVY-TAB",
      });
      toHeavy.push(h.ms);
      await job({ kind: "switch", tab: away.tab, sentinel: "AWAY-TAB" });
    }
    results["tab switch to a light tab"] = summary(toLight);
    results["tab switch to a tab with 5000 lines of history"] = {
      ...summary(toHeavy),
      historyLinesWritten: 6000,
    };
  });

  // L2's other half (#8012): the keyboard moved between two panes of one tab, both on screen,
  // one light and one with its whole history, as the tab switch above has them. The pane with
  // the history is opened first, in a tab of its own, and given it; the light one is opened in
  // a tab of its own too and moved beside it (placement mode, #4764), so each switch is to one
  // from the other. Not split: this plane declares no harness, so Split right asks for one and
  // opens no pane (run 46358494406).
  it("pane switch: to a light pane, and to one with its whole history, in one tab", async () => {
    const history = scrollingLines(6000);
    nextLoad(
      ["--corpus", history.path, "--wait-for-input", "--sentinel", "HEAVY-PANE"].concat([
        "--interactive",
      ]),
    );
    const heavy = await openTab();
    await frame(heavy.session);
    await sleep(500);
    await job({ kind: "painted", sentinel: "HEAVY-PANE", bytes: history.bytes, type: "\r" });

    nextLoad(["--synthetic", "4096", "--sentinel", "LIGHT-PANE", "--interactive"]);
    const light = await openTab();
    // Two panes side by side need the room a split does, or the drop beside is refused.
    await roomForTwoPanes();
    await job({ kind: "move beside", session: light.session, tab: heavy.tab });

    const toLight: number[] = [];
    const toHeavy: number[] = [];
    for (let n = 0; n < 10; n++) {
      const h = await job<{ ms: number }>({ kind: "pane switch", session: heavy.session });
      toHeavy.push(h.ms);
      const l = await job<{ ms: number }>({ kind: "pane switch", session: light.session });
      toLight.push(l.ms);
    }
    results["pane switch to a light pane"] = summary(toLight);
    results["pane switch to a pane with 5000 lines of history"] = {
      ...summary(toHeavy),
      historyLinesWritten: 6000,
    };
  });

  // **Not measured** (#8367): the split command itself, which no budget names. A split asks for a
  // harness, always (`PlaneView`'s `ask`): in this plane, which declares none, the harness setup
  // tab (FR-29c, D-963-2), which opens no pane; in one that declares a harness, the picker, which
  // waits for a Start. No plane config makes a split open a pane without one of them, and timing
  // the picker's Start too would be another case (L14 times the picker's open). Until a split
  // can open a pane by itself, this has nothing of its own to time.
  it.skip("split: pressed until the new pane has painted", async () => {
    nextLoad(["--synthetic", "4096", "--sentinel", "SPLIT-FIRST", "--interactive"]);
    await openTab();

    const samples: number[] = [];
    for (let n = 0; n < 5; n++) {
      const sentinel = `SPLIT-${n}`;
      nextLoad(["--synthetic", "4096", "--sentinel", sentinel, "--interactive"]);
      const split = await job<{ ms: number }>({
        kind: "split",
        direction: n % 2 ? "Split down" : "Split right",
        sentinel,
      });
      samples.push(split.ms);
    }
    results["split, until the new pane has painted"] = summary(samples);
  });
});

function summary(samples: number[]) {
  const sorted = [...samples].sort((a, b) => a - b);
  return {
    samples: sorted.length,
    p50: sorted[Math.floor(sorted.length / 2)],
    worst: sorted[sorted.length - 1],
    samples_ms: samples,
  };
}
