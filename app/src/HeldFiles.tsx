// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState, type ReactNode } from "react";
import {
  commands,
  type PlaneId,
  type PlaneSaving,
  type SecretAt,
  type SecretFound,
  type SecretSettled,
} from "./bindings";
import {
  asksTwice,
  confirmSaid,
  findingSaid,
  heldAgo,
  heldSaid,
  holdsKey,
  stuckSaid,
  urgentFirst,
} from "./heldWords";
import { forgetHeld, holdHeldPress, noteHeld, useHeldNotes, useHeldPress } from "./heldPress";
import { Notice, type NoticeAction } from "./Notice";
import { clockNow } from "./rowClock";
import { tellSaved, whileSaving } from "./saving";
import { showSettingsLink } from "./settings/show";
import { Button } from "./ui/button/Button";
import { AlertDialog } from "./ui/dialog/Dialog";
import { Disclosure } from "./ui/disclosure/Disclosure";
import { CHOOSE_EDITOR, NO_EDITOR, yourEditor } from "./yourEditor";

/** How many held files the view draws whole; from the next one on, all but the red ones fold. */
const DRAWN_WHOLE = 5;

const NOT_A_SECRET = "Not a secret";

/**
 * **The files a save holds back, and the person's answers** (ADR 0141, #10580): one Notice each,
 * whatever stage the save is at. Red ones first: a file every push waits on, then a key.
 *
 * - **Not a secret** lets one value through in that one file and saves it. It is sent by the mark
 *   of the value drawn here, so one that changed since is not marked, and the Notice says so. A
 *   key, a value that looks random and one purlis cannot point to ask once more first.
 * - **Include** saves a new file too large to check, alone and as it is. **Ignore** names it in the
 *   project's `.gitignore`. Neither asks twice: each says what it does before the press.
 * - **Open the file** starts the person's editor at the line. The core opens only a file its own
 *   reading names.
 *
 * Never a value: the core sends none. From six files on, all but the red ones
 * fold into groups.
 */
export function HeldFiles({
  plane,
  secrets,
  saving,
  stuck,
  waitsOn,
  beside,
  busy,
  off,
  onSaid,
}: {
  plane: PlaneId;
  secrets: readonly SecretAt[];
  /** How the project saves, for what the confirmation says it costs. */
  saving: Pick<PlaneSaving, "mode" | "pushes" | "branch" | "request">;
  /** While no save reaches the team: the Notices do not say that the rest is saved. */
  stuck: boolean;
  /** The held files every push waits on, since an incoming commit changes them too. */
  waitsOn: readonly string[];
  /** Whether it changes only files that wait with those, and not those. */
  beside: boolean;
  /** While a save runs: an answer waits for it. */
  busy: boolean;
  /** Why the project's files are not written, when it is read-only. */
  off?: string;
  /** What an answer that saved the file came to, for the view's own result. */
  onSaid: (lines: string[]) => void;
}) {
  /** What the last press on a file came to, before why it is held back. */
  const note = useHeldNotes(plane);
  /** The lines settled here, of a file another value still holds back. */
  const [settled, setSettled] = useState<Readonly<Record<string, readonly string[]>>>({});
  /** The files a press found nothing in any more. */
  const [clean, setClean] = useState<readonly string[]>([]);
  const [asking, setAsking] = useState<{ path: string; found: SecretFound }>();
  const sending = useHeldPress(plane);
  const setSending = (act: string | undefined) => holdHeldPress(plane, act);

  // What was said of a file is said of the time it is held now: one saved and held again, or
  // holding one value more than before, starts afresh.
  const [drawnFor, setDrawnFor] = useState(secrets);
  if (secrets !== drawnFor) {
    setDrawnFor(secrets);
    const values = (of: readonly SecretAt[]) =>
      new Map(of.map((one) => [one.path, one.findings.length]));
    const before = values(drawnFor);
    const now = values(secrets);
    setSettled((was) =>
      kept(was, (path) => (now.get(path) ?? Infinity) <= (before.get(path) ?? Infinity)),
    );
    setClean((was) => was.filter((path) => before.has(path) || !now.has(path)));
  }

  const say = (path: string, words: string | undefined) => noteHeld(plane, path, words);
  useEffect(() => {
    forgetHeld(
      plane,
      secrets.map((one) => one.path),
    );
  }, [plane, secrets]);

  const open = (path: string) => {
    const editor = yourEditor();
    if (editor === undefined) {
      say(path, NO_EDITOR);
      return;
    }
    say(path, undefined);
    void commands
      .openBlockedFile(plane, path, editor)
      .then((done) => {
        if (done.status === "error") say(path, done.error);
      })
      .catch((err: unknown) => say(path, String(err)));
  };

  const mark = async (path: string, found: SecretFound) => {
    setAsking(undefined);
    setSending(found.mark);
    say(path, undefined);
    try {
      const got = await whileSaving(plane, () => commands.markNotASecret(plane, path, found.mark));
      if (got.status === "error") {
        say(path, got.error);
        return;
      }
      const { outcome, lines } = got.data;
      if (outcome === "saved")
        onSaid([
          `Saved ${path}. The value it was held back for is marked not a secret, in this file only.`,
        ]);
      else if (outcome === "more")
        setSettled((was) => ({
          ...was,
          [path]: [
            ...(was[path] ?? []),
            `${found.line === null ? "No line" : `Line ${found.line}`}: marked not a secret`,
          ],
        }));
      else if (outcome === "changed")
        say(
          path,
          `${path} changed after you were shown it, so nothing was marked. Open the file, then choose again.`,
        );
      else if (outcome === "clean") setClean((was) => [...was.filter((one) => one !== path), path]);
      else if (outcome === "unpushed")
        onSaid([
          `${path} is committed here with the value marked not a secret, and it is not pushed yet.`,
          ...lines,
        ]);
      else if (outcome === "unsaved") onSaid(lines);
      else say(path, lines.join(" "));
    } catch (err: unknown) {
      say(path, String(err));
    } finally {
      setSending(undefined);
      tellSaved();
    }
  };
  /** Sends *Include* or *Ignore* on a file held back for its size, and says what it came to. */
  const settle = async (
    path: string,
    act: "include" | "ignore",
    done: (came: SecretSettled) => string[] | undefined,
  ) => {
    setSending(`${act}:${path}`);
    say(path, undefined);
    try {
      const got = await whileSaving(plane, () =>
        act === "include"
          ? commands.includeLargeFile(plane, path)
          : commands.ignoreLargeFile(plane, path),
      );
      if (got.status === "error") {
        say(path, got.error);
        return;
      }
      // A refusal is said on the file's own Notice while it has one, and in the view otherwise.
      const words = done(got.data) ?? got.data.lines;
      if (got.data.outcome === "refused") say(path, words.join(" "));
      else onSaid(words);
    } catch (err: unknown) {
      say(path, String(err));
    } finally {
      setSending(undefined);
      tellSaved();
    }
  };
  const include = (path: string) =>
    settle(path, "include", ({ outcome, lines }) => {
      if (outcome === "saved") return [`Saved ${path}, unchecked.`];
      if (outcome === "unpushed")
        return [`${path} is committed here, unchecked, and it is not pushed yet.`, ...lines];
      return undefined;
    });
  const ignore = (path: string) =>
    settle(path, "ignore", ({ outcome, lines }) => {
      if (outcome === "ignored") return [`Added ${path} to .gitignore, and saved that.`];
      if (outcome === "ignored-unsaved")
        // The core says last why the line is not saved now.
        return [
          `Added ${path} to .gitignore. The next save takes that change.`,
          ...lines.slice(-1),
        ];
      // `ignored-unpushed` too: what the save said is why it stopped.
      return undefined;
    });

  const answer = (path: string, found: SecretFound) => {
    if (asksTwice(found)) setAsking({ path, found });
    else void mark(path, found);
  };
  const answerLabel = (found: SecretFound) =>
    asksTwice(found) ? `${NOT_A_SECRET}…` : NOT_A_SECRET;

  /** The press at work says so; every other one waits for it, as for a save. */
  const working = (act: string) => ({
    pending: sending === act,
    unavailable: sending !== act && (busy || sending !== undefined),
  });

  const drawn = (one: SecretAt) => {
    const [only, ...others] = one.findings;
    const gone = settled[one.path] ?? [];
    const listed = others.length > 0 || (gone.length > 0 && only !== undefined);
    const fixes: [NoticeAction, ...NoticeAction[]] = [
      { label: "Open the file", onPress: () => open(one.path) },
    ];
    if (only !== undefined && !listed)
      fixes.push({
        label: answerLabel(only),
        onPress: () => answer(one.path, only),
        ...working(only.mark),
        off,
      });
    if (one.large != null)
      fixes.push(
        {
          label: "Ignore",
          onPress: () => void ignore(one.path),
          ...working(`ignore:${one.path}`),
          off,
        },
        {
          label: "Include",
          onPress: () => void include(one.path),
          ...working(`include:${one.path}`),
          off: off ?? one.large.includeOff ?? undefined,
        },
      );
    const stops = waitsOn.includes(one.path);
    const ago = heldAgo(one, clockNow());
    const words = note[one.path];
    return (
      <Notice
        key={one.path}
        cause={`held-file:${one.path}`}
        tone={stops || holdsKey(one) ? "trouble" : "attention"}
        label={one.path}
        fixes={fixes}
        // With no editor chosen, Open the file's answer goes where one is chosen (SE-22).
        link={
          words === NO_EDITOR
            ? {
                label: "Choose your editor",
                onPress: () => showSettingsLink(CHOOSE_EDITOR, plane),
              }
            : undefined
        }
        under={
          listed ? (
            <ul className="saving-found" aria-label={`Values in ${one.path}`}>
              {/* Two values of one line read alike, so the place in the list tells them apart. */}
              {gone.map((line, at) => (
                <li key={`${at} ${line}`}>{line}</li>
              ))}
              {one.findings.map((found) => (
                <li key={found.mark}>
                  <span>{findingSaid(found)}</span>
                  <Button
                    size="sm"
                    aria-label={`${answerLabel(found)}: ${found.line === null ? "no line" : `line ${found.line}`}`}
                    onPress={() => answer(one.path, found)}
                    pending={working(found.mark).pending}
                    unavailable={working(found.mark).unavailable}
                    isDisabled={off !== undefined}
                    tooltip={off}
                  >
                    {answerLabel(found)}
                  </Button>
                </li>
              ))}
            </ul>
          ) : undefined
        }
      >
        {[
          words,
          stops ? stuckSaid(one.path, beside) : undefined,
          heldSaid(one, stuck, gone.length),
          one.was === null ? undefined : `Until then it stays saved as ${one.was}.`,
          ago === undefined ? undefined : `${ago[0].toUpperCase()}${ago.slice(1)}.`,
        ]
          .filter((part) => part !== undefined)
          .join(" ")}
      </Notice>
    );
  };

  const { urgent, rest } = urgentFirst(secrets, waitsOn);
  const folds = secrets.length > DRAWN_WHOLE;
  const folded = folds ? rest : [];
  const group = (title: string, files: SecretAt[]): ReactNode =>
    files.length > 0 && (
      <Disclosure label={`${title} · ${files.length === 1 ? "1 file" : `${files.length} files`}`}>
        {files.map((one) => (
          <Disclosure key={one.path} size="sm" label={rowSaid(one)}>
            {drawn(one)}
          </Disclosure>
        ))}
      </Disclosure>
    );
  const confirm = asking && confirmSaid(asking.path, asking.found, saving);
  return (
    <>
      {clean.map((path) => (
        <Notice
          key={`clean:${path}`}
          cause={`held-file-clean:${path}`}
          tone="news"
          label={path}
          onDismiss={() => setClean((was) => was.filter((one) => one !== path))}
        >
          {`${path} changed, and purlis no longer finds a credential in it. Nothing was marked, and the next save takes the file.`}
        </Notice>
      ))}
      {(folds ? urgent : [...urgent, ...rest]).map(drawn)}
      {group(
        "May hold a credential",
        folded.filter((one) => one.reason === "value"),
      )}
      {group(
        "Large",
        folded.filter((one) => one.reason === "large"),
      )}
      {group(
        "purlis cannot check",
        folded.filter((one) => one.reason !== "value" && one.reason !== "large"),
      )}
      {asking !== undefined && confirm !== undefined && (
        <AlertDialog
          onClose={() => setAsking(undefined)}
          title={confirm.title}
          description={
            <>
              {confirm.body.map((words) => (
                <p key={words} className="came-back ui-text-secondary">
                  {words}
                </p>
              ))}
            </>
          }
          main={{
            children: "Save as not a secret",
            variant: "danger",
            onPress: () => void mark(asking.path, asking.found),
          }}
        />
      )}
    </>
  );
}

/** The entries of `of` whose file `keep` keeps. */
function kept<T>(
  of: Readonly<Record<string, T>>,
  keep: (path: string) => boolean,
): Record<string, T> {
  return Object.fromEntries(Object.entries(of).filter(([path]) => keep(path)));
}

/** A folded file: its path, its line or size, and how long it has been held. */
function rowSaid(one: SecretAt): string {
  const line = one.findings[0]?.line;
  const where = line == null ? one.large?.size : `line ${line}`;
  return [one.path, where, heldAgo(one, clockNow())]
    .filter((part) => part !== undefined)
    .join(" · ");
}
