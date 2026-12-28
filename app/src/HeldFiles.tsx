// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState, type ReactNode } from "react";
import {
  commands,
  type PlaneId,
  type PlaneSaving,
  type SecretAt,
  type SecretFound,
} from "./bindings";
import {
  asksTwice,
  confirmSaid,
  findingSaid,
  heldAgo,
  heldSaid,
  holdsKey,
  keysFirst,
} from "./heldWords";
import { Notice, type NoticeAction } from "./Notice";
import { clockNow } from "./rowClock";
import { tellSaved, whileSaving } from "./saving";
import { showSettingsLink } from "./settings/show";
import { Button } from "./ui/button/Button";
import { AlertDialog } from "./ui/dialog/Dialog";
import { Disclosure } from "./ui/disclosure/Disclosure";
import { CHOOSE_EDITOR, NO_EDITOR, yourEditor } from "./yourEditor";

/** How many held files the view draws whole; from the next one on, all but keys fold. */
const DRAWN_WHOLE = 5;

const NOT_A_SECRET = "Not a secret";

/**
 * **The files a save holds back, and the person's answers** (ADR 0141, #10580): one Notice each,
 * keys first and red, whatever stage the save is at.
 *
 * - **Not a secret** lets one value through in that one file and saves it. It is sent by the mark
 *   of the value drawn here, so one that changed since is not marked, and the Notice says so. A
 *   key, a value that looks random and one purlis cannot point to ask once more first.
 * - **Open the file** starts the person's editor at the line. The core opens only a file its own
 *   reading names.
 *
 * Never a value: the core sends none. From six files on, all but keys fold into groups.
 */
export function HeldFiles({
  plane,
  secrets,
  saving,
  stuck,
  busy,
  off,
  onSaid,
}: {
  plane: PlaneId;
  secrets: readonly SecretAt[];
  /** How the project saves, for what the confirmation says it costs. */
  saving: Pick<PlaneSaving, "mode" | "branch" | "request">;
  /** While no save reaches the team: the Notices do not say that the rest is saved. */
  stuck: boolean;
  /** While a save runs: an answer waits for it. */
  busy: boolean;
  /** Why the project's files are not written, when it is read-only. */
  off?: string;
  /** What an answer that saved the file came to, for the view's own result. */
  onSaid: (lines: string[]) => void;
}) {
  /** What the last press on a file came to, before why it is held back. */
  const [note, setNote] = useState<Readonly<Record<string, string>>>({});
  /** The lines settled here, of a file another value still holds back. */
  const [settled, setSettled] = useState<Readonly<Record<string, readonly string[]>>>({});
  /** The files a press found nothing in any more. */
  const [clean, setClean] = useState<readonly string[]>([]);
  const [asking, setAsking] = useState<{ path: string; found: SecretFound }>();
  const [sending, setSending] = useState<string>();

  // What was said of a file is said of the time it is held now: one saved and held again, or
  // holding one value more than before, starts afresh.
  const [drawnFor, setDrawnFor] = useState(secrets);
  if (secrets !== drawnFor) {
    setDrawnFor(secrets);
    const values = (of: readonly SecretAt[]) =>
      new Map(of.map((one) => [one.path, one.findings.length]));
    const before = values(drawnFor);
    const now = values(secrets);
    setNote((was) => kept(was, (path) => now.has(path)));
    setSettled((was) =>
      kept(was, (path) => (now.get(path) ?? Infinity) <= (before.get(path) ?? Infinity)),
    );
    setClean((was) => was.filter((path) => before.has(path) || !now.has(path)));
  }

  const say = (path: string, words: string | undefined) =>
    setNote((was) => {
      const rest = kept(was, (of) => of !== path);
      return words === undefined ? rest : { ...rest, [path]: words };
    });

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
  const answer = (path: string, found: SecretFound) => {
    if (asksTwice(found)) setAsking({ path, found });
    else void mark(path, found);
  };
  const answerLabel = (found: SecretFound) =>
    asksTwice(found) ? `${NOT_A_SECRET}…` : NOT_A_SECRET;

  /** The press at work says so; every other one waits for it, as for a save. */
  const atWork = (found: SecretFound) => sending === found.mark;
  const waits = (found: SecretFound) => !atWork(found) && (busy || sending !== undefined);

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
        pending: atWork(only),
        unavailable: waits(only),
        off,
      });
    const ago = heldAgo(one, clockNow());
    const words = note[one.path];
    return (
      <Notice
        key={one.path}
        cause={`held-file:${one.path}`}
        tone={holdsKey(one) ? "trouble" : "attention"}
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
              {gone.map((line) => (
                <li key={line}>{line}</li>
              ))}
              {one.findings.map((found) => (
                <li key={found.mark}>
                  <span>{findingSaid(found)}</span>
                  <Button
                    size="sm"
                    aria-label={`${answerLabel(found)}: ${found.line === null ? "no line" : `line ${found.line}`}`}
                    onPress={() => answer(one.path, found)}
                    pending={atWork(found)}
                    unavailable={waits(found)}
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
          heldSaid(one, stuck, gone.length),
          one.was === null ? undefined : `Until then it stays saved as ${one.was}.`,
          ago === undefined ? undefined : `${ago[0].toUpperCase()}${ago.slice(1)}.`,
        ]
          .filter((part) => part !== undefined)
          .join(" ")}
      </Notice>
    );
  };

  const all = keysFirst(secrets);
  const folds = all.length > DRAWN_WHOLE;
  const rest = folds ? all.filter((one) => !holdsKey(one)) : [];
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
      {(folds ? all.filter(holdsKey) : all).map(drawn)}
      {group(
        "May hold a credential",
        rest.filter((one) => one.reason === "value"),
      )}
      {group(
        "purlis cannot check",
        rest.filter((one) => one.reason !== "value"),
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

/** A folded file: its path, its line and how long it has been held. */
function rowSaid(one: SecretAt): string {
  const line = one.findings[0]?.line;
  return [one.path, line == null ? undefined : `line ${line}`, heldAgo(one, clockNow())]
    .filter((part) => part !== undefined)
    .join(" · ");
}
