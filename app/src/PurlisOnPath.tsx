// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import { commands } from "./bindings";
import { useSeenOnThisMachine, useUnseenOnThisMachine } from "./dismissals";
import { codeSpans } from "./PanelList";
import { Notice } from "./Notice";
import { canOffer, installOnPath, type OnPath, readOnPath, useOnPath } from "./terminalPath";
import { type RowIds, SettingRow } from "./settings/components";
import { Button } from "./ui/button/Button";

/** The cause the offer is seen by, once on this machine (`dismissals.ts`). */
export const NOT_IN_TERMINAL = "purlis-not-in-terminal";

export const ON_PATH_LABEL = "purlis in your terminal";
const INSTALL = "Install purlis command in PATH";
const TRY_AGAIN = "Press the button to try again.";

/** What the row says it does, as first run and Settings draw it. */
export const ON_PATH_HELP = (
  <>
    Run <code>purlis save</code> and the other commands in any terminal. macOS may ask for your
    password once you press this.
  </>
);

/** Where a terminal finds it, in place of the button. */
function Found({ at }: { at: string }) {
  return (
    <>
      On your PATH, at <code>{at}</code>.
    </>
  );
}

/** Whether the offer has been made here: from then on its answer is drawn, installed or not. One
 *  never made is not made by an install pressed elsewhere, as from the palette. */
function useOffered(state: OnPath): boolean {
  const [offered, setOffered] = useState(false);
  if (!offered && canOffer(state)) setOffered(true);
  return offered;
}

/** Why the last press put nothing there, and what to do. */
export const refusedWords = ({ refused }: OnPath): string | undefined =>
  refused === undefined ? undefined : `${refused} ${TRY_AGAIN}`;

/** The row's control: the button, or where `purlis` is. */
export function OnPathControl({ ids, state }: { ids: RowIds; state: OnPath }) {
  const { standing, trouble, busy } = state;
  const offers = standing !== undefined && standing.found === null && standing.unavailable === null;
  // The button goes once `purlis` is found: the keyboard goes to what says where.
  const pressed = useRef(false);
  const answer = useRef<HTMLDivElement>(null);
  const found = standing?.found ?? undefined;
  useEffect(() => {
    if (found === undefined || !pressed.current) return;
    pressed.current = false;
    if (document.activeElement === document.body) answer.current?.focus();
  }, [found]);
  return (
    <div role="group" aria-labelledby={ids.labelledBy} aria-describedby={ids.describedBy}>
      {offers && (
        <Button
          pending={busy}
          onPress={() => {
            pressed.current = true;
            void installOnPath();
          }}
        >
          {INSTALL}
        </Button>
      )}
      {/* Mounted whatever it says, so what the press comes to is announced. */}
      <div role="status" ref={answer} tabIndex={-1}>
        {standing === undefined ? (
          <p className="ui-setting-help ui-text-secondary">
            {trouble ?? "Reading where your terminal finds purlis…"}
          </p>
        ) : standing.found !== null ? (
          <p className="ui-setting-help ui-text-secondary">
            <Found at={standing.found} />
          </p>
        ) : standing.unavailable !== null ? (
          <p className="ui-setting-help ui-text-secondary">{codeSpans(standing.unavailable)}</p>
        ) : (
          busy && <p className="ui-setting-help ui-text-secondary">Waiting for macOS…</p>
        )}
      </div>
    </div>
  );
}

/**
 * **The offer on first run's last page** (#10582): the row Settings keeps, drawn only where no
 * terminal finds `purlis` and the window can put it there. Seeing it here is this machine's once,
 * so the Notices entry never follows it.
 */
export function PurlisOnPathRow() {
  const state = useOnPath();
  const { see } = useSeenOnThisMachine(NOT_IN_TERMINAL);
  useEffect(() => void readOnPath(), []);
  const shown = useOffered(state);
  useEffect(() => {
    if (shown) see();
  }, [shown, see]);
  if (!shown) return null;
  const refused = refusedWords(state);
  return (
    <SettingRow
      label={ON_PATH_LABEL}
      help={<>{ON_PATH_HELP} You can also do this later in Settings › You › This machine.</>}
      grouped
      error={refused === undefined ? undefined : [refused]}
      control={(ids) => <OnPathControl ids={ids} state={state} />}
    />
  );
}

/**
 * **The same offer on a machine already set up** (#10582), which will not see first run again: one
 * entry in Notices, until it is dismissed or a terminal finds `purlis`. Dismiss keeps it as seen
 * on this machine; no chat can set or clear that.
 */
export function PurlisOnPathNotice() {
  const state = useOnPath();
  const { seen, see } = useSeenOnThisMachine(NOT_IN_TERMINAL);
  const setUp = useSetUpBefore();
  const offered = useOffered(state);
  const owed = setUp && !seen && offered;
  const unseen = useUnseenOnThisMachine(NOT_IN_TERMINAL, owed);
  useEffect(() => {
    if (setUp && !seen) void readOnPath();
  }, [setUp, seen]);
  const at = state.standing?.found ?? undefined;
  // The install button goes once `purlis` is found: the keyboard goes to what is left to press.
  const pressed = useRef(false);
  useEffect(() => {
    if (at === undefined || !pressed.current) return;
    pressed.current = false;
    if (document.activeElement !== document.body) return;
    document.querySelector<HTMLElement>(`[data-cause="${NOT_IN_TERMINAL}"] button`)?.focus();
  }, [at]);
  if (!owed || unseen !== true) return null;
  if (at !== undefined)
    return (
      <Notice cause={NOT_IN_TERMINAL} label={ON_PATH_LABEL} onDismiss={see}>
        <p>
          <Found at={at} />
        </p>
      </Notice>
    );
  return (
    <Notice
      cause={NOT_IN_TERMINAL}
      label="purlis is not in your terminal"
      running={state.busy}
      fixes={[
        {
          label: INSTALL,
          onPress: () => {
            pressed.current = true;
            void installOnPath();
          },
          busy: state.busy,
        },
      ]}
      onDismiss={see}
    >
      <p>
        {state.busy
          ? "Waiting for macOS…"
          : (refusedWords(state) ?? (
              <>
                Your terminal does not find the <code>purlis</code> command. purlis can put it on
                your PATH.
              </>
            ))}
      </p>
    </Notice>
  );
}

/**
 * Whether this machine was set up before this window opened, asked once as it opens: it has been
 * through the guided steps, or it has recent projects and no kept place in them, being older than
 * they are. A first run under way is neither, whichever step it was quit at.
 */
function useSetUpBefore(): boolean {
  const [setUp, setSetUp] = useState(false);
  useEffect(() => {
    let current = true;
    void Promise.all([commands.onboardingProgress(), commands.recentPlanes()])
      .then(([place, recents]) => {
        if (!current || place.status !== "ok") return;
        const known = recents.status === "ok" && (recents.data?.planes.length ?? 0) > 0;
        setSetUp(place.data === null ? known : place.data.finished_once);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, []);
  return setUp;
}
