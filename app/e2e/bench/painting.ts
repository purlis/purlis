// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { noFramesSaid, type Painting } from "../drawn.js";

/**
 * **The window bench measures a window that paints frames** (#7737), and asks who is in front only
 * when it paints none.
 *
 * A measurement needs the window to be drawn: WebKit paints no frame for a window that is covered,
 * and a job waiting for one waits forever. Being LaunchServices' front app is only a proxy for
 * that, and on the benchmark Mac the proxy said no while the window painted every frame: in run
 * 46311226246 the paint check before every spec (`drawn.ts`, `theWindowPaintsFrames`) passed, and
 * then each spec failed in its before-all hook because `lsappinfo` named no app in front at all,
 * before activation and after. So the window is asked whether it paints. Only when it paints
 * nothing is it brought forward (`tools/front-window.mjs`, best effort) and asked again; a window
 * that still paints nothing is refused with the paint check's cause, and with what bringing it
 * forward said, the app that was in front among it.
 *
 * @param painted what the window paints in the next moment (`framesPainted`).
 * @param bringForward brings it forward and answers how (`bringToFront`), or throws saying why not.
 * @returns how the window came to be painting, for nothing but a log line.
 */
export async function paintingWindow({
  painted,
  bringForward,
}: {
  painted: () => Promise<Painting>;
  bringForward: () => Promise<string>;
}): Promise<string> {
  if (noFramesSaid(await painted()) === undefined) return "it paints frames";
  let how: string | undefined;
  let why = "";
  try {
    how = said(await bringForward());
  } catch (error) {
    why = error instanceof Error ? error.message : String(error);
  }
  const still = noFramesSaid(await painted());
  if (how === undefined) {
    // Frames are what a measurement needs, so a window that paints by now is measured, whatever
    // LaunchServices or System Events said.
    if (still === undefined) return `it paints frames, though bringing it forward failed: ${why}`;
    throw new Error(`${still}. Asked to come forward, it could not: ${why}`);
  }
  if (still === undefined) return `it paints frames once ${how}`;
  throw new Error(`${still}. Asked to come forward, ${how}, and still painted nothing`);
}

/** `bringToFront`'s answer as the rest of a sentence about the window. */
function said(how: string): string {
  return how === "activated itself" ? "it activated itself" : `it was ${how}`;
}
