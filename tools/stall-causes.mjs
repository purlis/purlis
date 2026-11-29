// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **Each stall of the window named to its cause** (FS-W9, #7899, part of #7889).
//
// About half of the window's stall time on 2026-11-27 fell outside React's renders, and nothing
// said what it was. This reads a capture of a run and names each stall of 200 ms or longer to
// the cause that held it, with a reference into the capture, and counts the ones it cannot name
// apart, so none is hidden:
//
// - the window's slow log (`slow.jsonl`, `app/src/slowLog.ts`): what React's renders took of a
//   stall (`render_ms`), what the terminals took to parse what they were written
//   (`terminal_ms`), and whether a chat's pane mounted in it (the `pane-mount` mark);
// - and, when one is given, a timeline of the webview exported by hand from Web Inspector
//   (Timelines, Export): layout (style, layout, paint and compositing) and the collector, which
//   only the webview sees. The window stamps each stall it writes into the timeline
//   (`console.timeStamp`, labelled {@link STAMP} and the stall's `at`), so a stall is read from
//   the timeline at the very place the slow log says it was.
//
// Without a timeline, layout and the collector are not measured: a stall they held is counted
// as unattributed, and the reading says that they were not measured. A timeline that holds no
// layout record, or no record of the collector, has not measured that one either, and is read
// so, never as a run where it took nothing.
//
// **The export's shape is unverified against a real export.** It is read as WebKit's Web
// Inspector UI is believed to write one, not yet seen in a file:
// `{ recording: { records, markers } }`, each record with `type`, `eventType`, `startTime` and
// `endTime` in seconds, each timestamp marker with its label in `details`. The collector's
// event type is matched by its ending (`garbage-collected`), as the UI may prefix it. Until a
// timeline exported on the benchmark Mac has been read, a mismatch is fixed in `readTimeline`,
// and the reading's `notMeasured` says which cause a timeline did not show.
//
// What is printed is this code's names and numbers, never a chat's content or a tab's name.
//
//   node tools/stall-causes.mjs <slow.jsonl> [<timeline.json>]

import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

/** A gap between frames this long is a stall, as the slow log counts one (`slowLog.ts`). */
export const STALL_MS = 200;

/** How much of a stall's gap a cause must hold to be named its cause. */
export const NAMED_SHARE = 0.5;

/** The label each stall's stamp in a timeline starts with, followed by its `at` (`slowLog.ts`). */
export const STAMP = "purlis stall";

/** The causes a stall is named to, in the order they are told. */
export const CAUSES = ["pane mount", "react render", "xterm", "layout", "GC"];

/** Web Inspector's types of what costs layout: style, layout, paint and compositing alike. */
const LAYOUT = "timeline-record-type-layout";

/**
 * Web Inspector's record of a run of the collector: a script record whose event type ends so
 * (`garbage-collected`, or as the UI names it, `script-timeline-record-garbage-collected`).
 */
const SCRIPT = "timeline-record-type-script";
const COLLECTED = "garbage-collected";

/** A stall's stamp in a timeline: {@link STAMP} and the stall's `at`. */
const STAMPED = new RegExp(`^${STAMP} (\\d+)$`);

/**
 * The stalls of a slow log's `text`, oldest first: each a gap of {@link STALL_MS} or longer the
 * person could see (not `dark`), inside one of `phases` when they are given.
 *
 * @param phases `[{ name, from, to }]`, in ms since 1970, as `feltRows.ts` keeps them.
 */
export function stallsIn(text, phases) {
  const stalls = [];
  for (const line of text.split("\n")) {
    let row;
    try {
      row = JSON.parse(line);
    } catch {
      // A line cut short by a write in progress, or the empty one after the last newline.
      continue;
    }
    if (row?.kind !== "stall" || row.dark === true) continue;
    if (
      typeof row.at !== "number" ||
      typeof row.ms !== "number" ||
      row.ms < STALL_MS
    )
      continue;
    const phase = phases?.find(
      ({ from, to }) => from <= row.at && row.at <= to,
    );
    if (phases !== undefined && phase === undefined) continue;
    stalls.push({ ...row, phase: phase?.name });
  }
  return stalls;
}

/**
 * What a timeline Web Inspector exported holds of layout and the collector, and where the
 * window stamped each stall.
 *
 * @param json the file's text: `{ recording: { records, markers } }`, times in seconds.
 * @throws when it holds no recording, so a file of another kind is never read as one in which
 *   nothing happened.
 */
export function readTimeline(json) {
  const recording = JSON.parse(json)?.recording;
  if (!Array.isArray(recording?.records) || !Array.isArray(recording?.markers))
    throw new Error(
      "not a Web Inspector timeline: no recording with records and markers",
    );
  const stamps = new Map();
  for (const marker of recording.markers) {
    const label = typeof marker?.details === "string" ? marker.details : "";
    const at = STAMPED.exec(label)?.[1];
    if (at !== undefined && typeof marker.time === "number")
      stamps.set(Number(at), marker.time);
  }
  const spans = (keep) =>
    recording.records.flatMap((record, index) =>
      keep(record) &&
      typeof record.startTime === "number" &&
      typeof record.endTime === "number" &&
      record.endTime > record.startTime
        ? [{ index, start: record.startTime, end: record.endTime }]
        : [],
    );
  return {
    stamps,
    layout: spans((record) => record.type === LAYOUT),
    gc: spans(
      (record) =>
        record.type === SCRIPT &&
        typeof record.eventType === "string" &&
        record.eventType.endsWith(COLLECTED),
    ),
  };
}

/**
 * The ms of `[from, to]` (seconds) that `spans` held, and the records that held most of it. Each
 * span is clipped to the gap and overlapping ones are merged, so a record inside another (a
 * paint inside a layout, two records of the same work) counts its time once, and the whole is
 * never more than the gap.
 */
function within(spans, from, to) {
  const held = spans
    .map(({ index, start, end }) => ({
      index,
      start: Math.max(start, from),
      end: Math.min(end, to),
    }))
    .filter(({ start, end }) => end > start);
  let seconds = 0;
  let reached = -Infinity;
  for (const { start, end } of [...held].sort((a, b) => a.start - b.start)) {
    seconds += Math.max(0, end - Math.max(start, reached));
    reached = Math.max(reached, end);
  }
  return {
    ms: seconds * 1000,
    records: held
      .sort((a, b) => b.end - b.start - (a.end - a.start))
      .slice(0, 3)
      .map(({ index }) => index),
  };
}

/**
 * **One stall, named**: the cause that held it, and what each cause took of it.
 *
 * A stall a chat's pane mounted in is the pane mount's: what it cost is spread over React's
 * render, the terminal's setting up and layout, and is told beside it. Any other is named to the
 * cause that held at least {@link NAMED_SHARE} of its gap, and is unattributed (`cause` null)
 * when none did. Layout and the collector are measured only where the timeline has the stall's
 * stamp, and each only when the timeline holds records of it.
 */
export function nameStall(stall, timeline) {
  const shares = {
    "react render": stall.render_ms ?? 0,
    xterm: stall.terminal_ms ?? 0,
  };
  const ref = [`slow.jsonl stall at=${stall.at}`];
  const stamped = timeline?.stamps.get(stall.at);
  if (stamped !== undefined) {
    const from = stamped - stall.ms / 1000;
    const records = [];
    // A cause the timeline holds no record of was not measured: never read as 0.
    for (const [cause, spans] of [
      ["layout", timeline.layout],
      ["GC", timeline.gc],
    ]) {
      if (spans.length === 0) continue;
      const held = within(spans, from, stamped);
      shares[cause] = held.ms;
      records.push(...held.records);
    }
    ref.push(
      `timeline stamp at ${stamped.toFixed(3)} s` +
        (records.length > 0
          ? `, records ${records.map((index) => `#${index}`).join(" ")}`
          : ""),
    );
  }
  for (const cause of Object.keys(shares))
    shares[cause] = Math.round(shares[cause]);
  const mounted = (stall.marks ?? []).some(({ name }) => name === "pane-mount");
  const [largest, ms] = Object.entries(shares).sort((a, b) => b[1] - a[1])[0];
  const cause = mounted
    ? "pane mount"
    : ms >= stall.ms * NAMED_SHARE
      ? largest
      : null;
  return {
    at: stall.at,
    ms: stall.ms,
    phase: stall.phase,
    cause,
    shares,
    timeline: stamped !== undefined,
    ref: ref.join("; "),
  };
}

/**
 * **Every stall of a capture, named**: how many each cause held, how many none did, and each
 * stall with its reference.
 *
 * @param log the slow log's text.
 * @param options `phases`, the stretches of a run to read (all of it when left out), and
 *   `timeline`, a Web Inspector export's text.
 */
export function stallCauses(log, { phases, timeline } = {}) {
  const read = timeline === undefined ? undefined : readTimeline(timeline);
  const stalls = stallsIn(log, phases).map((stall) => nameStall(stall, read));
  const named = Object.fromEntries(CAUSES.map((cause) => [cause, 0]));
  for (const { cause } of stalls) if (cause !== null) named[cause] += 1;
  return {
    stalls: stalls.length,
    named,
    unattributed: stalls.filter(({ cause }) => cause === null).length,
    notMeasured: notMeasured(read, stalls),
    rows: stalls,
  };
}

/**
 * The causes not measured for some stall: layout and GC with no timeline, or for a stall it has
 * no stamp of, and each one a timeline holds no record of.
 */
function notMeasured(timeline, stalls) {
  if (!stalls.every(({ timeline }) => timeline)) return ["layout", "GC"];
  return [
    ...(timeline?.layout.length === 0 ? ["layout"] : []),
    ...(timeline?.gc.length === 0 ? ["GC"] : []),
  ];
}

/** The reading as a person reads it: the counts, then one line per stall. */
export function causeLines(result) {
  const lines = [
    `${result.stalls} stalls of ${STALL_MS} ms or longer`,
    ...CAUSES.map((cause) => `  ${cause}: ${result.named[cause]}`),
    `  unattributed: ${result.unattributed}`,
  ];
  const unstamped = result.rows.filter(({ timeline }) => !timeline).length;
  if (unstamped > 0)
    lines.push(
      `layout and GC not measured for ${unstamped} of them: no timeline stamp of theirs was given`,
    );
  else
    for (const cause of result.notMeasured)
      lines.push(
        `${cause} not measured: the timeline holds no ${cause} record (its export's shape is unverified)`,
      );
  for (const row of result.rows) {
    const shares = Object.entries(row.shares)
      .map(([cause, ms]) => `${cause} ${ms} ms`)
      .join(", ");
    const phase = row.phase === undefined ? "" : ` [${row.phase}]`;
    lines.push(
      `${row.ms} ms${phase}: ${row.cause ?? "unattributed"} (${shares}) ← ${row.ref}`,
    );
  }
  return lines;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [log, timeline] = process.argv.slice(2);
  if (log === undefined) {
    console.error(
      "usage: node tools/stall-causes.mjs <slow.jsonl> [<timeline.json>]",
    );
    process.exit(2);
  }
  const result = stallCauses(readFileSync(log, "utf8"), {
    timeline:
      timeline === undefined ? undefined : readFileSync(timeline, "utf8"),
  });
  for (const line of causeLines(result)) console.log(line);
}
