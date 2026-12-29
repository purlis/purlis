// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import type { UsageDataQuestion } from "./bindings";
import { Notice } from "./Notice";
import { useReportConsent } from "./reportAnswers";
import { answerUsageData, useReadAgainInFront, useUsageData } from "./usageDataAnswers";
import { AskingDialog, UsageDataRow } from "./UsageDataQuestion";

/**
 * **Someone who already answered about reports, asked about Usage data once** (#10707, spec
 * #10702, the prototype's variant B): one Notice in the Inbox, whose Choose… opens the same row
 * someone new is asked with, nothing chosen. Dismiss, Not now and Esc all keep a no, so it never
 * comes back for the same terms.
 *
 * A no after an earlier yes is followed by one more line, since that no deleted the IDs that data
 * was sent under: Settings can have it deleted while this window still holds them.
 *
 * It stands again after a yes to another company, recipient or notice, and where an answer could
 * not be kept, saying why. The core decides whether there is anything to ask.
 */
export function UsageDataNotice() {
  const reports = useReportConsent();
  const usage = useUsageData();
  const [choosing, setChoosing] = useState(false);
  const question = usage.standing?.question;
  const asks = reports.known && reports.consent.asked && usage.asks;
  useReadAgainInFront(asks);
  const [closed, setClosed] = useState<readonly string[]>();
  if (!asks || !question)
    return usage.deleted.length > 0 && usage.deleted !== closed ? (
      <Notice
        cause="usage-data-off"
        label="Usage data is off"
        tone="news"
        onDismiss={() => setClosed(usage.deleted)}
      >
        purlis sends no more of it. Until this window closes, Settings › You › Usage data can help
        you have what was already sent deleted.
      </Notice>
    ) : null;
  const answer = (yes: boolean) => {
    setChoosing(false);
    void answerUsageData(yes);
  };
  const again = usage.standing?.sends === "other_terms";
  return (
    <>
      <Notice
        cause="usage-data"
        label="Choose whether purlis may send usage data"
        tone={usage.trouble === undefined ? "news" : "trouble"}
        fixes={[{ label: "Choose…", onPress: () => setChoosing(true) }]}
        onDismiss={() => answer(false)}
        dismissSays="This counts as Don't send, and purlis will not ask again. Settings › You › Usage data still turns it on."
      >
        {usage.trouble !== undefined
          ? `${usage.trouble.replace(/\.$/, "")}. Nothing is sent until you choose again.`
          : again
            ? "Who receives usage data, or what its privacy notice says, has changed since you said yes. Nothing is sent until you choose again."
            : "purlis can send usage data, if you say so. Nothing is sent now, and your answers about reports stay as they are."}
      </Notice>
      {choosing && (
        <UsageDataDialog question={question} onSave={answer} onNotNow={() => answer(false)} />
      )}
    </>
  );
}

function UsageDataDialog({
  question,
  onSave,
  onNotNow,
}: {
  question: UsageDataQuestion;
  onSave: (yes: boolean) => void;
  onNotNow: () => void;
}) {
  const [value, setValue] = useState<boolean | null>(null);
  return (
    <AskingDialog
      title="Choose whether purlis may send usage data"
      description="You can change it later in Settings › You › Usage data."
      question={question}
      answered={value !== null}
      unanswered="Choose Send or Don't send first."
      onSave={() => value !== null && onSave(value)}
      onNotNow={onNotNow}
    >
      <UsageDataRow terms={question.terms} value={value} onChange={setValue} />
    </AskingDialog>
  );
}
