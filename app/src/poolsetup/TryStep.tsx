// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useRef, useState } from "react";
import { MessageSquarePlus } from "lucide-react";
import {
  commands,
  type PlaneId,
  type PoolSetupCheck,
  type PoolSetupCodeSize,
  type PoolSetupStep,
} from "../bindings";
import { ended } from "../coreSentence";
import { rereadPools, saveLimits } from "../pools";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow } from "../ui/button/Button";
import { CheckLine, CheckList, type CheckVerdict } from "../ui/checks/Checks";
import { Action, Busy, Say, StepHead } from "./parts";

const VERDICTS: readonly string[] = ["ok", "missing", "running", "todo", "warn", "skip"];
const verdictOf = (check: PoolSetupCheck): CheckVerdict =>
  VERDICTS.includes(check.verdict) ? (check.verdict as CheckVerdict) : "todo";

/** What went wrong on a try, in the core's words, and where to go about it. */
type Failed = { why: string; step: string | null };

/** Every word Try it's main button can say, so the button doesn't move as it changes. */
const START_WORDS = ["Start a test chat", "Starting a test chat"] as const;

/**
 * **Whether this workspace's code fits the pool** (#9925): measured as Try it opens, and, where its
 * largest clone is over the pool's Largest code sent to a runner, the limit that holds it offered,
 * so a large repository isn't refused only once a chat sends it. A send checks each clone on its
 * own, so the clone is named. Nothing is drawn where it fits, or where it couldn't be measured: a
 * send still holds itself to the limit. Once raised, the line that says so takes the keyboard, as
 * the notice and its button go.
 */
export function CodeOverTheLimit({
  plane,
  pool,
  workspace,
}: {
  plane: PlaneId;
  pool: string;
  workspace?: string;
}) {
  const [measured, setMeasured] = useState<PoolSetupCodeSize | null>(null);
  const [raising, setRaising] = useState(false);
  /** What the last press of Raise came to: the limit it is now, or why it isn't. */
  const [said, setSaid] = useState<{ text: string; raised: boolean }>();
  const saying = useRef<HTMLParagraphElement>(null);
  /** The newest measure asked for: an older one that answers later is dropped. */
  const newest = useRef(0);
  const measure = useCallback(() => {
    const asked = ++newest.current;
    void commands.poolSetupCodeSize(plane, pool, workspace ?? null).then((read) => {
      if (asked !== newest.current) return;
      setMeasured(read.status === "ok" ? read.data : null);
    });
  }, [plane, pool, workspace]);
  useEffect(() => {
    measure();
  }, [measure]);
  useEffect(() => {
    if (said?.raised) saying.current?.focus();
  }, [said]);
  const over = measured?.over;
  const shown = measured !== null && over !== null && over !== undefined;
  if (!shown && said === undefined) return null;
  const raiseTo = shown ? over.raise_to : null;
  return (
    <>
      {shown && (
        <Say
          tone="attention"
          title={`${measured.clone} is over ${pool}'s code limit`}
          actions={
            raiseTo !== null && (
              <Button
                variant="primary"
                isDisabled={raising}
                onPress={() => {
                  setRaising(true);
                  void saveLimits(pool, [[over.key, raiseTo]]).then((why) => {
                    setRaising(false);
                    setSaid(
                      why === undefined
                        ? { text: `${pool}'s code limit is now ${raiseTo} MiB.`, raised: true }
                        : { text: ended(why), raised: false },
                    );
                    measure();
                  });
                }}
              >
                {`Raise the limit to ${raiseTo} MiB`}
              </Button>
            )
          }
        >
          {measured.limit_mib === null
            ? `${measured.clone} holds ${measured.mib} MiB, over ${pool}'s limit. That counts all of its history.`
            : `${measured.clone} holds ${measured.mib} MiB, over ${pool}'s limit of ${measured.limit_mib} MiB. That counts all of its history.`}
          {over.raise_to === null
            ? ` ${ended(over.said)}`
            : " Raising the limit only changes this pool, and applies from the next send."}
        </Say>
      )}
      {said !== undefined && (
        <p ref={saying} role="status" tabIndex={-1} className="ui-setting-help ui-text-secondary">
          {said.text}
        </p>
      )}
    </>
  );
}

/**
 * **Try it, and the last screen** (#4483, Q32, stories 47 to 50): its own start button, a real chat
 * started on the pool, each check as the core reads it, and at the end what passed with one button
 * to open a chat there. A skipped step reads "works, except for this" and never as done. A failure
 * stays on this step, says what happened and the one thing to try, and is tried again here.
 */
export function TryStep({
  step,
  pool,
  plane,
  workspace,
  changed,
  onGo,
  onOpenChat,
  onAddAnother,
}: {
  step: PoolSetupStep;
  pool: string;
  plane: PlaneId;
  /** The workspace the chat starts in, where the tab is filed in one; else the project's first. */
  workspace?: string;
  changed: () => void;
  /** Goes to another step: the one a failure names. */
  onGo: (step: string) => void;
  /** Opens a chat on the pool, in the window's own start: in `workspace`, where Try it's chat
   *  started, once it has here. */
  onOpenChat: (workspace?: string) => void;
  /** Starts a new pool's setup, once this one is finished (#6256). */
  onAddAnother?: () => void;
}) {
  const [trying, setTrying] = useState(false);
  /** A try under way, so leaving the step cancels it rather than leave it running unseen. */
  const under = useRef(false);
  const [failed, setFailed] = useState<Failed>();
  /** Where Try it's chat started, this visit: where Open a chat opens. */
  const [triedIn, setTriedIn] = useState<string>();
  /** The link's round trip, measured by this visit's try, on a pool on another machine (#6272). */
  const [link, setLink] = useState<PoolSetupCheck>();
  /** gh and git push, as a Probe on the pool's runner proved them this visit (#8288). */
  const [forge, setForge] = useState<PoolSetupCheck[]>([]);
  const stepChecks = step.checks;
  const passed = step.state === "done";
  // The proof is kept now, so Pools, open in another tab or not, reads its rows again: the pool's
  // offers no Finish setup (#9925).
  useEffect(() => {
    if (passed) void rereadPools();
  }, [passed]);
  // Anything that didn't pass, skipped or not done, keeps the end from reading as done. The
  // link's round trip is a measure, said beside them: a chat started over it.
  const except = [...stepChecks, ...forge].some((check) => check.verdict !== "ok");
  const checks = [...stepChecks, ...(link ? [link] : []), ...forge];

  // Leaving the step, or closing the tab, cancels a try still under way (#4976).
  useEffect(
    () => () => {
      if (under.current) void commands.poolSetupTryCancel(pool);
    },
    [pool],
  );

  const run = async () => {
    setTrying(true);
    under.current = true;
    setFailed(undefined);
    setLink(undefined);
    setForge([]);
    const tried = await commands.poolSetupTry(plane, pool, workspace ?? null);
    under.current = false;
    setTrying(false);
    if (tried.status === "error") return setFailed({ why: tried.error, step: null });
    if (tried.data.failed !== null) return setFailed(tried.data.failed);
    // Cancelled: back to the start, with nothing kept and nothing to say.
    if (tried.data.cancelled) return;
    setTriedIn(tried.data.workspace ?? undefined);
    setLink(tried.data.link ?? undefined);
    setForge(tried.data.forge);
    changed();
  };

  const lines = (label: string) => (
    <CheckList aria-label={label}>
      {checks.map((check, at) => (
        <CheckLine
          key={check.title}
          // The chat's start is the one check a try makes; the core puts it first.
          verdict={trying && at === 0 && check.verdict === "todo" ? "running" : verdictOf(check)}
          title={check.title}
        >
          {check.more}
        </CheckLine>
      ))}
    </CheckList>
  );

  if (passed && failed === undefined)
    return (
      <>
        <StepHead
          title={except ? `${pool} works, except for this` : `${pool} is ready`}
          tag={except ? undefined : <Badge variant="ok">Everything passed</Badge>}
          lead={
            except
              ? "You can start chats there now. Here's what they can and can't do."
              : `A real chat started on ${pool}, so chats you start there will run.`
          }
        />
        {lines("What was checked")}
        <CodeOverTheLimit plane={plane} pool={pool} workspace={triedIn ?? workspace} />
        <ButtonRow size="lg">
          <Button
            variant="primary"
            icon={<MessageSquarePlus aria-hidden size={16} />}
            onPress={() => onOpenChat(triedIn)}
          >
            {`Open a chat on ${pool}`}
          </Button>
          {onAddAnother && <Button onPress={onAddAnother}>Add another pool</Button>}
        </ButtonRow>
        <p className="pool-setup-does">
          {except
            ? `Finish the rest any time: Open setup on ${pool}, in Settings under Pools, comes back to it.`
            : `Change anything later from Open setup on ${pool}, in Settings under Pools.`}
        </p>
      </>
    );

  return (
    <>
      <StepHead
        title={trying ? "Trying it for real" : failed ? "Try it didn't pass" : "Try it for real"}
        lead={
          failed
            ? failed.step === null
              ? "Your earlier steps are fine and stay done."
              : "Mend this on the step it names, then try again here."
            : `Setup ends when a real chat has started on ${pool}, so you know it works before you rely on it.`
        }
      />
      {lines(trying ? "The checks" : "What gets checked")}
      <CodeOverTheLimit plane={plane} pool={pool} workspace={workspace} />
      {trying && (
        <Busy>
          {`Starting a chat on ${pool}. This can take a minute or two the first time, while the runner gets ready.`}
        </Busy>
      )}
      {failed && !trying && (
        <Say
          tone="trouble"
          title="What happened"
          actions={
            failed.step !== null ? (
              <>
                <Button variant="primary" onPress={() => onGo(failed.step ?? "")}>
                  {failed.step === "signins" ? "Go to Sign-ins" : "Go to that step"}
                </Button>
                <Button variant="secondary" onPress={() => void run()}>
                  Try again
                </Button>
              </>
            ) : (
              <Button variant="primary" onPress={() => void run()}>
                Try again
              </Button>
            )
          }
        >
          {failed.why}
        </Say>
      )}
      {!failed && (
        <Action
          does={step.next?.does}
          main={trying ? START_WORDS[1] : (step.next?.label ?? START_WORDS[0])}
          reserve={START_WORDS}
          busy={trying}
          onMain={() => void run()}
        >
          {trying && (
            <Button variant="secondary" onPress={() => void commands.poolSetupTryCancel(pool)}>
              Cancel
            </Button>
          )}
        </Action>
      )}
    </>
  );
}
