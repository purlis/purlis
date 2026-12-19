// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useMemo, useState } from "react";
import { type LevelWhy, type OlderSandbox, type OnOlderSandbox, type PlaneId } from "./bindings";
import { stateOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice } from "./Notice";
import { READS, useHeld, useRead } from "./reads";

/** The family of the Notice's causes: one for each chat's change (`sandbox-changed:<change>`). */
export const SANDBOX_CHANGED = "sandbox-changed";

/**
 * **Why chat `session` of `plane` is behind, where policy is the cause** (#1431): the policy's
 * sentence, naming who set it, from the project's last answer, held in the window's store of
 * reads (`reads.ts`) beside the hook that asked: none where it is not behind, or is behind for
 * the project's own settings, and no second question to the core.
 */
export function usePolicyBehind(plane: PlaneId, session: number): string | undefined {
  const older = answered(useHeld(READS.chatsOnOlderSandbox(plane)));
  return older?.chats.find((chat) => chat.session === session)?.policy ?? undefined;
}

const NO_WHYS: ReadonlyMap<number, string> = new Map();
const NO_LEVELS: ReadonlyMap<number, Partial<LevelWhy>> = new Map();

/** What the core said of each chat's level, by session: an older core, or a stand-in, may send
 *  something else, and then there is nothing to say. */
function levelsOf(said: unknown): ReadonlyMap<number, Partial<LevelWhy>> {
  const levels = Array.isArray(said) ? (said as readonly Partial<LevelWhy>[]) : [];
  const shown = new Map<number, Partial<LevelWhy>>();
  for (const one of levels) if (typeof one?.session === "number") shown.set(one.session, one);
  return shown.size === 0 ? NO_LEVELS : shown;
}

/** The whys among them: a chat the core has no reason for has none here. */
function whysOf(said: unknown): ReadonlyMap<number, string> {
  const shown = new Map<number, string>();
  for (const [session, { why }] of levelsOf(said))
    if (typeof why === "string") shown.set(session, why);
  return shown.size === 0 ? NO_WHYS : shown;
}

/**
 * **Why each open chat of `plane` runs at its level** (#5207), in the core's words, from the
 * project's last answer: asked by the store after each answer of `useOlderSandbox`'s, since the
 * same things move both (`reads.ts`). What a chat's sandbox mark and a block's Notice say, with
 * no second question to the core. The same answer again is the one held, so nothing draws again
 * on every focus.
 */
export function useLevelWhys(plane: PlaneId): ReadonlyMap<number, string> {
  const said = useHeld(READS.chatsLevelWhy(plane));
  return useMemo(() => whysOf(said), [said]);
}

/** **What the core says of each open chat's level** (#7612), from the same answer: whether it
 *  runs without the sandbox, and what holds it there (`sandboxSwitch.ts`). */
export function useChatLevels(plane: PlaneId): ReadonlyMap<number, Partial<LevelWhy>> {
  const said = useHeld(READS.chatsLevelWhy(plane));
  return useMemo(() => levelsOf(said), [said]);
}

/**
 * **The chats of this project still running under an older sandbox** (#1428), as the core says
 * (`chats_on_older_sandbox`): it compares what the project's settings decided of each chat's
 * sandbox when it started with what they decide now, so a settings file that was written and
 * decides the same answers none.
 *
 * Asked at the mount and again whenever `asked` moves: the caller makes it of what can change
 * the answer, which is the project's settings on disk, the chats that are open, and the
 * window's own sandbox commands. **And again each time the window comes back into focus**
 * (#1462): the cover for what no watcher reports, such as a sandbox file another window or a
 * hand wrote. **And each time this machine's policy changes** (#1431, `POLICY_CHANGED`), a
 * cluster pool is added (#1750) or a pool over Docker's TLS API (#6472): the core reads its file
 * now and then, and says so. Each is the store's to follow (`reads.ts`), once for the project.
 * **Why each chat runs at its level is asked after it, never beside it** (#5207): it is on a
 * hover or a Notice, so it does not add to what a project coming to the front waits on. A window
 * that cannot ask says nothing.
 *
 * **Neither a focus nor an equal answer draws the project's view again** (felt speed, round 3,
 * H7): a focus asks where the store hears it, and an answer equal to the one held is the one
 * held.
 *
 * `undefined` until the core has answered, and `null` once it answers that no chat is behind:
 * only an answer lets a dismissal go.
 */
export function useOlderSandbox(
  plane: PlaneId,
  asked: string,
  /** Whether the project is the one in front. One behind asks nothing, on a focus or for
   *  anything else, and asks once as it comes to the front: nobody is shown its answer until
   *  then (`projectShown.tsx`). */
  shown = true,
): OlderSandbox | null | undefined {
  const said = useRead(READS.chatsOnOlderSandbox(plane), asked, shown);
  return useMemo(() => (said === undefined ? undefined : answered(said)), [said]);
}

/** The core's answer, or none: an older core, or a stand-in, may send something else. */
function answered(said: unknown): OlderSandbox | null {
  if (said === null || typeof said !== "object") return null;
  const { chats } = said as Partial<OlderSandbox>;
  if (!Array.isArray(chats)) return null;
  const behind = chats.filter(
    (one: Partial<OnOlderSandbox> | null) =>
      typeof one?.session === "number" && typeof one.change === "string",
  );
  return behind.length > 0 ? { chats: behind } : null;
}

/** What a dismissal of the Notice is kept by for one chat: the change that chat is behind. */
const causeOf = (one: OnOlderSandbox) => `${SANDBOX_CHANGED}:${one.change}`;

/**
 * **A sandbox setting changed while chats were running** (#1428). A chat's sandbox is compiled
 * as it starts, so those chats keep the one they have until they restart, and before this
 * Notice nothing said so. One Notice for each change, however many chats it left behind.
 *
 * **Restart them** asks for each chat's restart on its conversation (`onRestart`): the same
 * restart a chat tab's Restart chat row asks for, so a chat mid-turn restarts when its turn
 * ends. A chat that reports no state restarts at once, and the Notice says so in place of
 * promising a wait it cannot keep (docs/ui-copy.md, "Uncertainty is stated, not hidden").
 *
 * **Dismiss** puts the Notice away until the sandbox changes again. A dismissal is kept for
 * each chat by the change that chat is behind (`OnOlderSandbox.change`), so one of them
 * restarting does not bring the Notice back for the rest, and a chat that falls behind a
 * change nobody dismissed does.
 *
 * **Where this machine's policy is the cause** (#1431, `OnOlderSandbox.policy`), it says so,
 * and who set it, in the policy's own sentence: a chat running without the sandbox that policy
 * now requires is behind it whatever the project's settings say.
 *
 * No way to start a chat without the sandbox is offered here: a restart is sandboxed.
 */
export function SandboxChangedNotice({
  older,
  dismissed,
  dismiss,
  settle,
  onRestart,
}: {
  /** The core's answer: `undefined` before it has one, `null` for no chat behind. */
  older: OlderSandbox | null | undefined;
  dismissed: ReadonlySet<string>;
  dismiss: (cause: string) => void;
  settle: (family: string, present: readonly string[]) => void;
  onRestart: (sessions: readonly number[]) => void;
}) {
  const read = older !== undefined;
  const behind = useMemo(() => older?.chats ?? [], [older]);
  /** The changes the chats are behind, once each, as one word an effect can follow. */
  const present = [...new Set(behind.map(causeOf))].sort().join(" ");
  // A change that no chat is behind any more has gone: its dismissal goes with it, so the
  // same settings arrived at again later are told again. Only on the core's answer.
  useEffect(() => {
    if (read) settle(SANDBOX_CHANGED, present === "" ? [] : present.split(" "));
  }, [present, read, settle]);
  /** How many of them report no state: purlis cannot tell whether those are mid-turn. */
  const silent = useChatsSelect(
    useChatsHere(),
    (states) => behind.filter((one) => stateOf(states, one.session) === "unknown").length,
  );
  const causes = present === "" ? [] : present.split(" ");
  const news = causes.find((cause) => !dismissed.has(cause));
  if (behind.length === 0 || news === undefined) return null;
  const count = behind.length;
  const one = count === 1;
  /** The policy's sentence, where it is the cause for any of them: the same for each. */
  const policy = behind.find((chat) => chat.policy != null)?.policy ?? undefined;
  const allPolicy = policy !== undefined && behind.every((chat) => chat.policy != null);
  /** Where pools on this machine are the only cause for every one (#1750, #6472): the core's
   *  one sentence true of them all, behind different pools or the same. */
  const pool = older?.pool ?? undefined;
  const dismissAll = () => {
    for (const cause of causes) dismiss(cause);
  };
  return (
    <Notice
      cause={news}
      label="Sandbox changed"
      fixes={[
        {
          label: one ? "Restart it" : "Restart them",
          onPress: () => {
            onRestart(behind.map((chat) => chat.session));
            dismissAll();
          },
        },
      ]}
      onDismiss={dismissAll}
    >
      {allPolicy ? policy : (pool ?? "This project's sandbox changed.")}{" "}
      {!allPolicy && policy !== undefined && `${policy} `}
      {allPolicy
        ? one
          ? "1 chat runs without it until it restarts."
          : `${count} chats run without it until they restart.`
        : one
          ? "1 chat keeps the old sandbox until it restarts."
          : `${count} chats keep the old sandbox until they restart.`}{" "}
      {whatARestartDoes(count, silent)}
    </Notice>
  );
}

/**
 * What a restart from the Notice does, for `count` chats of which `silent` report no state.
 * The wait for a turn's end is promised only for a chat purlis can see the turns of.
 */
export function whatARestartDoes(count: number, silent: number): string {
  const keeps = "A restart keeps the conversation";
  if (silent === 0) return `${keeps}, and waits for a turn to end.`;
  const cannotTell = (who: string, are: string, them: string) =>
    `${who} no state, so purlis cannot tell whether ${are} mid-turn, and restarts ${them} at once.`;
  if (silent >= count)
    return count === 1
      ? `${keeps}. This chat ${cannotTell("reports", "it is", "it")}`
      : `${keeps}. These chats ${cannotTell("report", "they are", "them")}`;
  return `${keeps}, and waits for a turn to end. ${
    silent === 1
      ? cannotTell("1 of them reports", "it is", "it")
      : cannotTell(`${silent} of them report`, "they are", "them")
  }`;
}

/**
 * **On the tab of a chat running without the sandbox that policy now requires** (#1431): the
 * same words as the project's Notice, and Restart, which restarts this chat on its
 * conversation, sandboxed. Drawn from the project's last answer (`usePolicyBehind`), so it goes
 * once the chat restarts or the policy goes. Put away, it stays away for this policy.
 */
export function PolicyRequiresNotice({
  plane,
  session,
  onRestart,
}: {
  plane: PlaneId;
  session: number;
  onRestart: () => void;
}) {
  const policy = usePolicyBehind(plane, session);
  const [away, setAway] = useState<string>();
  if (policy === undefined || away === policy) return null;
  return (
    <Notice
      cause={`sandbox-policy:${session}`}
      at="pane"
      label="Sandbox required"
      fixes={[{ label: "Restart this chat", onPress: onRestart }]}
      onDismiss={() => setAway(policy)}
    >
      {policy} This chat runs without it until it restarts. A restart keeps the conversation.
    </Notice>
  );
}
