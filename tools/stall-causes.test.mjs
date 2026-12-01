// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { causeLines, readTimeline, stallCauses } from "./stall-causes.mjs";

// Every fixture here is made by hand: a real slow log or timeline is the person's, and private.

/** A stall row as the window writes it (`app/src/slowLog.ts`), with what a test says of it. */
function stall(
  at,
  ms,
  { render = 0, terminal = 0, marks = [], dark = false } = {},
) {
  return JSON.stringify({
    kind: "stall",
    ms,
    at,
    window: "main",
    hot: 20,
    front: "a tab's name",
    opening: false,
    dark,
    render_ms: render,
    terminal_ms: terminal,
    react: [],
    events: [],
    listeners: [],
    answers: [],
    marks: marks.map((name) => ({ name, n: 1 })),
  });
}

const log = (...lines) => `${lines.join("\n")}\n`;

/**
 * A timeline as Web Inspector exports one: records and markers, times in seconds since the
 * recording's own start. `stamps` are the window's, `{ at, time }`.
 */
function timeline({
  stamps = [],
  layout = [],
  gc = [],
  other = [],
  gcEvent = "garbage-collected",
}) {
  const span =
    (type, eventType) =>
    ([startTime, endTime]) => ({ type, eventType, startTime, endTime });
  return JSON.stringify({
    version: 1,
    type: "timeline",
    recording: {
      displayName: "Timeline Recording 1",
      records: [
        ...layout.map(span("timeline-record-type-layout", "layout")),
        ...gc.map(span("timeline-record-type-script", gcEvent)),
        ...other.map(span("timeline-record-type-script", "timer-fired")),
      ],
      markers: stamps.map(({ at, time }) => ({
        time,
        type: "timeline-marker-type-timestamp",
        details: `purlis stall ${at}`,
      })),
    },
  });
}

describe("from the slow log alone", () => {
  test("a stall a chat's pane mounted in is the pane mount's, whatever else held it", () => {
    const result = stallCauses(
      log(stall(1, 400, { render: 300, marks: ["pane-mount", "tab-switch"] })),
    );
    assert.equal(result.rows[0].cause, "pane mount");
    assert.deepEqual(result.rows[0].shares, { "react render": 300, xterm: 0 });
  });

  test("a stall is named to what held at least half of it: React's render or the terminals' parse", () => {
    const result = stallCauses(
      log(
        stall(1, 400, { render: 200, terminal: 50 }),
        stall(2, 400, { render: 20, terminal: 250 }),
      ),
    );
    assert.deepEqual(
      result.rows.map(({ cause }) => cause),
      ["react render", "xterm"],
    );
  });

  test("one nothing measured held half of is unattributed, and counted so", () => {
    const result = stallCauses(
      log(
        stall(1, 400, { render: 150, terminal: 49 }),
        stall(2, 300, { terminal: 150 }),
      ),
    );
    assert.deepEqual(
      result.rows.map(({ cause }) => cause),
      [null, "xterm"],
    );
    assert.equal(result.unattributed, 1);
    assert.equal(result.named.xterm, 1);
  });

  test("says layout and GC were not measured, and never names a stall to them", () => {
    const result = stallCauses(log(stall(1, 400)));
    assert.deepEqual(result.notMeasured, ["layout", "GC"]);
    assert.equal(result.named.layout + result.named.GC, 0);
    assert.match(
      causeLines(result).join("\n"),
      /layout and GC not measured for 1 of them/,
    );
  });

  test("reads only the stalls the person could see, of 200 ms or longer, inside the phases asked for", () => {
    const text = log(
      stall(1_000, 400),
      stall(2_000, 400, { dark: true }),
      stall(3_000, 199),
      '{"kind":"answer","command":"plane_sidebar","ms":1200,"at":3500,"hot":3}',
      stall(4_000, 400),
      '{"kind":"stall","ms":5',
    );
    const phases = [
      { name: "L11", from: 0, to: 3_500 },
      { name: "L12 and L13", from: 3_900, to: 4_100 },
    ];
    const result = stallCauses(text, { phases });
    assert.deepEqual(
      result.rows.map(({ at, phase }) => [at, phase]),
      [
        [1_000, "L11"],
        [4_000, "L12 and L13"],
      ],
    );
    assert.equal(
      stallCauses(text, { phases: [{ name: "L14", from: 5_000, to: 6_000 }] })
        .stalls,
      0,
    );
  });

  test("gives each stall's reference into the log, and never a tab's name", () => {
    const lines = causeLines(
      stallCauses(log(stall(1_793_000_000_456, 400, { terminal: 300 }))),
    );
    assert.ok(
      lines.some((line) =>
        line.includes(
          "xterm (react render 0 ms, xterm 300 ms) ← slow.jsonl stall at=1793000000456",
        ),
      ),
    );
    assert.ok(!lines.join("\n").includes("a tab's name"));
  });
});

describe("with a timeline of the webview", () => {
  const at = 1_793_000_000_000;

  test("layout and GC are read inside the stall's gap, ending at its stamp, and the larger names it", () => {
    const result = stallCauses(
      log(stall(at, 400, { render: 50 }), stall(at + 1, 300)),
      {
        timeline: timeline({
          stamps: [
            { at, time: 10 },
            { at: at + 1, time: 20 },
          ],
          // 9.6 s to 10 s is the first stall: 250 ms of layout inside it, 100 ms left outside.
          layout: [
            [9.5, 9.75],
            [9.9, 10],
          ],
          gc: [[19.75, 19.95]],
          other: [[9.6, 10]],
        }),
      },
    );
    assert.deepEqual(
      result.rows.map(({ cause, shares }) => [cause, shares]),
      [
        ["layout", { "react render": 50, xterm: 0, layout: 250, GC: 0 }],
        ["GC", { "react render": 0, xterm: 0, layout: 0, GC: 200 }],
      ],
    );
    assert.deepEqual(result.notMeasured, []);
    assert.match(
      result.rows[0].ref,
      /^slow\.jsonl stall at=1793000000000; timeline stamp at 10\.000 s, records #0 #1$/,
    );
  });

  test("a stall the timeline has no stamp of is read from the log alone, and said so", () => {
    const result = stallCauses(log(stall(at, 400), stall(at + 1, 400)), {
      timeline: timeline({ stamps: [{ at, time: 10 }], layout: [[9.6, 10]] }),
    });
    assert.deepEqual(
      result.rows.map(({ cause, timeline }) => [cause, timeline]),
      [
        ["layout", true],
        [null, false],
      ],
    );
    assert.deepEqual(result.notMeasured, ["layout", "GC"]);
  });

  test("the collector's records are read by the ending of their event type, as the UI may prefix it", () => {
    const result = stallCauses(log(stall(at, 400)), {
      timeline: timeline({
        stamps: [{ at, time: 10 }],
        layout: [[1, 2]],
        gc: [[9.7, 10]],
        gcEvent: "script-timeline-record-garbage-collected",
      }),
    });
    assert.equal(result.rows[0].cause, "GC");
    assert.equal(result.rows[0].shares.GC, 300);
  });

  test("a timeline with no layout record, or none of the collector, has not measured it, and says so", () => {
    const noLayout = stallCauses(log(stall(at, 400)), {
      timeline: timeline({ stamps: [{ at, time: 10 }], gc: [[1, 2]] }),
    });
    assert.deepEqual(noLayout.notMeasured, ["layout"]);
    assert.deepEqual(noLayout.rows[0].shares, {
      "react render": 0,
      xterm: 0,
      GC: 0,
    });
    assert.match(
      causeLines(noLayout).join("\n"),
      /layout not measured: the timeline holds no layout record/,
    );

    const neither = stallCauses(log(stall(at, 400)), {
      timeline: timeline({ stamps: [{ at, time: 10 }], other: [[9.6, 10]] }),
    });
    assert.deepEqual(neither.notMeasured, ["layout", "GC"]);
    assert.ok(!("layout" in neither.rows[0].shares));
    assert.ok(!("GC" in neither.rows[0].shares));
    assert.match(causeLines(neither).join("\n"), /GC not measured/);
  });

  test("records that overlap count their time once, and never more than the gap", () => {
    const result = stallCauses(log(stall(at, 400)), {
      timeline: timeline({
        stamps: [{ at, time: 10 }],
        // Two records over the same 400 ms, a third inside them, and one past both ends.
        layout: [
          [9.6, 10],
          [9.6, 10],
          [9.7, 9.8],
        ],
        gc: [[9, 11]],
      }),
    });
    assert.equal(result.rows[0].shares.layout, 400);
    assert.equal(result.rows[0].shares.GC, 400);
  });

  test("a file that is not a Web Inspector timeline is refused, never read as one where nothing happened", () => {
    assert.throws(
      () => readTimeline('{"traceEvents":[]}'),
      /not a Web Inspector timeline/,
    );
  });
});
