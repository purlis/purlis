// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { chatLogId } from "../actions";
import type { PlaneId } from "../bindings";
import { askToOpenChatLog, BlockedMarkers, type BlockedMarkersHeld } from "../blockedMarkers";
import { ReadOnlyMendable, ReadOnlySaid, useReadOnly } from "../ReadOnlyLine";
import { inAChat, inAnEditor, SETTINGS_COVER } from "../keys/contexts";
import { handSaid, type Hand } from "../NeedsYou";
import { DrawingBoundary, DrawingBroke } from "../DrawingBoundary";
import { Button } from "../ui/button/Button";
import { Select } from "../ui/select/Select";
import type { Level } from "./groups";
import { SETTINGS_HEADING } from "./entering";
import { openOverSettings } from "./entryGate";
import { leaveSettingsFor } from "./leaving";
import { SettingsTab } from "./SettingsTab";
import { SignInsHeld } from "./SignInsHeld";
import { StepBackHeld, useStepBackHolder } from "./stepBack";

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
 * **Esc is a ladder** (#10000, spec #9987 § Keys and focus), one rung a press: an open dialog,
 * menu or list closes; the inline sign-in terminal keeps Esc; a field holding text not yet added
 * clears it (each such field takes the key, as the Add form does); the raw editor is put away,
 * its draft kept; the filter is cleared; and only then does Settings close. So Esc alone never
 * loses a draft or a sign-in. A held Esc takes one rung: its repeats do nothing, and once it
 * closed Settings the work hears no Esc until the key is let go. Nor does an Esc that ends a
 * composition do anything.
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
  hand,
  back,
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
  /** What the needs-you hand counts (`NeedsYou.tsx`): said aloud as it changes. */
  hand?: Hand;
  /** **Back to the chat this way in came from** (#10002), while that chat is open: its words
   *  ("Back to ‹chat›", with "in ‹project›" across projects) and what its press does. */
  back?: { label: string; onBack: () => void };
}) {
  const own = useRef<HTMLElement>(null);
  const workspaceNamed = useId();
  const { stepBackRef, hold } = useStepBackHolder();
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
      // The inline terminal keeps Esc, as a chat's does.
      if (inAChat(on) || (on instanceof Element && on.closest(".xterm"))) return;
      // The level's rungs: the raw editor put away, then the filter cleared.
      if (stepBackRef.current?.(inAnEditor(on)) === true) {
        event.preventDefault();
        return;
      }
      // Any other editor's Esc is its own.
      if (inAnEditor(on)) return;
      holdEscapeUntilLetGo();
      done.current();
    };
    window.addEventListener("keydown", before, true);
    window.addEventListener("keydown", after);
    return () => {
      window.removeEventListener("keydown", before, true);
      window.removeEventListener("keydown", after);
    };
  }, [stepBackRef]);
  /**
   * **The hand's count, said aloud as it changes** (#10000, spec #9987 story 44): the question
   * band that would say an arriving question is not drawn while Settings covers the work, so a
   * screen reader hears the hand's new count instead. Nothing is said for the count Settings was
   * shown with, nor for another project's after a retarget. Set as React keeps a value from
   * the last draw.
   */
  const handNow = hand?.count ?? 0;
  const [handAt, setHandAt] = useState({ plane, count: handNow });
  const [handNews, setHandNews] = useState("");
  if (handAt.plane !== plane || handAt.count !== handNow) {
    setHandAt({ plane, count: handNow });
    // Another project's count, after a retarget, is no arrival: what was said for the project
    // before is cleared, so the same words after a later change are said again.
    setHandNews(
      handAt.plane !== plane
        ? ""
        : handNow > 0
          ? handSaid(handNow, hand?.chats)
          : "Nothing waits on you",
    );
  }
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
            {/* Where the keyboard lands on a way in that names no setting (story 81). */}
            <h2 tabIndex={-1} {...{ [SETTINGS_HEADING]: "" }}>
              {SETTINGS_TITLE}
            </h2>
            <p data-testid="settings-editing" className="ui-text-secondary">
              {editedBy(level, projectName ?? plane ?? "", workspace)}
            </p>
            {level === "workspace" && workspace !== undefined && workspaces !== undefined && (
              // Outside the page it changes, which is drawn afresh for each workspace, so the
              // select keeps the keyboard through a pick.
              <>
                {/* Named by an element of its own: with an `aria-label`, React Aria names the
                    button by itself too, which can be read as the workspace said twice (#10161). */}
                <span id={workspaceNamed} hidden>
                  Workspace
                </span>
                <Select
                  aria-labelledby={workspaceNamed}
                  size="sm"
                  value={workspace}
                  options={workspaces.map((one) => ({ value: one, label: one }))}
                  onValueChange={(to) => onWorkspaceChange?.(to)}
                />
              </>
            )}
            {back !== undefined && <Button onPress={back.onBack}>{back.label}</Button>}
            <Button onPress={onDone}>Done</Button>
            {note}
            {said}
            {/* No name of its own: a named live region may be read out by its name, not the
                count it says. */}
            <p className="sr-only" role="status" aria-live="polite" data-part="hand-news">
              {handNews}
            </p>
          </header>
          <div className="view-body">
            <StepBackHeld.Provider value={hold}>
              {/* A pool's sign-in outlives its page, until Settings is left (#10005). */}
              <SignInsHeld plane={plane}>
                <ForTheTarget plane={plane}>
                  {/* Its head, with Done, is outside the boundary, so there is a way back (#10944). */}
                  <DrawingBoundary
                    of={editing}
                    instead={(again, landing) => (
                      <DrawingBroke what="settings" onAgain={again} landing={landing} />
                    )}
                  >
                    <SettingsTab
                      key={editing}
                      plane={plane}
                      workspace={workspace}
                      level={level}
                      onLevelChange={onLevelChange}
                      projectName={projectName}
                    />
                  </DrawingBoundary>
                </ForTheTarget>
              </SignInsHeld>
            </StepBackHeld.Provider>
          </div>
        </section>
      </div>
    </div>
  );
}

/**
 * **What the header says Settings edits** (spec #9987 story 28): the level and its target. You has
 * no target: that it is this machine, in every project, is said once, beside the level switcher
 * (#10161; ADR 0137 as amended 2026-12-22).
 */
function editedBy(level: Level, project: string, workspace?: string): string {
  if (level === "project") return `Project · ${project}`;
  if (level === "workspace") return `Workspace · ${workspace ?? ""} in ${project}`;
  return "You";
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
