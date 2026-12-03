// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import { commands, type HeldActShown, type PlaneId } from "./bindings";
import { ASKS_CHANGED } from "./permissionAsks";
import { asksMoved, onAsksMoved } from "./asks";
import { listen } from "./here";
import { Button, ButtonRow } from "./ui/button/Button";
import { Card, CardTitle } from "./ui/card/Card";
import { Fact, Facts } from "./ui/card/Facts";
import { CodeBlock } from "./ui/code/CodeBlock";
import { Notice } from "./Notice";
import { ForgeCiPermission } from "./ForgeCiPermission";

/**
 * **Held forge acts in Asks** (one login F2; ADR 0128 D8): a tag, a release, a push that changes
 * CI files or a fork that a chat asked for. A chat holds no forge credential, so it did not do
 * it. It asked, and **the person's press makes it, with their own sign-in**.
 *
 * Each ask shows **exactly what purlis read of the forge and the clone** (`HeldActShown`): every
 * row the digest covers and the long text under them (a release's notes, a CI file's changed
 * lines), as plain text a chat may have written. Nothing is drawn that the press does not make,
 * and a press names the digest of what was drawn, so it performs only that.
 *
 * - **Two presses.** The first reads the forge again and asks once more, in a sentence of
 *   what will be made; the second, naming the nonce the first returned, makes it.
 * - **Don't** puts the ask away and makes nothing, at either step.
 * - **Never a rule.** Nothing here is remembered: the next ask is asked afresh.
 * - **A CI-file push that waits on the second sign-in** (`ci_sign_in`, #8265) says why, and
 *   offers **Allow CI files** on its row; its push waits until the sign-in is made.
 * - **A merge of an integration branch no rule protects** (`protect`, #8747) offers **Protect
 *   this branch**: the app protects the branch the push merged with the person's own sign-in,
 *   puts the ask away with nothing pushed, and tells the chat to push again. Which branch is the
 *   app's own reading, bound to the ask; the press also names the branch the row shows, and the
 *   app refuses it where that is not the ask's.
 */

/** The verb of a kind's press, and what the sentence asked once more says it makes. */
const VERBS: Record<string, { press: string; making: string }> = {
  tag: { press: "Make the tag", making: "make this tag" },
  release: { press: "Make the release", making: "make this release" },
  "CI-file push": { press: "Push the branch", making: "push this branch with the second sign-in" },
  fork: { press: "Fork it", making: "make this fork in your own account" },
};

/** The verbs of a kind this window does not know yet: said plainly, never blank. */
const verbsOf = (kind: string) => VERBS[kind] ?? { press: "Do it", making: `do this ${kind}` };

/** What an ask's title says: who asked, and for what. */
export const askedSaid = (act: HeldActShown) =>
  `Chat ${act.session} asked for a ${act.kind} in ${act.repo}`;

/** The question the first press asks once more. */
export const onceMoreSaid = (act: HeldActShown) =>
  `Once more: ${verbsOf(act.kind).making}? It is made with your sign-in, as shown.`;

/** What a CI-file push that waits on the second sign-in says on its row (#8265). */
export const signInSaid = (act: HeldActShown) =>
  act.ci_sign_in === null
    ? undefined
    : `This push waits on the sign-in that allows CI files for ${act.ci_sign_in.login} on ${act.ci_sign_in.host}: ${act.ci_sign_in.said}.`;

/** What a push that merged an integration branch no rule protects says on its row (#8747). */
export const protectSaid = (act: HeldActShown) =>
  act.protect === null
    ? undefined
    : `This push merges ${act.protect}, and no GitHub rule protects ${act.protect}, so its CI files count as this push's. Protect this branch makes ${act.protect} take changes through pull requests only, and its merges then push with no ask. Nothing is pushed now: the chat is told to push again.`;

/** Where the first press has been made: the nonce the second names. */
export type FirstPress = { nonce: string; digest: string };

/**
 * **One held act, as its row draws it.** `first` is set once the first press was answered, so
 * the row asks once more; `refused` is the app's sentence where a press did nothing.
 */
export function HeldActRow({
  act,
  first,
  busy = false,
  refused,
  onPress,
  onCancel,
  onDont,
  onSignedIn,
  onProtect,
}: {
  act: HeldActShown;
  first?: FirstPress;
  busy?: boolean;
  refused?: string;
  onPress: () => void;
  onCancel: () => void;
  onDont: () => void;
  /** The second sign-in this row offered was made or left: the asks are read again. */
  onSignedIn?: () => void;
  /** Protect this branch, where the row offers it (#8747): named as the row shows it. */
  onProtect?: (branch: string) => void;
}) {
  const verb = verbsOf(act.kind);
  const asking = first !== undefined;
  const offer = act.protect;
  const needs = act.ci_sign_in;
  const [allowing, setAllowing] = useState(false);
  return (
    <Card as="li" variant="ask" aria-label={askedSaid(act)} data-ask={act.ask}>
      <CardTitle>{askedSaid(act)}</CardTitle>
      <Facts aria-label={`What the ${act.kind} is`}>
        {act.rows.map((row) => (
          <Fact key={row.label} label={row.label}>
            {row.value}
          </Fact>
        ))}
      </Facts>
      {act.body !== null && <CodeBlock label={act.body.label} text={act.body.text} />}
      {needs !== null && <p role="status">{signInSaid(act)}</p>}
      {act.protect !== null && !asking && <p role="status">{protectSaid(act)}</p>}
      {asking && <p role="status">{onceMoreSaid(act)}</p>}
      {refused !== undefined && <p role="status">{refused}</p>}
      <ButtonRow size="sm">
        {needs !== null && (
          <Button variant="primary" isDisabled={busy} onPress={() => setAllowing(true)}>
            Allow CI files
          </Button>
        )}
        <Button
          variant={needs === null ? "primary" : "secondary"}
          isDisabled={busy || needs !== null}
          onPress={onPress}
        >
          {asking ? `Yes, ${verb.press.toLowerCase()}` : verb.press}
        </Button>
        {offer !== null && !asking && onProtect !== undefined && (
          <Button isDisabled={busy} onPress={() => onProtect(offer)}>
            Protect this branch
          </Button>
        )}
        {asking && (
          <Button isDisabled={busy} onPress={onCancel}>
            Cancel
          </Button>
        )}
        <Button variant="danger" isDisabled={busy} onPress={onDont}>
          Don&apos;t
        </Button>
      </ButtonRow>
      {allowing && needs !== null && (
        <ForgeCiPermission
          accountId={needs.account_id}
          login={needs.login}
          host={needs.host}
          onDone={() => {
            setAllowing(false);
            onSignedIn?.();
          }}
          onCancel={() => {
            setAllowing(false);
            onSignedIn?.();
          }}
        />
      )}
    </Card>
  );
}

/** `record` without `key`. */
function without<T>(record: Record<number, T>, key: number): Record<number, T> {
  return Object.fromEntries(Object.entries(record).filter(([one]) => Number(one) !== key));
}

/** `record` with only the asks still `listed`: an ask gone for any reason takes its entry along. */
function listedOnly<T>(record: Record<number, T>, listed: readonly HeldActShown[]) {
  return Object.fromEntries(
    Object.entries(record).filter(([one]) => listed.some((act) => act.ask === Number(one))),
  ) as Record<number, T>;
}

/**
 * The asks of one project, as Asks draws them, each with its own two presses. `listed` is the
 * asks the registry lists in Asks' scope now, by number: only those are drawn, so the cards agree
 * with what Asks counts. Without it, every one the core holds is.
 */
export function HeldActAsks({ plane, listed }: { plane: PlaneId; listed?: readonly number[] }) {
  const [acts, setActs] = useState<readonly HeldActShown[]>([]);
  const [firsts, setFirsts] = useState<Record<number, FirstPress>>({});
  const [refusals, setRefusals] = useState<Record<number, string>>({});
  /** Refusals that ended their ask with the press (a dead second sign-in), until dismissed. */
  const [ended, setEnded] = useState<Record<number, string>>({});
  const [busy, setBusy] = useState<number>();
  /** What the last act made, said where its row was: the ask is gone once it is made. */
  const [made, setMade] = useState<string>();

  const read = useCallback(() => {
    void commands
      .heldActsWaiting(plane)
      .then((listed) => {
        // A core that lists nothing (an older one, a test's stand-in) holds none.
        if (listed?.status === "ok" && Array.isArray(listed.data)) {
          const now = listed.data;
          setActs(now);
          setRefusals((was) => listedOnly(was, now));
          setFirsts((was) => listedOnly(was, now));
        }
      })
      .catch(() => undefined);
  }, [plane]);
  useEffect(() => {
    read();
    const stop = onAsksMoved((moved) => {
      if (moved === plane) read();
    });
    const heard = listen<{ plane: string }>(ASKS_CHANGED, (said) => {
      if (said.payload?.plane === plane) read();
    }).catch(() => undefined);
    return () => {
      stop();
      void heard.then((off) => off?.()).catch(() => undefined);
    };
  }, [plane, read]);

  const press = (act: HeldActShown) => {
    if (busy !== undefined) return;
    setBusy(act.ask);
    setRefusals((was) => without(was, act.ask));
    // A first press of a row that is gone (the ask now shows other facts) is no first press.
    const first = firsts[act.ask]?.digest === act.digest ? firsts[act.ask] : undefined;
    void commands
      .pressHeldAct(plane, act.ask, act.digest, first?.nonce ?? null)
      .then((answer) => {
        if (answer.status === "error") {
          const said = answer.error;
          // Whether this press ended the ask is read off the list right after it: an ask that
          // waits again keeps its refusal on its row, one that is gone says it where the row was.
          return commands
            .heldActsWaiting(plane)
            .then((listed) => {
              const gone =
                listed?.status === "ok" &&
                Array.isArray(listed.data) &&
                !listed.data.some((one) => one.ask === act.ask);
              if (gone) setEnded((was) => ({ ...was, [act.ask]: said }));
              else setRefusals((was) => ({ ...was, [act.ask]: said }));
            })
            .catch(() => setRefusals((was) => ({ ...was, [act.ask]: said })));
        }
        if (answer.data.step === "asks-once-more") {
          const again = answer.data;
          setFirsts((was) => ({
            ...was,
            [act.ask]: { nonce: again.nonce, digest: again.shown.digest },
          }));
          setActs((was) => was.map((one) => (one.ask === act.ask ? again.shown : one)));
        } else {
          const said = answer.data.said;
          setFirsts((was) => without(was, act.ask));
          setMade(said);
        }
      })
      .catch((err: unknown) =>
        setRefusals((was) => ({ ...was, [act.ask]: `purlis could not send it: ${String(err)}` })),
      )
      .finally(() => {
        setBusy(undefined);
        asksMoved(plane);
      });
  };

  const dont = (act: HeldActShown) => {
    if (busy !== undefined) return;
    setBusy(act.ask);
    void commands
      .dontHeldAct(plane, act.ask)
      .catch(() => undefined)
      .finally(() => {
        setBusy(undefined);
        setFirsts((was) => without(was, act.ask));
        setRefusals((was) => without(was, act.ask));
        asksMoved(plane);
      });
  };

  /** Protect this branch on `act`, naming `branch`, the branch its row shows. */
  const protect = (act: HeldActShown, branch: string) => {
    if (busy !== undefined) return;
    setBusy(act.ask);
    setRefusals((was) => without(was, act.ask));
    void commands
      .protectHeldBranch(plane, act.ask, branch)
      .then((answer) => {
        if (answer.status === "error") {
          setRefusals((was) => ({ ...was, [act.ask]: answer.error }));
        } else {
          setFirsts((was) => without(was, act.ask));
          setMade(answer.data);
        }
      })
      .catch((err: unknown) =>
        setRefusals((was) => ({ ...was, [act.ask]: `purlis could not send it: ${String(err)}` })),
      )
      .finally(() => {
        setBusy(undefined);
        asksMoved(plane);
      });
  };

  const endedSaid = Object.entries(ended);
  const drawn = listed === undefined ? acts : acts.filter((act) => listed.includes(act.ask));
  if (drawn.length === 0 && made === undefined && endedSaid.length === 0) return null;
  return (
    <>
      {made !== undefined && <p role="status">{made}</p>}
      {endedSaid.map(([ask, said]) => (
        <Notice
          key={`ended-${ask}`}
          cause={`held-act-ended:${plane}:${ask}`}
          tone="trouble"
          onDismiss={() => setEnded((was) => without(was, Number(ask)))}
        >
          {said}
        </Notice>
      ))}
      <ul aria-label="Held forge acts" className="held-acts">
        {drawn.map((act) => (
          <HeldActRow
            key={act.ask}
            act={act}
            first={firsts[act.ask]?.digest === act.digest ? firsts[act.ask] : undefined}
            busy={busy === act.ask}
            refused={refusals[act.ask]}
            onPress={() => press(act)}
            onCancel={() => setFirsts((was) => without(was, act.ask))}
            onDont={() => dont(act)}
            onSignedIn={read}
            onProtect={(branch) => protect(act, branch)}
          />
        ))}
      </ul>
    </>
  );
}
