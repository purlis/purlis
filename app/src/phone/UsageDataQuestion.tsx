// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The iPhone's own question about Usage data** (#10713, spec #10702, the prototype's variant B): a
 * card in the Inbox once the phone is paired. It asks for this phone alone, in the words the
 * computer asks in, and nothing is sent before a yes.
 *
 * - **Send and Don't send are the same size and look**, and nothing is chosen for the person. The card
 *   stays until one is pressed, and holds up nothing else.
 * - **What it is a yes to is read from it**: a sample's exact bytes, and the privacy notice from the
 *   same file as the window's, each in a sheet and both offline.
 * - **A build with nobody to send to does not ask** (`question` is none).
 */
import { useEffect, useId, useRef, useState } from "react";
import { PRIVACY_NOTICE, PrivacyNotice, READ_PRIVACY_NOTICE } from "../PrivacyNotice";
import { ReadingPane } from "../ReadingPane";
import { Button } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import { addressSays, NEVER_SENT, notKeptSays, usageSays } from "../usageDataWords";
import type { UsageDataQuestion as UsageDataAsked } from "../bindings";
import type { PhoneUsageData } from "./usageData";

export const ONLY_THIS_IPHONE =
  "This answer is for this iPhone alone. Your computer asks for itself.";

/** What opens a sample, and its title. */
export const SEE_WHAT_IS_SENT = "See exactly what's sent…";
export const WHAT_IS_SENT = "What usage data sends";
export const MAY_SEND = "May this iPhone send usage data?";

/** The sample, as it is read: what is never in it, who it goes to and its exact bytes. */
export function SampleBody({ question }: { question: UsageDataAsked }) {
  return (
    <>
      <p className="ui-text-secondary">{`${NEVER_SENT} ${addressSays(question.terms)}`}</p>
      <CodeBlock touch label="Usage data, with made-up values" text={question.sample} />
    </>
  );
}

/** Whether the phone is to ask now. */
const asksNow = ({ standing }: PhoneUsageData): boolean => standing?.question?.asks === true;

/** A sheet to read, over the page it was opened from. */
function Sheet({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  return (
    <Dialog
      size="sheet"
      title={title}
      onClose={onClose}
      initialFocus="dialog"
      cancel={{ children: "Close" }}
    >
      <ReadingPane title={title}>{children}</ReadingPane>
    </Dialog>
  );
}

export function UsageDataQuestion({ usage }: { usage: PhoneUsageData }) {
  const title = useId();
  const [reads, setReads] = useState<"sample" | "privacy">();
  const [said, setSaid] = useState<string>();
  const line = useRef<HTMLParagraphElement>(null);
  // The card goes with its answer, and the button that had the keyboard with it.
  useEffect(() => {
    if (said !== undefined) line.current?.focus({ preventScroll: true });
  }, [said]);
  const question = asksNow(usage) ? usage.standing?.question : undefined;
  const answer = (send: boolean) => {
    void usage.answer(send).then((kept) => {
      if (kept)
        setSaid(
          `Usage data is ${send ? "on" : "off"} for this iPhone. You can change it in Settings.`,
        );
    });
  };
  const close = () => setReads(undefined);
  return (
    <>
      <p
        ref={line}
        role="status"
        tabIndex={-1}
        className="phone-line phone-said ui-text-secondary"
        onBlur={() => setSaid(undefined)}
      >
        {said}
      </p>
      {question && (
        <Card as="section" aria-labelledby={title}>
          <CardTitle as="h3" id={title}>
            {MAY_SEND}
          </CardTitle>
          <p className="ui-text-body">{usageSays(question.terms)}</p>
          <p className="ui-text-secondary">{`${NEVER_SENT} ${ONLY_THIS_IPHONE}`}</p>
          <div className="phone-reads">
            <Button size="touch" variant="ghost" onPress={() => setReads("sample")}>
              {SEE_WHAT_IS_SENT}
            </Button>
            <Button size="touch" variant="ghost" onPress={() => setReads("privacy")}>
              {READ_PRIVACY_NOTICE}
            </Button>
          </div>
          <p role="alert" className="phone-line ui-text-body">
            {usage.trouble === undefined ? undefined : notKeptSays(usage.trouble, usage.standing)}
          </p>
          <div className="phone-answers">
            <Button
              size="touch"
              unavailable={usage.choosing !== undefined}
              onPress={() => answer(false)}
            >
              Don't send
            </Button>
            <Button
              size="touch"
              unavailable={usage.choosing !== undefined}
              onPress={() => answer(true)}
            >
              Send
            </Button>
          </div>
        </Card>
      )}
      {question && reads === "sample" && (
        <Sheet title={WHAT_IS_SENT} onClose={close}>
          <SampleBody question={question} />
        </Sheet>
      )}
      {question && reads === "privacy" && (
        <Sheet title={PRIVACY_NOTICE} onClose={close}>
          <PrivacyNotice />
        </Sheet>
      )}
    </>
  );
}
