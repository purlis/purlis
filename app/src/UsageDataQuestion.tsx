// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import type {
  ReportSamples,
  UsageDataQuestion,
  UsageDataStanding,
  UsageDataTerms,
} from "./bindings";
import { PRIVACY_NOTICE, PrivacyNotice, READ_PRIVACY_NOTICE } from "./PrivacyNotice";
import { ReadingPane } from "./ReadingPane";
import { NEVER_SENT } from "./ReportConsent";
import { Choice, SettingRow, type RowIds } from "./settings/components";
import { Button, ButtonRow } from "./ui/button/Button";
import { CodeBlock } from "./ui/code/CodeBlock";
import { Dialog, type DialogProps } from "./ui/dialog/Dialog";

/**
 * **What asking about Usage data is made of** (#10707, spec #10702, the prototype's variant A):
 * its row, and the two things a person can read before answering, a sample's exact bytes and the
 * privacy notice. Both take the place of the choices in the dialog that asks, since no dialog
 * opens another, and going back finds the choices as they were.
 *
 * Someone new is asked beside the choices about reports (`WhatPurlisMaySend.tsx`); someone who
 * answered those is asked by one Notice (`UsageDataNotice.tsx`).
 */

const WHAT =
  "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions";

/** What is sent, to whom and for which company: `terms` are what a yes is a yes to. */
export const usageSays = ({ company, recipient }: UsageDataTerms) =>
  `${WHAT}. It goes to ${recipient}, for ${company}, under a random ID for this device.`;

/** What is sent, where there is nobody to name. */
export const USAGE_SAYS = `${WHAT}, under a random ID for this device.`;

export const addressSays = ({ recipient }: UsageDataTerms) =>
  `Usage data goes to ${recipient}, which sees your IP address when purlis connects. It is not stored, and not used to find where you are.`;

/** Why a yes given before does not hold now. */
export const TERMS_CHANGED_SAYS =
  "Who receives usage data, or what its privacy notice says, has changed since you said yes. Nothing is sent until you choose again.";

/** Why an answer could not be kept (`trouble`), and what that leaves: the answer before it. */
export function notKeptSays(trouble: string, standing: UsageDataStanding | undefined): string {
  const why = `${trouble.replace(/\.$/, "")}.`;
  // Never read, so a yes may stand: nothing is claimed of it.
  if (!standing) return why;
  if (standing.sends === "yes")
    return `${why} Usage data is still on, and purlis goes on sending it until a Don't send is kept.`;
  // What stops these is not the answer, and choosing again starts nothing.
  if (standing.sends === "do_not_track" || standing.sends === "no_recipient")
    return standing.answer?.yes
      ? `${why} Nothing is sent now, but your earlier yes still stands.`
      : `${why} Nothing is sent.`;
  return `${why} Nothing is sent until you choose again.`;
}

/** Send or Don't send, nothing chosen until the person chooses. */
export function UsageDataChoice({
  ids,
  value,
  noYes = false,
  whyNoYes,
  onChange,
}: {
  ids: RowIds;
  value: boolean | null;
  /** Whether Send is out of reach, as in a build with nobody to send to, and why. */
  noYes?: boolean;
  whyNoYes?: string;
  onChange: (send: boolean) => void;
}) {
  return (
    <Choice
      kind="radio"
      ids={ids}
      options={[
        { value: "send", label: "Send", disabled: noYes, title: noYes ? whyNoYes : undefined },
        { value: "dont", label: "Don't send" },
      ]}
      value={value === null ? undefined : value ? "send" : "dont"}
      onValueChange={(to) => onChange(to === "send")}
    />
  );
}

export function UsageDataRow({
  terms,
  value,
  onChange,
}: {
  terms: UsageDataTerms;
  value: boolean | null;
  onChange: (send: boolean) => void;
}) {
  return (
    <SettingRow
      label="Usage data"
      help={usageSays(terms)}
      grouped
      control={(ids) => <UsageDataChoice ids={ids} value={value} onChange={onChange} />}
    />
  );
}

type Reads = "sample" | "privacy";

/** What is read in the asking dialog now, and what was last: its button takes the keyboard back. */
function useReading() {
  const [now, setNow] = useState<Reads>();
  const [last, setLast] = useState<Reads>();
  return {
    now,
    last,
    open: (what: Reads) => {
      setLast(what);
      setNow(what);
    },
    back: () => setNow(undefined),
  };
}

/** What is never sent, and the two ways to read more before answering. */
function ReadMore({ last, onOpen }: { last?: Reads; onOpen: (what: Reads) => void }) {
  const back = useRef<HTMLButtonElement>(null);
  useEffect(() => back.current?.focus(), []);
  return (
    <div className="usage-data-more">
      <p className="ui-text-secondary">{NEVER_SENT}</p>
      <ButtonRow>
        <Button ref={last === "sample" ? back : undefined} onPress={() => onOpen("sample")}>
          See exactly what's sent…
        </Button>
        <Button ref={last === "privacy" ? back : undefined} onPress={() => onOpen("privacy")}>
          {READ_PRIVACY_NOTICE}
        </Button>
      </ButtonRow>
    </div>
  );
}

/**
 * **A dialog that asks about Usage data**, alone or beside other choices (`children`). Save waits
 * for every answer and Return never saves, as in the question about reports: accepting weighs
 * what declining does. Not now and Esc are the caller's no.
 */
export function AskingDialog({
  title,
  description,
  question,
  reports,
  answered,
  unanswered,
  onSave,
  onNotNow,
  children,
}: Pick<DialogProps, "title" | "description" | "children"> & {
  question: UsageDataQuestion;
  /** Where this also asks about reports: their samples, or why there are none, and what makes them
   *  once a sample is opened. */
  reports?: { samples: ReportSamples | { error: string } | undefined; make: () => void };
  answered: boolean;
  /** Why Save waits. */
  unanswered: string;
  onSave: () => void;
  onNotNow: () => void;
}) {
  const reading = useReading();
  const samples = reports?.samples;
  if (reading.now !== undefined) {
    const read =
      reading.now === "privacy"
        ? PRIVACY_NOTICE
        : reports
          ? "What purlis sends"
          : "What usage data sends";
    return (
      <Dialog title={read} onClose={reading.back} cancel={{ children: "Back to your choices" }}>
        <ReadingPane key={reading.now} title={read} arrives>
          {reading.now === "privacy" ? (
            <PrivacyNotice />
          ) : (
            <>
              <p className="ui-text-secondary">
                {NEVER_SENT} {addressSays(question.terms)}
              </p>
              <CodeBlock label="Usage data, with made-up values" text={question.sample} />
              {samples !== undefined && "error" in samples && (
                <p>The report samples could not be made: {samples.error}</p>
              )}
              {samples !== undefined && !("error" in samples) && (
                <>
                  <CodeBlock label="A crash report" text={samples.crash} />
                  <CodeBlock
                    label="A report draft an agent wrote, sent unread"
                    text={samples.draft}
                  />
                </>
              )}
            </>
          )}
        </ReadingPane>
      </Dialog>
    );
  }
  return (
    <Dialog
      title={title}
      description={description}
      onClose={onNotNow}
      initialFocus="dialog"
      cancel={{ children: "Not now", onPress: onNotNow }}
      main={{
        children: "Save",
        variant: "secondary",
        byReturn: false,
        isDisabled: !answered,
        tooltip: answered ? undefined : unanswered,
        onPress: onSave,
      }}
    >
      {children}
      <ReadMore
        last={reading.last}
        onOpen={(what) => {
          if (what === "sample") reports?.make();
          reading.open(what);
        }}
      />
    </Dialog>
  );
}
