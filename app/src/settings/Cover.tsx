// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { chatLogId } from "../actions";
import type { PlaneId } from "../bindings";
import { askToOpenChatLog, BlockedMarkers, type BlockedMarkersHeld } from "../blockedMarkers";
import { ReadOnlyMendable, ReadOnlySaid, useReadOnly } from "../ReadOnlyLine";
import { inAChat, inAnEditor, SETTINGS_COVER } from "../keys/contexts";
import { Button } from "../ui/button/Button";
import { Select } from "../ui/select/Select";
import type { Level } from "./groups";
import { openOverSettings } from "./entryGate";
import { leaveSettingsFor } from "./leaving";
import { SettingsTab } from "./SettingsTab";

/**
 * **Swallows Esc until the key is let go**, after an Esc closed Settings: the keyboard goes back
 * to the work, often a chat's terminal, and a held key's repeats would land there and interrupt
 * the chat's turn. Heard first, on the window, so nothing under it hears them.
 */
function holdEscapeUntilLetGo(): void {
  const swallow = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const letGo = (event: KeyboardEvent) => {
    if (event.key === "Escape") stop();
  };
  const stop = () => {
    window.removeEventListener("keydown", swallow, true);
    window.removeEventListener("keyup", letGo, true);
    window.removeEventListener("blur", stop);
  };
  window.addEventListener("keydown", swallow, true);
  window.addEventListener("keyup", letGo, true);
  // A key let go in another window is never heard here.
  window.addEventListener("blur", stop);
}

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
 * Esc; T3 makes it a ladder). A held Esc closes one thing: its repeats close nothing, and once it
 * closed Settings the work hears no Esc until the key is let go. Nor does an Esc that ends a
 * composition close it.
 */
export function SettingsCover({
  plane,
  projectName,
  workspace,
  workspaces,
  onWorkspaceChange,
  level,
  onLevelChange,
  onDone,
  note,
  said,
}: {
  /** The target project, the window's front one; none with no project open. */
  plane?: PlaneId;
  /** What the person calls the target project: the header and the level labels name it. */
  projectName?: string;
  /** The workspace at the Workspace level. */
  workspace?: string;
  /** **Every workspace of the target project**, pinned or not, which the Workspace level's
   *  select offers (spec #9987 § Targeting). */
  workspaces?: readonly string[];
  /** The Workspace select picked `to`. */
  onWorkspaceChange?: (to: string) => void;
  level: Level;
  onLevelChange: (level: Level) => void;
  onDone: () => void;
  /** **Why it shows another target than the one asked for** (#10004, spec #9987 § Edge
   *  states): a workspace removed, or a project with no workspace. Drawn in its head. */
  note?: ReactNode;
  /** What an action taken in Settings answered (story 51), drawn in its head. */
  said?: ReactNode;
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
      if (event.key === "Escape") overAtStart = openOverSettings(own.current);
    };
    const after = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || overAtStart) return;
      // A held Esc's repeats close nothing (what the first one closed is gone), and an Esc that
      // ends a composition is the input method's.
      if (event.repeat || event.isComposing) return;
      const on = event.target;
      if (inAnEditor(on) || inAChat(on) || (on instanceof Element && on.closest(".xterm"))) return;
      holdEscapeUntilLetGo();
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
          {...{ [SETTINGS_COVER]: plane === undefined ? "welcome" : "work" }}
        >
          <header className="view-head">
            <h2>{SETTINGS_TITLE}</h2>
            <p data-testid="settings-editing" className="ui-text-secondary">
              {editedBy(level, projectName ?? plane ?? "", workspace)}
            </p>
            {level === "workspace" && workspace !== undefined && workspaces !== undefined && (
              // Outside the page it changes, which is drawn afresh for each workspace, so the
              // select keeps the keyboard through a pick.
              <Select
                aria-label="Workspace"
                size="sm"
                value={workspace}
                options={workspaces.map((one) => ({ value: one, label: one }))}
                onValueChange={(to) => onWorkspaceChange?.(to)}
              />
            )}
            <Button onPress={onDone}>Done</Button>
            {note}
            {said}
          </header>
          <div className="view-body">
            <ForTheTarget plane={plane}>
              <SettingsTab
                key={editing}
                plane={plane}
                workspace={workspace}
                level={level}
                onLevelChange={onLevelChange}
                projectName={projectName}
              />
            </ForTheTarget>
          </div>
        </section>
      </div>
    </div>
  );
}

/**
 * **What the header says Settings edits** (spec #9987 story 28): the level, and what a change at
 * it applies to.
 */
function editedBy(level: Level, project: string, workspace?: string): string {
  if (level === "project") return `Project · ${project}`;
  if (level === "workspace") return `Workspace · ${workspace ?? ""} in ${project}`;
  return "You · This machine, every project";
}

/**
 * **What a project view lent Settings, lent by the cover for its target** (#10012, spec #9987 §
 * Window state): Settings is drawn by the window, outside every project view, so the target's
 * read-only state (its sentence, and whether Edit as TOML still mends its manifest) and the way
 * to a chat's log are given here. "Open the chat log" leaves Settings: it closes first, and the
 * log opens in the target project once it has settled (`leaving.ts`). With no project open,
 * nothing is lent.
 */
function ForTheTarget({ plane, children }: { plane?: PlaneId; children: ReactNode }) {
  if (plane === undefined) return <>{children}</>;
  return <ForTheProject plane={plane}>{children}</ForTheProject>;
}

function ForTheProject({ plane, children }: { plane: PlaneId; children: ReactNode }) {
  const readOnly = useReadOnly(plane);
  const markers = useMemo<BlockedMarkersHeld>(
    () => ({
      of: () => undefined,
      open: (session, filter = "blocks") =>
        leaveSettingsFor({
          plane,
          row: chatLogId(session),
          go: () => askToOpenChatLog(plane, session, filter),
        }),
    }),
    [plane],
  );
  return (
    <ReadOnlySaid.Provider value={readOnly?.sentence}>
      <ReadOnlyMendable.Provider value={readOnly?.mendable === true}>
        <BlockedMarkers.Provider value={markers}>{children}</BlockedMarkers.Provider>
      </ReadOnlyMendable.Provider>
    </ReadOnlySaid.Provider>
  );
}
