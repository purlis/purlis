// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";
import { type CliOnPath, commands } from "./bindings";

/**
 * **Whether a terminal finds `purlis`, and the press that puts it there** (#10582), one for the
 * window: first run's row, Settings' and the Notices entry draw the same answer, and a press made
 * in one is not lost when that one goes while macOS's password dialog is open.
 */
export type OnPath = {
  /** What the core answered last; `undefined` until it has. */
  standing: CliOnPath | undefined;
  /** Why it could not be read, in the core's words. */
  trouble: string | undefined;
  /** The install is running: macOS may be asking for the password. */
  busy: boolean;
  /** Why the last press put nothing there, in the core's words. */
  refused: string | undefined;
};

const START: OnPath = {
  standing: undefined,
  trouble: undefined,
  busy: false,
  refused: undefined,
};

let now: OnPath = START;
const listeners = new Set<() => void>();

function set(change: Partial<OnPath>) {
  now = { ...now, ...change };
  for (const one of listeners) one();
}

/** Asks the core again. A core that answers nothing leaves the standing unknown. */
export async function readOnPath(): Promise<void> {
  const said = await commands
    .cliOnPath()
    .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  if (said.status === "error") set({ trouble: said.error });
  else set({ standing: said.data ?? undefined, trouble: undefined });
}

type Installed = { status: "ok"; data: string } | { status: "error"; error: string };

let installing: Promise<Installed> | undefined;

/** Puts `purlis` on PATH, on the person's press: the only way the password dialog opens. A press
 *  while one is under way gets that one's answer, so two dialogs are never asked for. */
export function installOnPath(): Promise<Installed> {
  installing ??= (async () => {
    set({ busy: true, refused: undefined });
    const said: Installed = await commands
      .installCliOnPath()
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    if (said.status === "ok") await readOnPath();
    set({ busy: false, refused: said.status === "error" ? said.error : undefined });
    installing = undefined;
    return said;
  })();
  return installing;
}

/** Whether there is an offer to make: no terminal finds `purlis`, and the window can fix that. */
export const canOffer = ({ standing }: OnPath): boolean =>
  standing !== undefined && standing.found === null && standing.unavailable === null;

export function useOnPath(): OnPath {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => now,
  );
}

/** For tests and stories: a window that has asked nothing and pressed nothing. */
export function forgetOnPath(): void {
  installing = undefined;
  now = START;
}
