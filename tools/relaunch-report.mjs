// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// What the relaunch test (`tools/relaunch.mjs`) reads and how it reports, apart from the script
// so that it can be tested: `relaunch.mjs` runs the app the moment it is imported.

import { ANSI, escapeData, escapeProperty, redacted } from "./e2e-annotations.mjs";

/** How much of what a check saw one annotation keeps: its head and its end. */
export const DETAIL_CHARS = 600;

/** GitHub's own limit on error annotations in one step. */
const PER_STEP = 10;

/**
 * The lines in `text` that are finished, a newline after each.
 *
 * The stand-in harness writes one line per time it is started, and the line runs to some 190 KB
 * (the settings the app hands a chat), written in more than one piece. A read between two pieces
 * sees a line's head without the `--resume` at its end; counted as a start, it ended a launch
 * before the line was whole, and the check on it failed (#2183). The newline is written last, so
 * a line that has one is whole.
 */
export function linesWritten(text) {
  const lines = text.split("\n");
  lines.pop();
  return lines.filter(Boolean);
}

/**
 * A record of the steps one launch went through and when each began, so a launch that failed
 * says which step it was in and which took the time. `now` is the clock, in ms.
 */
export function stepTimer(now = Date.now) {
  const steps = [];
  let stopped;
  return {
    /** Begins `name`, which ends the step before it; nothing, once the timer is stopped. */
    step(name) {
      if (stopped !== undefined) return;
      steps.push({ name, at: now() });
    },
    /** The step begun last, if any. */
    current() {
      return steps.at(-1)?.name;
    },
    /** Ends the last step: the launch is over, and a summary read later says how long it took. */
    stop() {
      stopped ??= now();
    },
    /** Each step and its seconds, the last one's counted to when the timer stopped, or to now. */
    summary() {
      if (steps.length === 0) return "no step started";
      const until = stopped ?? now();
      return steps
        .map(({ name, at }, index) => {
          const end = steps[index + 1]?.at ?? until;
          return `${name} ${((end - at) / 1000).toFixed(1)} s`;
        })
        .join(", ");
    },
  };
}

/**
 * `text` without colour codes, each line that looks like it holds a secret replaced. What the
 * annotations and the job log both write out of what a check saw (#2382), so the two cannot
 * drift. The colour codes go first: the shapes start at a word boundary, and the `m` that ends a
 * code joins a token's head to it, so a token in colour would slip past.
 */
export function redactedLines(text) {
  return String(text).replace(ANSI, "").split("\n").map(redacted).join("\n");
}

/**
 * A check's line in the job log: its words, then what it saw, redacted. Uncut, unlike an
 * annotation, since the log has the room. The words are this script's own, so a secret on the
 * first line of what it saw replaces that, and the line still says which check failed.
 */
export function checkLine(what, ok, detail = "") {
  return `${ok ? "ok  " : "FAIL"} ${what}${detail ? ` — ${redactedLines(detail)}` : ""}`;
}

/**
 * **The other copies of the app at `app` still running**, from a listing of
 * `ps -A -o pid=,ppid=,command=`, the one at `own` left out: each as `pid N (parent P): command`.
 *
 * What a launch that never came up is told (#8344). On 2026-11-30 three launches in a row stopped
 * at "building" for their whole patience, before `setup`, and nothing said what else was running.
 * The app's single-instance socket is one name in `/tmp` for every copy of the build, so a copy an
 * earlier launch left behind is the first thing to rule out.
 */
export function othersOfTheApp(listed, app, own) {
  return String(listed)
    .split("\n")
    .map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/))
    .filter(
      (found) =>
        found &&
        Number(found[1]) !== own &&
        (found[3] === app || found[3].startsWith(`${app} `)),
    )
    .map((found) => `pid ${found[1]} (parent ${found[2]}): ${found[3]}`);
}

/** What a run that threw prints to stderr: its stack, or what it threw, redacted. */
export function stopLine(error) {
  return redactedLines(error?.stack ?? error);
}

/** `detail` cut to DETAIL_CHARS around an ellipsis, its head and its end kept. */
function cut(detail) {
  if (detail.length <= DETAIL_CHARS) return detail;
  const half = Math.floor((DETAIL_CHARS - 1) / 2);
  return `${detail.slice(0, half)}…${detail.slice(detail.length - half)}`;
}

/**
 * The `::error` lines for the relaunch test's failed checks, read through the checks API like the
 * scenario tests' (`tools/e2e-annotations.mjs`): the job's log alone is not enough, and on macOS a
 * script that exits at once can cut its own last lines short (#2183).
 *
 * @param failures `{ launch, what, detail, steps }`: which launch, the check's words, what it saw,
 *   and the launch's steps with their times (`stepTimer().summary()`).
 */
export function annotations(failures) {
  const lines = failures.slice(0, PER_STEP).map(({ launch, what, detail, steps }) => {
    const title = ["relaunch", launch, what].filter(Boolean).join(" › ");
    // Redacted before it is cut: a secret the cut went through would be a fragment too short for
    // the shapes to know.
    const saw = cut(redactedLines(detail ?? ""));
    const message = [saw, steps ? `steps: ${steps}` : ""].filter(Boolean).join("\n\n");
    return `::error title=${escapeProperty(title)}::${escapeData(message || "failed")}`;
  });
  const rest = failures.length - lines.length;
  if (rest > 0) {
    lines.push(
      `::notice title=+${rest} more failed relaunch checks::${escapeData(
        `${rest} more failed; ${failures.length} in all. The first ${lines.length} are annotated.`,
      )}`,
    );
  }
  return lines;
}
