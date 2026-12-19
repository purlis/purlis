// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef } from "react";
import type { PlaneId } from "../bindings";
import { aModalIsUp, inAChat, inAnEditor, SETTINGS_COVER } from "../keys/contexts";
import { Button } from "../ui/button/Button";
import type { Level } from "./groups";
import { SettingsTab } from "./SettingsTab";

/** What Settings is called, in its heading and as the region it is. */
export const SETTINGS_TITLE = "Settings";

/**
 * **Settings, covering the window** (#10011, spec #9987 § Shape): drawn by the window over
 * everything but the title bar and the project rail, while every project view is told it is not
 * in front (the kept-behind path, `projectShown.tsx`), so the work under it is out of the
 * document, still running, and comes back as it was on Done. With no project open it is the
 * Welcome's Settings, the same, at You.
 *
 * A labelled region with a heading and Done, never a focus trap (story 81). **Keyed by what the
 * level edits** (§ Window state): nothing at You, the project at Project, the project and the
 * workspace at Workspace. So a retarget that changes what is edited draws it afresh and a late
 * answer lands nowhere, and a rail press at You keeps its scroll, filter and typed text.
 *
 * **Esc closes it** only when nothing is open over the window and the keystroke is not in an
 * editor (the raw TOML) or a terminal (the inline sign-in), and nothing it landed in took it
 * first (the search box clears itself): Esc alone never loses a draft or a sign-in (T1's minimal
 * Esc; T3 makes it a ladder).
 */
export function SettingsCover({
  plane,
  workspace,
  level,
  onLevelChange,
  onDone,
}: {
  /** The target project, the window's front one; none with no project open. */
  plane?: PlaneId;
  /** The workspace at the Workspace level. */
  workspace?: string;
  level: Level;
  onLevelChange: (level: Level) => void;
  onDone: () => void;
}) {
  const own = useRef<HTMLElement>(null);
  const done = useRef(onDone);
  useEffect(() => {
    done.current = onDone;
  });
  useEffect(() => {
    // Whether something was open over the window as the key went down: looked at before anything
    // it lands in closes on it, or the Esc that closed a select would close Settings too.
    let overAtStart = false;
    const before = (event: KeyboardEvent) => {
      if (event.key === "Escape") overAtStart = openOver(own.current);
    };
    const after = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || overAtStart) return;
      const on = event.target;
      if (inAnEditor(on) || inAChat(on) || (on instanceof Element && on.closest(".xterm")))
        return;
      done.current();
    };
    window.addEventListener("keydown", before, true);
    window.addEventListener("keydown", after);
    return () => {
      window.removeEventListener("keydown", before, true);
      window.removeEventListener("keydown", after);
    };
  }, []);
  const editing =
    level === "you" ? "you" : level === "project" ? `${plane}` : `${plane}\u0000${workspace}`;
  return (
    <div className="body">
      <div className="panes">
        <section
          ref={own}
          className="view-pane"
          aria-label={SETTINGS_TITLE}
          {...{ [SETTINGS_COVER]: "" }}
        >
          <header className="view-head">
            <h2>{SETTINGS_TITLE}</h2>
            <Button onPress={onDone}>Done</Button>
          </header>
          <div className="view-body">
            <SettingsTab
              key={editing}
              plane={plane}
              workspace={workspace}
              level={level}
              onLevelChange={onLevelChange}
            />
          </div>
        </section>
      </div>
    </div>
  );
}

/** Whether a dialog, a menu or a list is open over the window, outside Settings' own element. */
function openOver(cover: Element | null): boolean {
  if (aModalIsUp()) return true;
  return [
    ...document.querySelectorAll('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]'),
  ].some((one) => cover === null || !cover.contains(one));
}
