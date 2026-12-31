// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a project's view draws of its asks, each read where it is drawn** (#11108), as
 * `QueueRead` is for the queue: a new ask draws these and not the view around them.
 */
import {
  memo,
  useContext,
  useLayoutEffect,
  useMemo,
  useSyncExternalStore,
  type ComponentProps,
  type ReactNode,
} from "react";
import { dequal } from "dequal";
import { ActivityCount } from "./ActivityBar";
import { useElsewhere, type ElsewhereFrom } from "./askedAcross";
import { asksMoved } from "./asks";
import { useAsksArrival, type ArrivalSaid } from "./asksArrival";
import { asksOf, AsksHere, NO_ASK_STORE, useAsksSelect, type AsksOf } from "./asksHeld";
import type { Snoozing } from "./AsksSnooze";
import { commands, type InboxUpdate, type PlaneId, type Shown } from "./bindings";
import { Inbox } from "./Inbox";
import { elsewhereCount, handSaid } from "./InboxElsewhere";
import { useAnswered, useNotedWhenGone, type Touched } from "./inboxRules";
import { nowStore, type HeldNow, type NowStore } from "./nowStore";
import type { PromptStore } from "./permissionAsks";
import { AsksQuiet } from "./QuietSummary";
import { QuestionsHere } from "./QuestionsHere";
import type { Bounce } from "./RegionFrame";
import { useInFront } from "./projectShown";
import { newAsks, useChatOnScreenSeen, useForgetGone, useSeenNow, type SeenRecord } from "./seen";
import { waitingOnYou, type QuestionsHeld } from "./taskQuestions";
import { ActivityNew } from "./ui/activity/ActivityItem";
import { useHandBounce } from "./useHandBounce";

const NO_ASKS: readonly Shown[] = [];

const whole = (held: QuestionsHeld | undefined) => held;

/** The prompts one project's chats' hooks hold, still while the project is behind. */
function usePromptsOf(prompts: PromptStore, plane: PlaneId): readonly Shown[] | undefined {
  const { subscribe, held } = useInFront(prompts);
  return useSyncExternalStore(subscribe, () => held()[plane]);
}

/** Draws `children` with the project's asks as the registry holds them, and again as they move. */
export function AsksRead({
  of,
  children,
}: {
  of: AsksOf;
  children: (held: QuestionsHeld | undefined) => ReactNode;
}): ReactNode {
  return children(useAsksSelect(of, whole));
}

/** The same, with the permission prompts its chats' hooks hold (HP-6): what its panes draw. */
export function PaneAsksRead({
  of,
  prompts,
  children,
}: {
  of: AsksOf;
  prompts: PromptStore;
  children: (asks: readonly Shown[] | undefined, prompts: readonly Shown[]) => ReactNode;
}): ReactNode {
  const asks = useAsksSelect(of, asksOf);
  const held = usePromptsOf(prompts, of.plane);
  return children(asks, held ?? NO_ASKS);
}

const NOWHERE: AsksOf = { store: NO_ASK_STORE, plane: "" };
const NO_PROMPTS: PromptStore = nowStore({});

/**
 * **The queue, then each chat with a prompt on its hook, then each task whose question has
 * reached the person**: the first of the chats a tab wears the hand for, in the order they are
 * said. `children` is called with them.
 */
export function PromptedRead({
  queue,
  children,
}: {
  queue: readonly number[];
  children: (waiting: readonly number[]) => ReactNode;
}): ReactNode {
  const here = useContext(AsksHere);
  const of = here?.asks ?? NOWHERE;
  const prompts = here?.prompts ?? NO_PROMPTS;
  const reached = useAsksSelect(of, waitingOnYou, dequal);
  const held = usePromptsOf(prompts, of.plane);
  return children([...queue, ...(held ?? NO_ASKS).map((ask) => ask.session), ...reached]);
}

/** What a row, a head or a quiz reads of the asks (`QuestionsHere`): the task questions, and the
 *  prompts in a terminal, which a task's top links to. Any other ask draws none of them. */
const questionsOf = (held: QuestionsHeld | undefined): QuestionsHeld | undefined =>
  held && {
    asks: held.asks.filter((ask) => ask.source === "task-question" || ask.source === "terminal"),
    with_asking_chat: held.with_asking_chat,
  };

/** **Lends a project's asks to what is drawn in it**: to what reads them itself (`AsksHere`), and
 *  its task questions to the rows, heads and quizzes that show one (#4564). */
export function AsksLent({
  asks,
  prompts,
  children,
}: {
  asks: AsksOf;
  prompts: PromptStore;
  children: ReactNode;
}) {
  const lent = useMemo(() => ({ asks, prompts }), [asks, prompts]);
  const questions = useAsksSelect(asks, questionsOf, dequal);
  return (
    <AsksHere.Provider value={lent}>
      <QuestionsHere.Provider value={questions}>{children}</QuestionsHere.Provider>
    </AsksHere.Provider>
  );
}

/** The ✋'s count (#1692, I-2; #6341), this project's asks alone, and a pip for the New ones. */
export function AsksBadge({ of, record }: { of: AsksOf; record: SeenRecord }) {
  const asks = useAsksSelect(of, asksOf);
  const { seen } = useSeenNow(record);
  const count = asks?.length ?? 0;
  const fresh = newAsks(asks, seen);
  return (
    <>
      <ActivityCount count={count} said={handSaid(count)} tone="needs-you" />
      {fresh > 0 && <ActivityNew said={`, ${fresh} new`} />}
    </>
  );
}

type InboxProps = ComponentProps<typeof Inbox>;

/** Updates and Notices, each with the asks beside what it lists. */
export const InboxBesideAsks = memo(function InboxBesideAsks({
  of,
  elsewhere,
  ...rest
}: { of: AsksOf; elsewhere?: ElsewhereFrom } & Omit<InboxProps, "plane" | "asks" | "elsewhere">) {
  const asks = useAsksSelect(of, asksOf);
  const there = useElsewhere(of.store, elsewhere);
  return <Inbox {...rest} plane={of.plane} asks={asks} elsewhere={there} />;
});

/** **Asks** (#1692, #5644): what waits on the person here, answered in place. */
export const AsksView = memo(function AsksView({
  of,
  record,
  elsewhere,
  updates,
  onShowUpdates,
  ...rest
}: {
  of: AsksOf;
  record: SeenRecord;
  elsewhere?: ElsewhereFrom;
  /** The project's updates, which the Quiet that ended counts (#6017). */
  updates: readonly InboxUpdate[] | undefined;
  onShowUpdates: () => void;
} & Omit<
  InboxProps,
  "part" | "plane" | "asks" | "elsewhere" | "seen" | "snoozing" | "cooling" | "quietTop" | "updates"
>) {
  const { plane, store } = of;
  const held = useAsksSelect(of, whole);
  const there = useElsewhere(store, elsewhere);
  const { rows } = useSeenNow(record);
  /**
   * **Snooze all on Asks** (#5647): the core keeps what each chat held, and lists a snoozed
   * chat's asks apart until it asks something new, or until the time it was snoozed for runs out
   * (#6018); every list of this project's asks is read again after, so the ✋ and Asks drop them,
   * or take them back, at once.
   */
  const snoozed = held?.snoozed;
  const snoozedUntil = held?.snoozed_until ?? null;
  const snoozing = useMemo<Snoozing>(() => {
    const done = (said: { status: "ok" } | { status: "error"; error: string }) => {
      asksMoved(plane);
      return said.status === "error" ? said.error : undefined;
    };
    const unsaid = (err: unknown) => ({ status: "error" as const, error: String(err) });
    return {
      snoozed: snoozed ?? [],
      snoozedUntil,
      snooze: async (chats, until) =>
        done(await commands.snoozeInboxAsks(plane, chats, until).catch(unsaid)),
      wake: async (sessions) =>
        done(await commands.wakeInboxAsks(plane, sessions ?? null).catch(unsaid)),
    };
  }, [plane, snoozed, snoozedUntil]);
  /** **The asks a cool-off holds quietly** (#6010), as the core lists them apart. */
  const cooled = held?.cooling;
  const cooledUntil = held?.cooling_until ?? null;
  const cooling = useMemo(
    () => ({ asks: cooled ?? [], until: cooledUntil }),
    [cooled, cooledUntil],
  );
  /** **Quiet, at the top of Asks** (#6017): "Quiet now", and what the Quiet that ended held. */
  const asks = held?.asks;
  const { onGo } = rest;
  const { isNew } = rows;
  const quietTop = useMemo(
    () => (
      <AsksQuiet
        plane={plane}
        asks={asks}
        updates={updates}
        isNew={isNew}
        onGoToAsk={onGo}
        onShowUpdates={onShowUpdates}
      />
    ),
    [asks, isNew, onGo, onShowUpdates, plane, updates],
  );
  return (
    <Inbox
      {...rest}
      part="asks"
      plane={plane}
      seen={rows}
      asks={asks}
      elsewhere={there}
      snoozing={snoozing}
      cooling={cooling}
      quietTop={quietTop}
    />
  );
});

/** What an arriving ask does in the view: the line that is said, and the ✋'s bounce. */
export type Arriving = { said: HeldNow<ArrivalSaid>; bounce: HeldNow<Bounce> };

export const arrivingStore = (): Arriving => ({
  said: nowStore<ArrivalSaid>({ said: "", count: 0 }),
  bounce: nowStore<Bounce>({}),
});

/**
 * **What a project does as its asks come and go**, whether or not it is drawn. Draws nothing.
 *
 * - A seen ask that has gone is forgotten, and those of the chat on screen are seen as they come.
 * - An answer given on a pane is listed in the Inbox once its ask goes (#1700).
 * - A Blocking ask that arrives is said once, politely (ADR 0121 decision 25, #6020), and bounces
 *   the ✋ (#6343): both put in `into`, for what draws them.
 */
export function AsksFollowed({
  of,
  record,
  elsewhere,
  touched,
  onScreen,
  updates,
  blocks,
  inFront,
  opened,
  into,
}: {
  of: AsksOf;
  record: SeenRecord;
  elsewhere: ElsewhereFrom | undefined;
  touched: Touched;
  /** The chat on screen, if any. */
  onScreen: number | undefined;
  updates: readonly InboxUpdate[] | undefined;
  blocks: ReadonlyMap<number, string>;
  inFront: boolean;
  /** Whether Asks is open in this project, in front. */
  opened: boolean;
  into: Arriving;
}): null {
  const { plane, store } = of;
  const asks = useAsksSelect(of, asksOf);
  const there = useElsewhere(store, elsewhere);
  const { see } = useSeenNow(record);
  useForgetGone(plane, record, asks);
  useChatOnScreenSeen(see, onScreen, inFront, asks, updates, blocks);
  useNotedWhenGone(plane, asks, touched);
  const { said, here } = useAsksArrival(asks, elsewhereCount(plane, there));
  const [answered] = useAnswered(plane);
  useHandBounce({
    waiting: (asks?.length ?? 0) > 0,
    arrived: here,
    answered,
    opened,
    inFront,
    into: into.bounce,
  });
  useLayoutEffect(() => into.said.change(() => said), [into, said]);
  return null;
}

/** **A new Blocking ask, said once and politely** (ADR 0121 decision 25): a line that changes only
 *  as an ask arrives, so drawing the window again says nothing. */
export function AskArrivedSaid({ from }: { from: NowStore<ArrivalSaid> }) {
  const { subscribe, held } = useInFront(from);
  const said = useSyncExternalStore(subscribe, held);
  return (
    <p role="status" className="sr-only" data-testid="ask-arrived">
      <span key={said.count}>{said.said}</span>
    </p>
  );
}
