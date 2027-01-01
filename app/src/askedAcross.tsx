// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the window says of every project's asks, read where it is said** (#11108): the title
 * bar's ✋, each project's count on the rail and in the switcher, the Dock badge, what the other
 * windows are told and what each Asks knows of the other projects. `App` hands over what it knows
 * that is no ask, and each of these reads the asks off their store, so an ask that comes draws
 * them and not the window.
 */
import {
  useCallback,
  useLayoutEffect,
  useMemo,
  useSyncExternalStore,
  type ComponentProps,
  type ReactNode,
} from "react";
import { useSyncExternalStoreWithSelector } from "use-sync-external-store/with-selector";
import { dequal } from "dequal";
import type { FleetStore } from "./AllChats";
import { askedIn, handOf } from "./askedIn";
import type { AsksByProject, AskStore } from "./asksHeld";
import { notSnoozed } from "./asks";
import type { PlaneId } from "./bindings";
import { useDockBadge } from "./dockBadge";
import type { FleetChat } from "./everyChat";
import type { Elsewhere, WaitingHere } from "./InboxElsewhere";
import type { Hand, Needing } from "./NeedsYou";
import type { NowStore } from "./nowStore";
import { useInFront } from "./projectShown";
import { TitleBarSwitch, type SwitchProject } from "./TitleBarSwitch";
import { useTellOtherWindows, type WindowSaid } from "./windows";

/** What the window knows beside the asks, for them to be counted. Held while it says the same. */
export type AskedFrom = {
  /** This window's projects, in their order. */
  planes: readonly PlaneId[];
  inFront: PlaneId | undefined;
  /** This window's chats in the queue, each project's in its own order, the snoozed included. */
  queued: readonly Needing[];
  /** What the other windows say waits in their projects. */
  there: readonly WaitingHere[];
  /** The chats the other windows say wait, in projects this window does not hold. */
  asking: readonly Needing[];
};

/** What the window says of the asks. */
export type Asked = {
  /** Every project's count, in every window: nothing before any of this window's was read. */
  asked: ReadonlyMap<string, number> | undefined;
  /** What the ✋ counts: the project in front's asks, or its chats in the queue before that. */
  hand: Hand;
  /** One project's count, as the rail and the switcher both say it. */
  waitingIn: (plane: PlaneId) => number;
};

function useAsked(
  store: AskStore,
  { planes, inFront, queued, there, asking }: AskedFrom,
): Asked & { needing: readonly Needing[]; questions: AsksByProject } {
  const questions = useSyncExternalStore(store.subscribe, store.held);
  // A chat whose every ask is snoozed is left out (#5999): the other windows' ✋ counts these.
  const needing = useMemo(() => notSnoozed(queued, questions), [queued, questions]);
  const asked = useMemo(
    () =>
      planes.some((plane) => plane in questions)
        ? askedIn({
            planes,
            held: Object.fromEntries(planes.map((plane) => [plane, questions[plane]?.asks])),
            needing,
            there,
            asking,
          })
        : undefined,
    [planes, questions, needing, there, asking],
  );
  const count =
    asked === undefined
      ? needing.filter((one) => one.plane === inFront).length
      : handOf(asked, inFront);
  const chats = asked === undefined;
  const hand = useMemo<Hand>(() => ({ count, chats }), [count, chats]);
  const waitingIn = (plane: PlaneId) =>
    asked?.get(plane) ??
    questions[plane]?.asks.length ??
    queued.filter((one) => one.plane === plane).length;
  return { asked, hand, waitingIn, needing, questions };
}

/** Draws `children` with what the window says of the asks, and again as that may have moved. */
export function AskedRead({
  store,
  from,
  children,
}: {
  store: AskStore;
  from: AskedFrom;
  children: (asked: Asked) => ReactNode;
}): ReactNode {
  return children(useAsked(store, from));
}

/** The title bar's switchers, each project with what waits in it: one count per project, the
 *  rail's (#6341). */
export function SwitchAsked({
  store,
  from,
  projects,
  ...rest
}: {
  store: AskStore;
  from: AskedFrom;
  projects: readonly Omit<SwitchProject, "waiting">[];
} & Omit<ComponentProps<typeof TitleBarSwitch>, "projects">) {
  const { waitingIn } = useAsked(store, from);
  const said = JSON.stringify(projects.map((one) => waitingIn(one.plane)));
  const counted = useMemo(() => {
    const counts = JSON.parse(said) as number[];
    return projects.map((one, at) => ({ ...one, waiting: counts[at] }));
  }, [projects, said]);
  return <TitleBarSwitch projects={counted} {...rest} />;
}

/**
 * **What a window says of its asks outside itself**: the Dock badge, and its share to the other
 * windows, with the asks each of its projects waits on. Draws nothing. A tab window says neither
 * (`says` false): its project's asks are its project window's to say, once (#4768).
 */
export function AskedSaid({
  store,
  from,
  fleets,
  share,
  says,
  nameOf,
}: {
  store: AskStore;
  from: AskedFrom;
  /** Each of this window's projects' chats, as All chats lists them. */
  fleets: NowStore<Fleets>;
  /** What else this window tells the others. */
  share: Pick<WindowSaid, "quiet" | "ending" | "settled">;
  says: boolean;
  nameOf: (plane: PlaneId) => string;
}): null {
  const { asked, needing, questions } = useAsked(store, from);
  const { planes } = from;
  const fleet = useFleetOf(fleets, planes);
  // The Dock badge is the total (#5999).
  useDockBadge(says ? asked : undefined);
  /** **Each of this window's projects, ask by ask** (#1921): what its registry derived, and where
   *  each of its chats is filed, for every project's Asks to list and answer in place. */
  const asks = useMemo<WaitingHere[]>(
    () =>
      planes.map((plane) => ({
        ...waitingHere(plane, nameOf(plane), questions),
        where: Object.fromEntries(
          needing
            .filter((one) => one.plane === plane)
            .map((one) => [
              String(one.session),
              [one.workspace, one.persona ?? ""].filter((part) => part !== "").join(" · "),
            ]),
        ),
      })),
    [planes, nameOf, questions, needing],
  );
  useTellOtherWindows(
    says
      ? { needing: [...needing], fleet: [...fleet], asks, ...share }
      : { needing: [], quiet: [], ending: [], fleet: [], asks: [], settled: true },
  );
  return null;
}

/** One project with how many asks wait there, and each of them once its list was read. */
function waitingHere(plane: PlaneId, project: string, questions: AsksByProject): WaitingHere {
  const asks = questions[plane]?.asks;
  return {
    plane,
    project,
    count: asks?.length ?? 0,
    ...(asks === undefined ? {} : { asks: [...asks] }),
  };
}

/** Each project's chats, as its view last told them (`everyChat.fleetOf`). */
export type Fleets = Readonly<Record<string, readonly FleetChat[]>>;

/** `planes`' chats, one project after another, the same list while each project's is. */
function useFleetOf(fleets: NowStore<Fleets>, planes: readonly PlaneId[]): readonly FleetChat[] {
  const held = useSyncExternalStore(fleets.subscribe, fleets.held);
  return useMemo(() => planes.flatMap((plane) => [...(held[plane] ?? [])]), [held, planes]);
}

/** **Every chat of every window, put in the store All chats reads** (#6013). Draws nothing. By
 *  value: a chat that only moved tells nothing new. In the same flush as the reports it is read
 *  from, so All chats is never a frame behind. */
export function EveryFleet({
  fleets,
  planes,
  there,
  into,
}: {
  fleets: NowStore<Fleets>;
  planes: readonly PlaneId[];
  /** The chats the other windows say they have. */
  there: readonly FleetChat[];
  into: FleetStore;
}): null {
  const fleet = useFleetOf(fleets, planes);
  const said = JSON.stringify([...fleet, ...there.filter((one) => !planes.includes(one.plane))]);
  useLayoutEffect(() => {
    into.set(JSON.parse(said) as FleetChat[]);
  }, [said, into]);
  return null;
}

/** **What an Inbox is told that its own asks do not say** (#1695), as `App` knows it: all but
 *  this window's projects' asks, which each Inbox reads off the store ({@link useElsewhere}). */
export type ElsewhereFrom = Omit<Elsewhere, "waitingHere"> & {
  /** This window's projects, each with its name. */
  here: readonly { plane: PlaneId; project: string }[];
};

/** What waits elsewhere, this window's other projects included. The same one while it says the
 *  same (#1034). */
export function useElsewhere(
  store: AskStore,
  from: ElsewhereFrom | undefined,
): Elsewhere | undefined {
  const projects = from?.here;
  const select = useCallback(
    (questions: AsksByProject) =>
      projects?.map(({ plane, project }) => waitingHere(plane, project, questions)) ?? [],
    [projects],
  );
  const { subscribe, held } = useInFront(store);
  const here = useSyncExternalStoreWithSelector(subscribe, held, held, select, dequal);
  return useMemo(() => {
    if (from === undefined) return undefined;
    const { asking, quiet, onPress, there } = from;
    return { asking, quiet, onPress, there, waitingHere: here };
  }, [from, here]);
}
