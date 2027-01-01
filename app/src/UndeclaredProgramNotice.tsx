// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useContext, useState } from "react";
import type { PlaneId, UndeclaredProgram } from "./bindings";
import { undeclaredOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice, NoticeOf } from "./Notice";
import type { SettingsLink } from "./settings/links";
import { showSettingsLink } from "./settings/show";

/** Settings › Project › Sandbox, where a persona's tools are listed and allowed. */
export const SANDBOX_SETTINGS: SettingsLink = { group: "project.sandbox" };

/**
 * **What Dismiss put away, for as long as this window runs**: each chat's report, by its project
 * and chat. Kept outside the pane so moving to another tab and back does not bring it back. A new
 * report is another one, and is shown.
 */
const dismissedReports = new Map<string, string>();

/** Forgets every dismissal: for a test. */
export function forgetUndeclaredDismissals(): void {
  dismissedReports.clear();
}

/** What Copy the line came to: copied, or why not. */
type Copied = { done: true } | { done: false; why: string };

/**
 * **A run this chat's runner refused of a program its persona declares no tool for, on its pane**
 * (#9736). A chat on a pool's runner is offered no Run grant (#5234), so the way forward is the
 * line that declares the program as one of the persona's tools: the Notice shows it, where it goes,
 * **Copy the line** and **Open Sandbox settings**, where the persona's tools are allowed once the
 * line is in the project's file. Dismiss puts it away until another program is refused.
 *
 * **Once the line is in place, only the Allow is left** (#10050): while the project's file
 * declares the program and this machine's Allow of the persona's hosts and tools does not hold
 * the list as it is, the Notice says so, in fixed words, with Open Sandbox settings and no Copy
 * the line, and it goes once the Allow is given. It grants nothing either way. **A line the
 * person refused on this machine is said so** (#10177), and never as one that waits.
 *
 * **The line is the core's, never the runner's text.** The core built it from the runner's report,
 * each field checked by the rules a declaration is read with and the line read back as that one
 * tool, under the persona of its own record of the chat; what it left out it says in its own
 * sentences, which are drawn as they are. It never holds a value.
 */
export function UndeclaredProgramNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const undeclared = useChatsSelect(useChatsHere(), (states) => undeclaredOf(states, session));
  if (undeclared === undefined) return null;
  return <UndeclaredProgramLine plane={plane} session={session} undeclared={undeclared} />;
}

/** The Notice for `undeclared`, as {@link UndeclaredProgramNotice} draws it. */
export function UndeclaredProgramLine({
  plane,
  session,
  undeclared,
}: {
  plane: PlaneId;
  session: number;
  undeclared: UndeclaredProgram;
}) {
  /** "this chat" on its own pane; "it" where its path is said first (#1538). */
  const offScreen = useContext(NoticeOf) !== null;
  const Self = offScreen ? "Its" : "This chat's";
  // A report turning into the waiting or the refused one is the same report: Dismiss keeps it
  // away (#10050).
  const told = JSON.stringify({ ...undeclared, waits_for_the_allow: false, refused_here: false });
  const chat = `${plane}\u0000${session}`;
  const [dismissed, setDismissed] = useState(() => dismissedReports.get(chat));
  const [copied, setCopied] = useState<{ of: string; copied: Copied }>();
  if (dismissed === told) return null;
  const { line, program, persona, table, file, dropped, waits_for_the_allow, refused_here } =
    undeclared;
  const copiedNow = copied?.of === told ? copied.copied : undefined;
  const copy = (text: string) => {
    const put = navigator.clipboard?.writeText(text);
    if (put === undefined) {
      setCopied({ of: told, copied: { done: false, why: "this window has no clipboard" } });
      return;
    }
    put.then(
      () => setCopied({ of: told, copied: { done: true } }),
      (why: unknown) => setCopied({ of: told, copied: { done: false, why: String(why) } }),
    );
  };
  const settings = {
    label: "Open Sandbox settings",
    onPress: () => showSettingsLink(SANDBOX_SETTINGS, plane, { plane, chat: session }),
  };
  const ran = program === null ? "a program" : program;
  const dismiss = () => {
    dismissedReports.set(chat, told);
    setDismissed(told);
  };
  if (waits_for_the_allow) {
    return (
      <Notice
        cause={`undeclared-program:${session}:${program ?? "unnamed"}`}
        at="pane"
        tone="attention"
        label="Line in place"
        persona={persona}
        link={settings}
        onDismiss={dismiss}
      >
        {Self} runner did not run {ran}. Its line is in place under{" "}
        <code className="ui-text-code">{table}</code> in{" "}
        <code className="ui-text-code">{file}</code>, and only the Allow is left: allow {persona}
        &apos;s hosts and tools in Sandbox settings. A chat takes the Allow from its next start.
      </Notice>
    );
  }
  if (refused_here) {
    return (
      <Notice
        cause={`undeclared-program:${session}:${program ?? "unnamed"}`}
        at="pane"
        label="You refused this line"
        persona={persona}
        link={settings}
        onDismiss={dismiss}
      >
        {Self} runner did not run {ran}. Its line is in place under{" "}
        <code className="ui-text-code">{table}</code> in{" "}
        <code className="ui-text-code">{file}</code>, and you refused that line on this machine, so
        no chat gets it. To change that, allow the line in Sandbox settings. A chat takes the Allow
        from its next start.
      </Notice>
    );
  }
  // Where the core left something out, its own sentences say why there is no line.
  return (
    <Notice
      // The chat and the program: another program is a new cause.
      cause={`undeclared-program:${session}:${program ?? "unnamed"}`}
      at="pane"
      tone="trouble"
      label="Undeclared program"
      persona={persona}
      fixes={line === null ? undefined : [{ label: "Copy the line", onPress: () => copy(line) }]}
      link={settings}
      onDismiss={dismiss}
    >
      {Self} runner did not run {ran}: {persona} declares no tool for it, and a chat on a runner is
      offered no Run grant.{" "}
      {line === null && dropped.length === 0 && <>There is no line to show for it.</>}
      {line !== null && (
        <>
          Add this line under <code className="ui-text-code">{table}</code> in{" "}
          <code className="ui-text-code">{file}</code>, then allow it in Sandbox settings:{" "}
          <code className="ui-text-code" data-testid="undeclared-line">
            {line}
          </code>
        </>
      )}
      {[...new Set(dropped)].map((said) => (
        <span key={said}> {said}</span>
      ))}
      {copiedNow?.done === true && <> The line is copied.</>}
      {copiedNow?.done === false && (
        <> purlis could not copy the line: {copiedNow.why}. Select it and copy it from here.</>
      )}
    </Notice>
  );
}
