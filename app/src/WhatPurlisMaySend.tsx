// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type ReportSamples, type UsageDataQuestion } from "./bindings";
import { DialogEdges } from "./DialogEdges";
import { answerReports, useReportConsent } from "./reportAnswers";
import {
  AgentDraftsChoice,
  CRASH_SAYS,
  CrashReportsChoice,
  DRAFTS_SAYS,
  ReportConsentAsk,
} from "./ReportConsent";
import { SettingRow } from "./settings/components";
import { answerUsageData, useReadAgainInFront, useUsageData } from "./usageDataAnswers";
import { AskingDialog, UsageDataRow } from "./UsageDataQuestion";

/**
 * **What someone new is asked** (#10707): Crash reports, Agent drafts and Usage data in one
 * dialog, each a choice of its own with nothing chosen, so it is still one prompt.
 *
 * Where Usage data is not to be asked, because no build has a recipient yet, `DO_NOT_TRACK` is
 * set or it was answered, this is the question about reports alone, as it was
 * ({@link ReportConsentAsk}). Someone who answered that is asked here no more: Usage data is then
 * the Notice's to ask (`UsageDataNotice.tsx`).
 *
 * **What is asked has its boundary in here** (#11035), so one that cannot be drawn gives way to
 * another question, and goes once it was answered elsewhere, as a whole one does.
 */
export function AskWhatPurlisMaySend({ quiet = false }: { quiet?: boolean }) {
  const reports = useReportConsent();
  const usage = useUsageData();
  const [askedAll, setAskedAll] = useState(false);
  useReadAgainInFront(usage.asks);
  // Both are read before either is asked, so the question never changes under the person.
  const asks = reports.known && usage.known && !reports.consent.asked && !quiet;
  const question = usage.asks ? usage.standing?.question : undefined;
  if (asks && question && !askedAll) setAskedAll(true);
  return (
    <DialogEdges>
      {asks && question && <WhatPurlisMaySendDialog key="all" question={question} />}
      {/* Not where all three were asked here and another window was answered: its answers stand
          for all. */}
      {asks && !question && !askedAll && <ReportConsentAsk key="reports" />}
    </DialogEdges>
  );
}

function WhatPurlisMaySendDialog({ question }: { question: UsageDataQuestion }) {
  const [crash, setCrash] = useState<boolean | null>(null);
  const [drafts, setDrafts] = useState<boolean | null>(null);
  const [usage, setUsage] = useState<boolean | null>(null);
  const [samples, setSamples] = useState<ReportSamples | { error: string }>();
  const all = crash !== null && drafts !== null && usage !== null;
  return (
    <AskingDialog
      title="Choose what purlis may send"
      description="Each is a choice of its own. You can change them later in Settings › You."
      question={question}
      reports={{
        samples,
        make: () =>
          void commands
            .reportSamples()
            .then((made) => setSamples(made.status === "ok" ? made.data : { error: made.error }))
            .catch((err: unknown) => setSamples({ error: String(err) })),
      }}
      answered={all}
      unanswered="Choose for all three first."
      onSave={() => {
        if (!all) return;
        void answerUsageData(usage);
        void answerReports({ crash_reports: crash, agent_drafts: drafts, asked: true });
      }}
      onNotNow={() => {
        void answerUsageData(false);
        void answerReports({ asked: true });
      }}
    >
      <SettingRow
        label="Crash reports"
        help={CRASH_SAYS}
        grouped
        control={(ids) => <CrashReportsChoice ids={ids} value={crash} onChange={setCrash} />}
      />
      <SettingRow
        label="Agent drafts"
        help={DRAFTS_SAYS}
        grouped
        control={(ids) => <AgentDraftsChoice ids={ids} value={drafts} onChange={setDrafts} />}
      />
      <UsageDataRow terms={question.terms} value={usage} onChange={setUsage} />
    </AskingDialog>
  );
}
