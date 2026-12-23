// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useLayoutEffect } from "react";
import type { PlaneId } from "./bindings";
import { drawThemeFor, drawYourTheme, readYourThemeAhead } from "./Extensions";

/** What the project in front says of the theme the window draws, and whether Settings shows. */
export type WindowThemeAt = {
  /** The project in front, if any. */
  inFront: PlaneId | undefined;
  /** The workspace it is on, if it is on one. */
  workspace: string | undefined;
  /** What it has on there (`extensionsOn.ts`), `undefined` until it has said. */
  on: ReadonlySet<string> | undefined;
  /** Why that could not be read, if it could not (#4822). */
  unread: string | undefined;
  /** What it picked there (`projectTheme.ts`): `null` for nothing, `undefined` until it has said. */
  pick: string | null | undefined;
  /** Whether the launch is still putting its projects back. */
  restoring: boolean;
  /** Whether Settings covers the window. */
  settingsShows: boolean;
};

/**
 * **The theme the window draws** (charter-app#253, #273, #281): the project and workspace in
 * front's, once they have said what they have on and what they picked, and every approved
 * extension's with no project in front, which is what the window drew before projects had a say
 * (ADR 0048). A project or workspace switch redraws it, and `theme.onDrawn` hands it to every
 * terminal on screen (#216). **Not while the launch is still putting its projects back**: the
 * first frame drew the levels of the project it opens on (#2602), and drawing the window with no
 * project in front meanwhile would repaint it twice.
 *
 * **While Settings shows, the window is drawn in your own theme** (#10007, spec #9987 § Theme,
 * story 27), title bar and rail included, as it is with no project in front: a project's theme
 * can never disguise a setting. The Theme and Appearance groups preview a level's theme in their
 * own cards, over anything drawn here until the hover ends. Leaving Settings draws the project's
 * again. Why the project's extensions could not be read stays said meanwhile.
 *
 * **Settings is never painted in the project's theme first** (#10250): yours is read ahead while
 * the project is at work, and drawn before the commit that shows Settings is painted. **Nor is
 * the project painted in yours as Settings goes** (#10262): its theme is asked in the same way,
 * before the commit that leaves is painted, and drawn then wherever it is drawn without the core.
 */
export function useWindowTheme({
  inFront,
  workspace,
  on,
  unread,
  pick,
  restoring,
  settingsShows,
}: WindowThemeAt): void {
  useLayoutEffect(() => {
    if (!settingsShows) return;
    void drawYourTheme(
      inFront !== undefined && on === undefined && unread !== undefined && pick !== undefined
        ? { plane: inFront, pick, why: unread }
        : undefined,
    );
  }, [inFront, on, unread, pick, settingsShows]);
  // In a layout effect too, so leaving Settings never paints the project with your theme under
  // its own tint, which is drawn before the paint (#10262).
  useLayoutEffect(() => {
    if (settingsShows) return;
    if (inFront === undefined) {
      if (!restoring) void drawThemeFor("every");
      return;
    }
    if (pick === undefined || (on === undefined && unread === undefined)) return;
    if (on !== undefined) void drawThemeFor(on, pick, { plane: inFront, workspace });
    else void drawThemeFor(NONE_ON, pick, { plane: inFront, workspace }, unread);
    readYourThemeAhead();
  }, [inFront, on, unread, pick, workspace, restoring, settingsShows]);
}

/** None of a project's extensions, for a theme asked while what it has on could not be read
 *  (#4822): one set, so the draw is not asked again on every render. */
const NONE_ON: ReadonlySet<string> = new Set();
