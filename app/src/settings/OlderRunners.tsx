// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useRef, useState } from "react";
import type { PoolOlder } from "../bindings";
import { Notice } from "../Notice";
import { notCheckedLost } from "../notChecked";
import { removeOlderRunner } from "../pools";
import { Badge, type BadgeVariant } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { AlertDialog } from "../ui/dialog/Dialog";
import { List, ListRow } from "../ui/list/List";
import { RowDescription, RowLabel, RowTrail } from "../ui/list/Row";
import { DiscardHeldRunner } from "./DiscardHeldRunner";

/** How an older runner stands, in a word and a line. */
function standingSaid({ standing, left }: PoolOlder): {
  word: string;
  tone: BadgeVariant;
  line: string;
} {
  switch (standing.state) {
    case "draining":
      return {
        word: "Running",
        tone: "neutral",
        line:
          standing.chats === null || standing.chats === 0
            ? left.length > 0
              ? "Holds work purlis can't bring back"
              : "Goes once nothing on it is left to bring back"
            : standing.chats === 1
              ? "1 chat still runs there"
              : `${standing.chats} chats still run there`,
      };
    case "stopped":
      return { word: "Stopped", tone: "neutral", line: "Waits for purlis to check it" };
    case "held":
      return { word: "Held", tone: "waiting", line: "Holds its chats' conversations" };
    case "not_checked":
      return {
        word: "Not checked",
        tone: "waiting",
        line:
          standing.left === "stopped"
            ? "Stopped before purlis could check it"
            : "Only its saved home is left",
      };
    case "not_read":
      return {
        word: "Not read",
        tone: "neutral",
        line: "Docker did not say whether it runs, so it can't be removed now",
      };
  }
}

/** What is asked of a runner: the first ask, then, where its home holds conversations or could not
 *  be read (`unread` says why), a second. The runner is kept as the person was shown it. */
type Ask = { of: PoolOlder; step: "first" | "again"; unread?: string | null };

/**
 * **A pool's older runners, one by one** (#10184): each with how it stands and Remove…, which
 * removes that runner alone. One Docker does not say runs or not has none: a chat may run there.
 * It asks first and says what goes. Conversations
 * its chats left are asked of twice before they go, and nothing is removed until then. Where the
 * runner stays, why is said under the list, and the list is read again.
 */
export function OlderRunners({
  pool,
  older,
  onGone,
}: {
  pool: string;
  older: readonly PoolOlder[];
  /** Told where the last one went while the keyboard was here, and this list with it. */
  onGone?: () => void;
}) {
  const [ask, setAsk] = useState<Ask>();
  const [removing, setRemoving] = useState<string>();
  const [stays, setStays] = useState<{ runner: string; why: string }>();
  // Where the keyboard goes back to once an ask is put away or answered: the runner's button, or,
  // once its row is gone, the first one left (WCAG 2.4.3).
  const root = useRef<HTMLDivElement>(null);
  const from = useRef<string>(undefined);
  useEffect(() => {
    if (from.current === undefined || ask !== undefined || removing !== undefined) return;
    const buttons = [...(root.current?.querySelectorAll<HTMLElement>("[data-removes]") ?? [])];
    const its = buttons.find((one) => one.dataset.removes === from.current);
    from.current = undefined;
    (its ?? buttons[0])?.focus();
  }, [ask, removing]);
  useEffect(
    () => () => {
      if (from.current === undefined) return;
      from.current = undefined;
      onGone?.();
    },
    [onGone],
  );

  const remove = (of: PoolOlder, discarding: boolean) => {
    setAsk(undefined);
    setStays(undefined);
    setRemoving(of.runner);
    void removeOlderRunner(pool, of, discarding).then((came) => {
      setRemoving(undefined);
      if ("why" in came) setStays({ runner: of.runner, why: came.why });
      else if (came.state === "holds_conversations")
        setAsk({ of, step: "again", unread: came.unread });
    });
  };
  const put = () => setAsk(undefined);

  return (
    <div ref={root}>
      {older.length > 0 && (
        <List aria-label={`Older runners of pool ${pool}`} disallowTypeAhead>
          {older.map((one) => {
            const { word, tone, line } = standingSaid(one);
            const going = removing === one.runner;
            return (
              <ListRow key={one.runner} id={one.runner} textValue={one.runner}>
                <RowLabel>{one.runner}</RowLabel>
                <RowDescription>{going ? "Removing…" : line}</RowDescription>
                <RowTrail>
                  <Badge variant={tone}>{word}</Badge>
                  {one.standing.state !== "not_read" && (
                    <Button
                      variant="ghost"
                      size="sm"
                      data-removes={one.runner}
                      aria-label={
                        going ? `Removing runner ${one.runner}` : `Remove runner ${one.runner}`
                      }
                      aria-disabled={removing !== undefined}
                      onPress={
                        removing !== undefined
                          ? undefined
                          : () => {
                              from.current = one.runner;
                              setAsk({ of: one, step: "first" });
                            }
                      }
                    >
                      {going ? "Removing…" : "Remove…"}
                    </Button>
                  )}
                </RowTrail>
              </ListRow>
            );
          })}
        </List>
      )}
      {stays !== undefined && (
        <Notice
          cause={`pool-older-runner-not-removed:${stays.runner}`}
          tone="trouble"
          onDismiss={() => setStays(undefined)}
        >
          {`Runner ${stays.runner} was not removed: `}
          <bdi>{stays.why}</bdi>
        </Notice>
      )}
      {ask !== undefined &&
        (ask.of.standing.state === "held" ? (
          <DiscardHeldRunner
            name={ask.of.runner}
            ask={ask.step}
            onCancel={put}
            onGoOn={() =>
              ask.step === "first" ? setAsk({ ...ask, step: "again" }) : remove(ask.of, true)
            }
          />
        ) : ask.step === "first" ? (
          <RemoveOlderRunner
            pool={pool}
            older={ask.of}
            onCancel={put}
            onGo={() => remove(ask.of, false)}
          />
        ) : (
          <DiscardFoundConversations
            runner={ask.of.runner}
            work={ask.of.left.length > 0}
            unread={ask.unread ?? null}
            onCancel={put}
            onGo={() => remove(ask.of, true)}
          />
        ))}
    </div>
  );
}

/**
 * **Remove runner {runner}?**, asked before an older runner goes: its container and home, any
 * conversation there not yet brought back, and the work purlis found only there, a line each. One
 * that does not run is said to go unchecked. It opens on Cancel.
 */
export function RemoveOlderRunner({
  pool,
  older: { runner, standing, left },
  onGo,
  onCancel,
}: {
  pool: string;
  older: PoolOlder;
  onGo: () => void;
  onCancel: () => void;
}) {
  const lead = useId();
  return (
    <AlertDialog
      onClose={onCancel}
      title={`Remove runner ${runner}?`}
      description={
        <>
          <p className="came-back ui-text-secondary">
            {standing.state === "draining"
              ? "Its container and home are removed from your Docker, with any conversation there not yet brought back. Its sign-ins move to the pool's runner first."
              : `${notCheckedLost(standing.state === "not_checked" ? standing.left : "stopped")} So is any conversation not yet brought back.`}
          </p>
          {left.length > 0 && (
            <>
              <p className="came-back ui-text-secondary pool-named-lead" id={lead}>
                This work is only there, and is lost with it:
              </p>
              <ul className="came-back ui-text-secondary pool-named-by" aria-labelledby={lead}>
                {left.map((one) => (
                  <li key={one}>
                    <bdi>{one}</bdi>
                  </li>
                ))}
              </ul>
            </>
          )}
          <p className="came-back ui-text-secondary">
            {`Pool ${pool} and its runner now stay as they are. There is no undo.`}
          </p>
        </>
      }
      main={{ children: "Remove runner", variant: "danger", onPress: onGo }}
    />
  );
}

/**
 * **The second ask, where the runner's home holds conversations** (ruled 2026-11-02: they are
 * asked of twice), or where purlis could not read whether it does, and `unread` says why. Nothing
 * was removed yet.
 */
export function DiscardFoundConversations({
  runner,
  work,
  unread,
  onGo,
  onCancel,
}: {
  runner: string;
  /** It holds work no fetch brings too, so Devices does not offer Bring back: it would remove it. */
  work: boolean;
  unread: string | null;
  onGo: () => void;
  onCancel: () => void;
}) {
  return (
    <AlertDialog
      onClose={onCancel}
      title={
        unread === null
          ? `Discard runner ${runner}'s conversations?`
          : `Remove runner ${runner} unread?`
      }
      description={
        unread === null ? (
          <p className="came-back ui-text-secondary">
            {`Its home holds conversations its chats left, so nothing was removed yet. To keep them, cancel${
              work
                ? ", then press Resume on each of those chats, which brings its conversation over."
                : " and choose Bring back conversations in Devices."
            } Once discarded, they cannot be brought back.`}
          </p>
        ) : (
          <>
            <p className="came-back ui-text-secondary">
              purlis couldn't read whether its home holds conversations its chats left, so nothing
              was removed yet. Any it holds are lost with it, and cannot be brought back.
            </p>
            <p className="came-back ui-text-secondary">
              <bdi>{unread}</bdi>
            </p>
          </>
        )
      }
      main={{
        children: unread === null ? "Discard conversations" : "Remove runner",
        variant: "danger",
        onPress: onGo,
      }}
    />
  );
}
