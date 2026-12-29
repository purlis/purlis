// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type WindowErrorSeen } from "./bindings";
import { hearDrawErrors } from "./DrawEdge";

/**
 * **An error the window did not catch becomes a Crash report, the panic's way** (#5690, spec
 * #5683).
 *
 * Every error thrown and not caught (in an event handler, a timer), every promise rejected with
 * nobody to handle it, and every error an edge of the window held while drawing (`DrawEdge.tsx`,
 * #10944) is handed to the core (`report_window_error`) as the window saw it. Whether it may go, what of it
 * goes and where are the core's to say: without the person's yes to Crash reports nothing
 * leaves, and what does is scrubbed as a panic is and listed in Settings › You › Reports.
 *
 * Each error is handed in once per watch: the core counts a repeat across launches, and a
 * window that throws on every frame should not ask it sixty times a second. A failed hand-in is
 * let go, never reported in turn.
 */

/** Errors of the browser's own, never of purlis's code. */
const NOT_OURS = [/^ResizeObserver loop/];

/** Where `error` was thrown: the script, line and column of the first frame of its stack, as
 *  WebKit (`draw@url:1:2`) and Chromium (`at draw (url:1:2)`) write one. Nothing else of the
 *  stack is read, so nothing else is sent. */
function thrownAt(error: unknown): Pick<WindowErrorSeen, "source" | "line" | "column"> {
  const frame =
    error instanceof Error
      ? /([a-z][a-z0-9+.-]*:\/\/[^\s()@]+?):(\d+):(\d+)\)?$/im.exec(error.stack ?? "")
      : null;
  return frame === null
    ? { source: null, line: null, column: null }
    : { source: frame[1], line: Number(frame[2]), column: Number(frame[3]) };
}

/** Hands each error `target` does not catch to the core, until the answer is called. */
export function watchWindowErrors(target: Window): () => void {
  const handed = new Set<string>();
  const handIn = (error: WindowErrorSeen) => {
    if (NOT_OURS.some((pattern) => pattern.test(error.message))) return;
    const key = JSON.stringify(error);
    if (handed.has(key)) return;
    handed.add(key);
    void commands.reportWindowError(error).catch(() => undefined);
  };
  const thrown = (event: ErrorEvent) => {
    const error: unknown = event.error;
    handIn({
      name: error instanceof Error ? error.name : "Error",
      message: error instanceof Error ? error.message : event.message,
      source: event.filename || null,
      line: event.lineno || null,
      column: event.colno || null,
      rejection: false,
    });
  };
  const rejected = (event: PromiseRejectionEvent) => {
    const reason: unknown = event.reason;
    handIn({
      name: reason instanceof Error ? reason.name : "Rejection",
      message: reason instanceof Error ? reason.message : String(reason),
      source: null,
      line: null,
      column: null,
      rejection: true,
    });
  };
  // One an edge held while drawing (#10944), which React keeps from the `error` event: the same
  // facts, its place read off its stack as the browser reads an event's.
  const held = (error: unknown) =>
    handIn({
      name: error instanceof Error ? error.name : "Error",
      message: error instanceof Error ? error.message : String(error),
      ...thrownAt(error),
      rejection: false,
    });
  target.addEventListener("error", thrown);
  target.addEventListener("unhandledrejection", rejected);
  const deaf = hearDrawErrors(held);
  return () => {
    deaf();
    target.removeEventListener("error", thrown);
    target.removeEventListener("unhandledrejection", rejected);
  };
}
