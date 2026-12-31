// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type WindowErrorSeen } from "./bindings";

/**
 * **An error the window did not catch becomes a Crash report, the panic's way** (#5690, spec
 * #5683).
 *
 * Every error thrown and not caught, and every promise rejected with nobody to handle it, is
 * handed to the core (`report_window_error`) as the window saw it. Whether it may go, what of it
 * goes and where are the core's to say: without the person's yes to Crash reports nothing
 * leaves, and what does is scrubbed as a panic is and listed in Settings › You › Reports.
 *
 * Each error is handed in once per watch: the core counts a repeat across launches, and a
 * window that throws on every frame should not ask it sixty times a second. A failed hand-in is
 * let go, never reported in turn.
 */

/** Errors of the browser's own, never of purlis's code. */
const NOT_OURS = [/^ResizeObserver loop/];

/** Hands `error` to the core, unless `handed` holds it already. */
function handIn(error: WindowErrorSeen, handed: Set<string>) {
  if (NOT_OURS.some((pattern) => pattern.test(error.message))) return;
  const key = JSON.stringify(error);
  if (handed.has(key)) return;
  handed.add(key);
  void commands.reportWindowError(error).catch(() => undefined);
}

/** The first script a stack names, with its line and column, as WebKit and Chromium write it. */
const FIRST_FRAME = /([a-z]+:\/\/[^\s()]+?):(\d+):(\d+)\)?$/m;

/** What the window's boundaries caught, for as long as it is open. */
const caught = new Set<string>();

/**
 * **An error a drawing boundary caught** (`DrawingBoundary.tsx`, #10944), handed in as one nobody
 * did: React does not send it to the window's `error` event. Where it was thrown is read from its
 * stack, which goes no further than here.
 */
export function reportCaughtError(error: unknown): void {
  const stack = error instanceof Error ? (error.stack ?? "") : "";
  const at = FIRST_FRAME.exec(stack);
  handIn(
    {
      name: error instanceof Error ? error.name : "Error",
      message: error instanceof Error ? error.message : String(error),
      source: at === null ? null : at[1],
      line: at === null ? null : Number(at[2]),
      column: at === null ? null : Number(at[3]),
      rejection: false,
    },
    caught,
  );
}

/** Hands each error `target` does not catch to the core, until the answer is called. */
export function watchWindowErrors(target: Window): () => void {
  const handed = new Set<string>();
  const thrown = (event: ErrorEvent) => {
    const error: unknown = event.error;
    handIn(
      {
        name: error instanceof Error ? error.name : "Error",
        message: error instanceof Error ? error.message : event.message,
        source: event.filename || null,
        line: event.lineno || null,
        column: event.colno || null,
        rejection: false,
      },
      handed,
    );
  };
  const rejected = (event: PromiseRejectionEvent) => {
    const reason: unknown = event.reason;
    handIn(
      {
        name: reason instanceof Error ? reason.name : "Rejection",
        message: reason instanceof Error ? reason.message : String(reason),
        source: null,
        line: null,
        column: null,
        rejection: true,
      },
      handed,
    );
  };
  target.addEventListener("error", thrown);
  target.addEventListener("unhandledrejection", rejected);
  return () => {
    target.removeEventListener("error", thrown);
    target.removeEventListener("unhandledrejection", rejected);
  };
}
