// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PlaneId, type PlaneSaving, type SaveKey } from "./bindings";
import { Notice, type NoticeAction } from "./Notice";
import { Radio, RadioGroup } from "./ui/choice/Radio";
import {
  beginResolveStep,
  endResolveStep,
  useResolvePress,
  type ResolveStep,
} from "./resolvePress";
import { clockNow } from "./rowClock";
import {
  askWayOut,
  FIX_STARTING_SIZE,
  openForADay,
  tellFixStarted,
  tellSaved,
  whenSaid,
} from "./saving";

/**
 * **A save's conflict, resolved from the window** (qw382; ADR 0051, noted 2026-10-14).
 *
 * - On a save that conflicted, *Resolve* has the window bring the remote's commits in, and where
 *   what a person wrote conflicts, cut a **resolve folder** off to the side (#5824 F7): the
 *   project itself never stops, and chats go on writing in it.
 * - While the resolve is open, the Notice names the folder and the files, offers a choice of
 *   value for each settings key both machines changed (#5852, never a marker in the file), and
 *   offers *Resolve in a chat* (a chat that edits the files in the folder and runs no git),
 *   *Continue* (the window checks no marker is left, commits the merge and moves the project onto
 *   it at once) and *Abort* (the folder goes, and nothing here changes). Settled as the remote has
 *   it, *Skip* drops this machine's side.
 * - The folder follows the remote while nobody has edited it, and the Notice says when it was made
 *   again. With edits in it, the Notice says it is out of date and that Continue keeps them. Open
 *   for a day, it says since when; stopped by a file the save holds back, it names that file.
 * - From the press of *Resolve* until the folder is ready, the Notice says it is being made. The
 *   press is the project's and not this tab's (`resolvePress.ts`, #10581), so a tab closed and
 *   opened again shows it still under way, or what it answered.
 * - When it finishes, what is committed is pushed and nothing new is committed: a file changed
 *   meanwhile is named and left for the person.
 * - A rebase or merge an older purlis left stopped in the project itself is offered *Abort*.
 *
 * Every git command is the window's own press: a chat may not rewrite the project root's tree,
 * and nothing it writes decides which files are staged or what runs.
 */
export function SaveConflict({
  plane,
  saving,
  onSaved,
}: {
  plane: PlaneId;
  saving: PlaneSaving;
  onSaved?: () => void;
}) {
  const { running, said, empty, files: stoppedIn } = useResolvePress(plane);
  /** Which button is at work and which are off, known in a tab opened after the press too. */
  const work = (which: ResolveStep): Pick<NoticeAction, "pending" | "unavailable"> => ({
    pending: running === which,
    unavailable: running !== undefined && running !== which,
  });
  /** The person's choice for each settings key in conflict, by its file, its key and the two
   *  values it was made between: a folder made again with another value asks again. */
  const [picks, setPicks] = useState<Record<string, "ours" | "theirs">>({});

  const step = (which: "start" | "continue" | "skip" | "abort") => {
    if (!beginResolveStep(plane, which)) return;
    const files = [...new Set([...stoppedIn, ...saving.conflicts])];
    const keys = (saving.resolving?.keys ?? []).flatMap((one) => {
      const pick = picks[keyId(one)];
      return pick === undefined
        ? []
        : [{ file: one.file, key: one.key, theirs: pick === "theirs" }];
    });
    const failed = (words: string) =>
      endResolveStep(plane, { said: { step: which, outcome: "failed", words } });
    void commands
      .settleSaveConflict(plane, which, files, keys)
      .then((answer) => {
        if (answer.status === "error") {
          failed(answer.error);
          return;
        }
        const got = answer.data;
        const over = got.outcome === "saved" || got.outcome === "aborted";
        if (over) setPicks({});
        endResolveStep(plane, {
          said: { step: which, outcome: got.outcome, words: got.said },
          empty: got.outcome === "empty",
          ...(over ? { files: [] } : got.outcome === "stopped" ? { files: got.files } : {}),
        });
        if (got.outcome === "saved") onSaved?.();
      })
      .catch((err: unknown) => failed(String(err)))
      .finally(tellSaved);
  };

  const inAChat = () => {
    if (!beginResolveStep(plane, "chat")) return;
    const failed = (words: string) =>
      endResolveStep(plane, { said: { step: "chat", outcome: "failed", words } });
    void commands
      .resolveSaveInAChat(plane, FIX_STARTING_SIZE.columns, FIX_STARTING_SIZE.rows)
      .then((answer) => {
        if (answer.status === "error") {
          failed(answer.error);
          return;
        }
        endResolveStep(plane, {});
        tellFixStarted(plane, answer.data);
      })
      .catch((err: unknown) => failed(String(err)));
  };

  const files = saving.conflicts.length > 0 && (
    <ul className="saving-files" aria-label="Where it conflicts">
      {saving.conflicts.map((path) => {
        // The settings file is merged key by key: the keys both machines changed are named
        // beside it, and only the file is ever handed to Continue (#5824).
        const keys = saving.conflictKeys[path];
        return <li key={path}>{keys?.length ? `${path}: ${keys.join(", ")}` : path}</li>;
      })}
    </ul>
  );
  const outcome = said !== undefined && <span className="alert-said">{said.words}</span>;
  const terminal: NoticeAction = {
    label: "Open terminal here",
    onPress: () => askWayOut(plane, "terminal"),
  };

  // From the press until the core answers, whatever the standing says meanwhile: it calls the
  // resolve open as soon as its record is written, a moment before the folder is ready.
  if (running === "start") {
    const n = saving.behind ?? 0;
    const incoming =
      n === 0
        ? "the remote's commits"
        : `${n === 1 ? "1 commit" : `${n} commits`} from ${saving.branch}`;
    return (
      <Notice
        cause="saving-resolve-making"
        running
        fixes={[{ label: "Resolve", onPress: () => undefined, ...work("start") }]}
        under={files || undefined}
      >
        {`Making the resolve folder and bringing ${incoming} into it… You can go on working meanwhile; saves wait.`}
      </Notice>
    );
  }
  if (saving.stoppedBy === "resolve") {
    const open = saving.resolving ?? undefined;
    const folder = open?.folder;
    const waitsOn = open?.waitsOn ?? [];
    const behind = open?.behind ?? 0;
    const count = saving.conflicts.length;
    const marked = saving.conflicts.filter(
      (path) => !(saving.resolving?.keys ?? []).some((one) => one.file === path),
    );
    const chat: NoticeAction = { label: "Resolve in a chat", onPress: inAChat, ...work("chat") };
    const carryOn: NoticeAction = {
      label: "Continue",
      onPress: () => step("continue"),
      ...work("continue"),
    };
    const abort: NoticeAction = { label: "Abort", onPress: () => step("abort"), ...work("abort") };
    const skip: NoticeAction = { label: "Skip", onPress: () => step("skip"), ...work("skip") };
    const keys = saving.resolving?.keys ?? [];
    const settled = open?.settled ?? false;
    // Out of date and untouched, its files still hold their markers, and Continue refuses those.
    const continues = behind === 0 || (open?.edited ?? false) || marked.length === 0;
    const pick = (one: SaveKey, picked: "ours" | "theirs") =>
      setPicks((was) => ({ ...was, [keyId(one)]: picked }));
    const choices = (
      <>
        {files}
        {keys.map((one) => (
          <KeyChoice
            key={keyId(one)}
            choice={one}
            settled={settled}
            picked={picks[keyId(one)]}
            onPick={(picked) => pick(one, picked)}
          />
        ))}
      </>
    );
    return (
      <Notice
        cause="saving-resolving"
        tone="trouble"
        fixes={
          empty
            ? [skip, abort]
            : marked.length === 0
              ? [carryOn, abort]
              : continues
                ? [chat, carryOn, abort]
                : [chat, abort]
        }
        link={{
          label: "Open terminal in the folder",
          onPress: () => askWayOut(plane, "terminal", folder),
        }}
        under={choices}
      >
        {open !== undefined &&
          openForADay(open.since, clockNow()) &&
          `Open since ${whenSaid(open.since, new Date(clockNow()))}. `}
        {settled &&
          "You settled an earlier conflict, and a save made here since changes the same lines. Abort drops what you settled, and changes nothing in the project. "}
        {waitsOn.length > 0 ? (
          <Stopped held={waitsOn} step={empty ? "Skip" : "Continue"} />
        ) : behind > 0 ? (
          outOfDateSaid(saving.branch, behind, open, continues)
        ) : (
          <Ready count={count} byKey={marked.length === 0} folder={folder} />
        )}
        {waitsOn.length === 0 &&
          behind === 0 &&
          open?.remade != null &&
          ` Made again ${remadeSaid(open.remade)} from ${saving.branch}'s latest commits, since nothing in it was edited.`}
        {/* What Resolve itself answers is this Notice, so it is not said twice; nor is a step
            stopped by a held file, which it says above for as long as the file is held. */}
        {!(said?.step === "start" && said.outcome === "stopped") &&
          said?.outcome !== "waits" &&
          outcome}
      </Notice>
    );
  }
  if (saving.stoppedBy === "rebase" || saving.stoppedBy === "merge") {
    const stop = saving.stoppedBy === "merge" ? "merge" : "replay";
    const chat: NoticeAction = { label: "Resolve in a chat", onPress: inAChat, ...work("chat") };
    const carryOn: NoticeAction = {
      label: "Continue",
      onPress: () => step("continue"),
      ...work("continue"),
    };
    const abort: NoticeAction = { label: "Abort", onPress: () => step("abort"), ...work("abort") };
    const skip: NoticeAction = { label: "Skip", onPress: () => step("skip"), ...work("skip") };
    return (
      <Notice
        cause="saving-resolving"
        tone="trouble"
        fixes={
          empty
            ? [skip, abort]
            : saving.conflicts.length > 0
              ? [chat, carryOn, abort]
              : [carryOn, abort]
        }
        link={terminal}
        under={files || undefined}
      >
        {saving.conflicts.length > 0
          ? `The ${stop} is stopped on a conflict. Settle the files below, in a chat or by hand, then Continue. Abort puts the project back where it was.`
          : `The ${stop} is stopped, with nothing left in conflict. Continue carries it on, and Abort puts the project back where it was.`}
        {outcome}
      </Notice>
    );
  }
  if (saving.toResolve == null) return null;
  const resolve: NoticeAction = {
    label: "Resolve",
    onPress: () => step("start"),
    ...work("start"),
  };
  return (
    <Notice
      cause="saving-resolve-offered"
      tone="trouble"
      fixes={[resolve]}
      under={files || undefined}
    >
      {
        "Resolve brings the remote's commits and this project's own together in a resolve folder beside the project, for you or a chat to settle. Chats go on working meanwhile, but saves wait until it is done."
      }
      {outcome}
    </Notice>
  );
}

/** What is said of a folder the remote has moved past: why it was kept, and what is next. */
function outOfDateSaid(
  branch: string | null,
  behind: number,
  open: PlaneSaving["resolving"],
  continues: boolean,
): string {
  const lead = `The resolve folder is out of date: ${branch} has ${behind === 1 ? "1 commit" : `${behind} commits`} it does not hold.`;
  if (open?.edited)
    return `${lead} Your edits in it are kept. Continue commits them, then brings the newer commits in. If those change the same lines, a new resolve opens.`;
  const why = open?.settled
    ? " It holds what you settled, so purlis does not make it again."
    : open?.chatOpen
      ? " It is kept as it is while the chat you started to settle it is open."
      : "";
  const next = continues
    ? "Continue brings the newer commits in after what it holds."
    : "Settle the files in it and Continue appears, or Abort and press Resolve again to start from the newer commits.";
  return `${lead}${why} ${next}`;
}

/** When the folder was made again: "at 14:32" today, "yesterday, 14:32" and the day before that. */
function remadeSaid(at: number): string {
  const now = new Date(clockNow());
  const when = whenSaid(at, now);
  return new Date(at * 1000).toDateString() === now.toDateString() ? `at ${when}` : when;
}

/** The folder is ready: what conflicts in it, and the next step. */
function Ready({
  count,
  byKey,
  folder,
}: {
  count: number;
  /** Whether only settings keys are left, which are chosen here and not in the folder. */
  byKey: boolean;
  folder: string | undefined;
}) {
  return (
    <>
      {count === 0
        ? "The resolve folder is ready, and nothing in it conflicts any more. "
        : `The resolve folder is ready, and ${count === 1 ? "1 file conflicts" : `${count} files conflict`} in it. Next: `}
      {count > 0 &&
        (byKey ? (
          "choose a value for each setting below. Then "
        ) : (
          <>
            settle {count === 1 ? "it" : "them"} in a chat, or by hand in <code>{folder}</code>.
            Then{" "}
          </>
        ))}
      Continue saves the result. Abort removes the folder and changes nothing here. Every save of
      this project waits until you do one of them.
    </>
  );
}

/** Continue or Skip was pressed while a file the save holds back is in its way (ruling 18,
 *  #10573). */
function Stopped({ held, step }: { held: readonly string[]; step: "Continue" | "Skip" }) {
  const one = held.length === 1;
  return (
    <>{`${step} stopped, and nothing moved: ${held.join(", ")} ${one ? "is" : "are"} held back, and the result changes ${one ? "it" : "them"} too. Settle ${one ? "that file" : "those files"} first, then press ${step}. The resolve folder and your edits are kept.`}</>
  );
}

/** Which settings key a choice is for, and between which values, as one string. */
function keyId(one: SaveKey): string {
  return JSON.stringify([one.file, one.key, one.ours, one.theirs]);
}

/** A value as the choice says it: the TOML, or that the side removed the key. */
function valueSaid(value: string | null): string {
  return value ?? "removed";
}

/**
 * **One settings key both machines changed, chosen by its value** (#5852): this machine's or the
 * remote's, as the TOML says it. The file never holds a marker; Continue writes the choice.
 */
export function KeyChoice({
  choice,
  settled = false,
  picked,
  onPick,
}: {
  choice: SaveKey;
  /** Whether the side merged in is what the person settled before, not the remote's own. */
  settled?: boolean;
  picked: "ours" | "theirs" | undefined;
  onPick: (pick: "ours" | "theirs") => void;
}) {
  return (
    <RadioGroup
      aria-label={`${choice.key} in ${choice.file}`}
      value={picked ?? null}
      onChange={(value) => onPick(value === "theirs" ? "theirs" : "ours")}
      className="saving-key"
    >
      <span className="saving-key-name">{`${choice.key} in ${choice.file}`}</span>
      <Radio value="ours">{`This machine's: ${valueSaid(choice.ours)}`}</Radio>
      <Radio value="theirs">
        {`${settled ? "What you settled" : "The remote's"}: ${valueSaid(choice.theirs)}`}
      </Radio>
    </RadioGroup>
  );
}
