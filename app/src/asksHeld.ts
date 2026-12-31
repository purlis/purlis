// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The asks of each project, held outside React** (#11108), beside what its chats are doing
 * (`chatState.ts`) and read the same way: each reader takes its own share and is drawn again only
 * when that share changes, so a new ask draws the count, the list and the pane that show it, and
 * neither the window nor the project's view.
 *
 * **Told at once, never at the next frame**: an ask is what the person is waited on for, and a
 * hidden window, whose Dock badge counts it, draws no frame.
 *
 * `asks.ts` fills it: what is held is the registry's last whole list, and no copy is kept.
 */
import { createContext, useCallback } from "react";
import { useSyncExternalStoreWithSelector } from "use-sync-external-store/with-selector";
import type { PlaneId, Shown } from "./bindings";
import { nowStore, type NowStore } from "./nowStore";
import type { PromptStore } from "./permissionAsks";
import { useInFront } from "./projectShown";
import {
  standingOf,
  waitingOnYou,
  type QuestionsHeld,
  type QuestionStanding,
} from "./taskQuestions";

/** Each project's asks, by its id. A project not here has not been read yet. */
export type AsksByProject = Readonly<Record<string, QuestionsHeld>>;
export type AskStore = NowStore<AsksByProject>;

/** One project's asks, in the store that holds them. */
export type AsksOf = { readonly store: AskStore; readonly plane: PlaneId };

/** What a view drawn with no registry reads: nothing read yet, never moving. */
export const NO_ASK_STORE: AskStore = nowStore<AsksByProject>({});

/**
 * **One reader's share of a project's asks**, and a re-render only when it changes.
 *
 * `select` is the same function from one draw to the next (at the module, or in a `useCallback`):
 * a new one is asked again, and a view that sets state as it draws would be handed a new share on
 * each pass, and never end.
 *
 * Read inside a project's view, it holds still while the project is behind (`useInFront`).
 */
export function useAsksSelect<T>(
  { store, plane }: AsksOf,
  select: (held: QuestionsHeld | undefined) => T,
  same: (one: T, other: T) => boolean = Object.is,
): T {
  const share = useCallback((all: AsksByProject) => select(all[plane]), [plane, select]);
  const { subscribe, held } = useInFront(store);
  return useSyncExternalStoreWithSelector(subscribe, held, held, share, same);
}

/** The asks that wait on the person, whole: nothing before the first read. */
export const asksOf = (held: QuestionsHeld | undefined): readonly Shown[] | undefined => held?.asks;

/** The asks to remove a workspace, which its chip in the title bar shows (#3652). */
export const removalsOf = (held: QuestionsHeld | undefined): readonly Shown[] | undefined =>
  held?.asks.filter((ask) => ask.answer.via === "workspace-removal");

/** The personas whose Allow is asked. */
export const personasAskedOf = (held: QuestionsHeld | undefined): readonly string[] | undefined =>
  held?.asks.flatMap((ask) => (ask.answer.via === "persona-allow" ? [ask.answer.persona] : []));

const NONE: readonly Shown[] = [];

/** The window-only asks no chat waits on, each on its chat's finish row (T1-42, R-329). */
export const onFinishRowsOf = (held: QuestionsHeld | undefined): readonly Shown[] =>
  held?.on_finish_rows ?? NONE;

/** Where each task's question stands, by the task's session: what its row in the list is told.
 *  A plain record, since `dequal/lite` calls any two Maps equal. */
export function standingsOf(
  held: QuestionsHeld | undefined,
): Readonly<Partial<Record<number, QuestionStanding>>> {
  const sessions = [
    ...waitingOnYou(held),
    ...(held?.with_asking_chat ?? []).map((one) => one.session),
  ];
  return Object.fromEntries(
    sessions.flatMap((session) => {
      const standing = standingOf(held, session);
      return standing === undefined ? [] : [[session, standing] as const];
    }),
  );
}

/** The project whose asks are read below: its registry's, and its chats' own hooks'. None
 *  outside a project. */
export const AsksHere = createContext<{ asks: AsksOf; prompts: PromptStore } | undefined>(
  undefined,
);
