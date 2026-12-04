// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type AnswersShown, type PlaneId } from "./bindings";
import { Notice, type NoticeAction } from "./Notice";
import { askSettingsLink } from "./settings/links";
import { SEALED_ANSWERS } from "./settings/Answers";

/** What the Notice says of the nevers imported from the old files. */
export function importedSays(nevers: readonly string[]): string {
  const count = nevers.length === 1 ? "1 never" : `${nevers.length} nevers`;
  return `purlis sealed the ${count} you said before: ${nevers.join(", ")}. They hold as they did. The files they were kept in are safe to delete, and doctor lists them.`;
}

/** What the Notice says where the answers are in the deny state. */
export function denySays(deny: readonly string[]): string {
  return `Your answers for this project are in the deny state, so nothing they allow holds: ${deny.join("; ")}. Accepting again in the window mends it.`;
}

/** What the Notice says where an owner record in the store is missing or was changed (Q339.8). */
export const OWNER_RECORDS_LOST_SAYS =
  "A record of which chat owns a branch or folder in this project is missing or was changed outside purlis. purlis treats what it named as no chat's, and records no new owner here until you forget the lost records. Press Forget the lost owner records to go on: purlis forgets who owned those branches and folders, and the next chat to claim one owns it.";

/** The press that forgets them: the Notice's way out (#7748). */
export const FORGET_LOST_OWNER_RECORDS = "Forget the lost owner records";

/**
 * What the Notice says where the repository at the project's folder is not the one purlis
 * recorded (#8761): the committed policy reads strict until the person records it.
 */
export const ROOT_GIT_UNRECORDED_SAYS =
  "The repository at this project's folder is not the one purlis recorded for it, so purlis reads none of the policy committed there and the project runs as strict. A chat may have made it, so look at the folder's .git before you record it. If you made or removed it yourself, for example with git init, press Record this repository: what the .git holds when you press is what purlis trusts from then on, and no chat can change it after. If you did not, put the folder back as it was: the project stays strict until it matches.";

/**
 * What the Notice says where the repository is not the one recorded and chats kept running from
 * before this window opened, whose sandbox purlis cannot vouch for, may write it (#8892): Record
 * this repository is refused until each has restarted. Every chat purlis starts now is kept from
 * writing the repository, whether or not it was there as the chat started.
 */
export const ROOT_GIT_UNHELD_SAYS =
  "The repository at this project's folder is not the one purlis recorded for it, so purlis reads none of the policy committed there and the project runs as strict. Some chats kept running from before this window opened, and purlis cannot tell that they cannot write to it, so purlis records it only once each has restarted. Press Restart chats: each restarts when its turn ends. Then look at the folder's .git and press Record this repository. What it holds when you press is what purlis trusts from then on. If a chat may have left a program running, end that program yourself, or log out or restart the computer, first: restarting purlis does not end it.";

/** The press that restarts those chats: the Notice's first way out (#8892). */
export const RESTART_CHATS = "Restart chats";

/** The press that records it: the Notice's way out (#8761). */
export const RECORD_ROOT_GIT = "Record this repository";

/**
 * What the Notice says while purlis has not looked again since it recorded the repository
 * (#8892): crash safety, so a record purlis wrote just before it quit stays strict until it looks.
 * The look waits only for chats kept running from before this window opened.
 */
export const ROOT_GIT_SETTLING_SAYS =
  "purlis recorded the repository at this project's folder and has not yet checked it again, so purlis reads none of the policy committed there and the project runs as strict. It checks once no chat runs that kept running from before this window opened. Press Restart chats if it is offered: each restarts when its turn ends. A chat you end counts too.";

/**
 * What the Notice says where the project's folder is inside a repository purlis did not record,
 * or a .git stands between them (#8892): recording this folder does not change it.
 */
export const ROOT_GIT_ABOVE_SAYS =
  "This project's folder is inside a repository purlis did not record, or a .git stands between the folder and that repository, so purlis reads none of the policy committed there and the project runs as strict. Recording this folder does not change that. Open the repository's own folder as a project and record it there, or remove the .git between if you did not make it.";

/**
 * What the Notice says where the .git at the project's folder is a file or a link (#8892): it
 * names a repository elsewhere, and Record this repository refuses it.
 */
export const ROOT_GIT_NOT_A_FOLDER_SAYS =
  "The .git at this project's folder is a file or a link, which names a repository somewhere else, so purlis reads none of the policy committed there and the project runs as strict. purlis records only a .git folder. Open the repository's own folder as a project and record it there, or remove the .git if you did not make it.";

/** How often the answers are read again after Restart chats, and how many times at most. */
const RESTART_LOOK_EVERY_MS = 2000;
const RESTART_LOOKS = 150;

/** Whether `data` is the shape the core answers: a window under test may answer anything. */
function readable(data: unknown): data is AnswersShown {
  const shown = data as Partial<AnswersShown> | null | undefined;
  return (
    shown !== null &&
    shown !== undefined &&
    typeof shown.state === "string" &&
    Array.isArray(shown.deny) &&
    Array.isArray(shown.imported) &&
    Array.isArray(shown.notices)
  );
}

/**
 * **What the sealed answers say at a project's window** (M75-07a, #7015): the nevers imported from
 * the old files (once, listed), the deny state and why, an owner record that is missing or was
 * changed (Q339.8, #7748), a repository at the project's folder that is not the one purlis
 * recorded (#8761), a repository above it purlis did not record or chats still restarting since
 * one was recorded (#8892), and what purlis can't do (no keyring). Each is a standing line with
 * Dismiss, and the deny state's way out is Settings' Sealed answers, where the cause is told in
 * full and the device id confirmed. A lost owner record's way out is the person's press of Forget
 * the lost owner records, here, and a repository not recorded's is the person's press of Record
 * this repository. Reading the state registers the project and imports the nevers,
 * so it is the first thing the window asks.
 */
export function AnswersNotices({
  plane,
  restartThem,
}: {
  plane: PlaneId;
  /** The window's restart of each chat named, when its turn ends (#8892). */
  restartThem?: (sessions: readonly number[]) => void;
}) {
  const [shown, setShown] = useState<AnswersShown>();
  /** Counts the person's presses of Restart chats: each one reads the answers again until
   *  every chat holds the repository (#8892). */
  const [restartsAsked, setRestartsAsked] = useState(0);
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(new Set());
  const [forgetting, setForgetting] = useState(false);
  const [forgetFailed, setForgetFailed] = useState<string>();
  const [recording, setRecording] = useState(false);
  const [recordFailed, setRecordFailed] = useState<string>();
  useEffect(() => {
    let gone = false;
    void commands
      .answersShown(plane)
      .then((done) => {
        if (!gone && done.status === "ok" && readable(done.data)) setShown(done.data);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [plane]);
  useEffect(() => {
    if (restartsAsked === 0) return;
    let gone = false;
    let looks = 0;
    // Each chat restarts when its turn ends, so the answers are read again for a while.
    const timer = setInterval(() => {
      looks += 1;
      if (looks > RESTART_LOOKS) clearInterval(timer);
      void commands
        .answersShown(plane)
        .then((done) => {
          if (gone || done.status !== "ok" || !readable(done.data)) return;
          setShown(done.data);
          if (done.data.root_git_unheld.length === 0) clearInterval(timer);
        })
        .catch(() => undefined);
    }, RESTART_LOOK_EVERY_MS);
    return () => {
      gone = true;
      clearInterval(timer);
    };
  }, [plane, restartsAsked]);
  if (shown === undefined) return null;
  const unheld = shown.root_git_unheld ?? [];
  const restart =
    restartThem !== undefined && unheld.length > 0
      ? {
          label: RESTART_CHATS,
          onPress: () => {
            restartThem(unheld);
            setRestartsAsked((asked) => asked + 1);
          },
        }
      : undefined;
  const dismiss = (cause: string) => setDismissed((was) => new Set(was).add(cause));
  const forget = () => {
    if (forgetting) return;
    setForgetting(true);
    setForgetFailed(undefined);
    void commands
      .forgetLostOwnerRecords(plane)
      .then((done) => {
        if (done.status === "ok" && readable(done.data)) setShown(done.data);
        else if (done.status === "error") setForgetFailed(done.error);
      })
      .catch((why: unknown) => setForgetFailed(String(why)))
      .finally(() => setForgetting(false));
  };
  const record = () => {
    if (recording) return;
    setRecording(true);
    setRecordFailed(undefined);
    void commands
      .recordRootGit(plane)
      .then((done) => {
        if (done.status === "ok" && readable(done.data)) setShown(done.data);
        else if (done.status === "error") setRecordFailed(done.error);
      })
      .catch((why: unknown) => setRecordFailed(String(why)))
      .finally(() => setRecording(false));
  };
  const link = {
    label: "Show sealed answers",
    onPress: () => askSettingsLink(plane, { group: "project.sandbox", setting: SEALED_ANSWERS }),
  };
  const lines: {
    cause: string;
    tone: "news" | "attention" | "trouble";
    label: string;
    text: string;
    link?: typeof link;
    fixes?: readonly [NoticeAction, ...NoticeAction[]];
  }[] = [];
  if (shown.import_failed !== null) {
    lines.push({
      cause: "answers-import-failed",
      tone: "trouble",
      label: "Nevers not imported",
      text: shown.import_failed,
      link,
    });
  }
  if (shown.state === "deny") {
    lines.push({
      cause: `answers-deny:${shown.deny.join("|")}`,
      tone: "trouble",
      label: "Answers in the deny state",
      text: denySays(shown.deny),
      link,
    });
  }
  if (shown.owner_records_lost === true) {
    lines.push({
      cause: "answers-owner-records-lost",
      tone: "trouble",
      label: "Owner records lost",
      text: OWNER_RECORDS_LOST_SAYS,
      fixes: [{ label: FORGET_LOST_OWNER_RECORDS, onPress: forget, busy: forgetting }],
      link,
    });
  }
  if (shown.root_git_unrecorded === true && shown.root_git_not_a_folder === true) {
    lines.push({
      cause: "answers-root-git-not-a-folder",
      tone: "trouble",
      label: "Repository not recorded",
      text: ROOT_GIT_NOT_A_FOLDER_SAYS,
      link,
    });
  } else if (shown.root_git_unrecorded === true) {
    lines.push(
      restart !== undefined
        ? {
            cause: "answers-root-git-unrecorded",
            tone: "trouble",
            label: "Repository not recorded",
            text: ROOT_GIT_UNHELD_SAYS,
            fixes: [restart],
          }
        : {
            cause: "answers-root-git-unrecorded",
            tone: "trouble",
            label: "Repository not recorded",
            text: ROOT_GIT_UNRECORDED_SAYS,
            fixes: [{ label: RECORD_ROOT_GIT, onPress: record, busy: recording }],
          },
    );
  }
  if (shown.root_git_settling === true) {
    lines.push({
      cause: "answers-root-git-settling",
      tone: "attention",
      label: "Repository being checked",
      text: ROOT_GIT_SETTLING_SAYS,
      ...(restart !== undefined ? { fixes: [restart] as const } : {}),
    });
  }
  if (shown.root_git_above === true) {
    lines.push({
      cause: "answers-root-git-above",
      tone: "trouble",
      label: "Repository not recorded",
      text: ROOT_GIT_ABOVE_SAYS,
      link,
    });
  }
  if (recordFailed !== undefined) {
    lines.push({
      cause: `answers-root-git-not-recorded:${recordFailed}`,
      tone: "trouble",
      label: "Repository not recorded",
      text: recordFailed,
    });
  }
  if (forgetFailed !== undefined) {
    lines.push({
      cause: `answers-owner-records-not-forgotten:${forgetFailed}`,
      tone: "trouble",
      label: "Owner records not forgotten",
      text: forgetFailed,
      link,
    });
  }
  if (shown.imported.length > 0) {
    lines.push({
      cause: `answers-imported:${shown.imported.join("|")}`,
      tone: "news",
      label: "Nevers sealed",
      text: importedSays(shown.imported),
    });
  }
  for (const text of shown.notices) {
    lines.push({ cause: `answers-notice:${text}`, tone: "news", label: "Sealed answers", text });
  }
  return (
    <>
      {lines
        .filter((line) => !dismissed.has(line.cause))
        .map((line) => (
          <Notice
            key={line.cause}
            cause={line.cause}
            tone={line.tone}
            label={line.label}
            link={line.link}
            fixes={line.fixes}
            onDismiss={() => dismiss(line.cause)}
          >
            {line.text}
          </Notice>
        ))}
    </>
  );
}
