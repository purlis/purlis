// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { PRIVACY_NOTICE, PrivacyNoticeDialog, READ_PRIVACY_NOTICE } from "../PrivacyNotice";
import { Button } from "../ui/button/Button";
import { hasARecipient, useUsageData } from "../usageDataAnswers";
import {
  AgentDraftsChoice,
  ALWAYS_SEND_SAYS,
  AlwaysSendChoice,
  CRASH_SAYS,
  CrashReportsChoice,
  DRAFTS_SAYS,
  NEVER_SENT,
  WhatReportsSend,
} from "../ReportConsent";
import { answerReports, useReportConsent } from "../reportAnswers";
import { useMembersMayAlwaysSend } from "../reportProjectRule";
import { REPORTS_ALSO } from "./catalogue";
import { SentReports } from "./SentReports";
import type { RowIds } from "./components";
import type { LiveSetting, SettingsGroup } from "./groups";

/**
 * **You › Reports** (#5688, spec #5683): whether purlis sends its crash reports, and whether
 * agents may write report drafts, as the person answered them at first run, changed here
 * whenever they want; and, while drafts are allowed, whether they go unread by Always send
 * (#5695), unless the project in front turns that off for its members, which holds the row off
 * and says so (#5696). Kept on this machine by the core (`<config>/reports.json`), which refuses
 * every draft and send of a stream without its yes. Found by the palette and the filter by what
 * else a person calls it ({@link REPORTS_ALSO}): telemetry, error reporting.
 */
export const REPORTS_GROUP = "you.reports";

/** The Crash reports row, where the crash Notice's link lands (#5700). */
export const CRASH_REPORTS_SETTING = "you.reports.crash";

/** `plane` is the project the window is in, whose rule may hold Always send off (#5696). */
export function reportsGroup(plane?: string): SettingsGroup {
  return {
    id: REPORTS_GROUP,
    label: "Reports",
    help: "Crash reports, and report drafts agents write, which help fix purlis. Nothing is sent before you choose.",
    also: REPORTS_ALSO,
    settings: [crashReports, agentDrafts, alwaysSend(plane), whatIsSent, sentList, privacyNotice],
  };
}

const crashReports: LiveSetting = {
  id: CRASH_REPORTS_SETTING,
  label: "Crash reports",
  help: CRASH_SAYS,
  writes: "this machine",
  useControl: function useCrashReports() {
    const { consent, trouble } = useReportConsent();
    return {
      grouped: true,
      error: trouble === undefined ? undefined : [trouble],
      control: (ids) => (
        <CrashReportsChoice
          ids={ids}
          value={consent.crash_reports}
          onChange={(send) => void answerReports({ crash_reports: send })}
        />
      ),
    };
  },
};

const agentDrafts: LiveSetting = {
  id: "you.reports.drafts",
  label: "Agent drafts",
  help: DRAFTS_SAYS,
  writes: "this machine",
  useControl: function useAgentDrafts() {
    const { consent } = useReportConsent();
    return {
      grouped: true,
      control: (ids) => (
        <AgentDraftsChoice
          ids={ids}
          value={consent.agent_drafts}
          onChange={(allow) => void answerReports({ agent_drafts: allow })}
        />
      ),
    };
  },
};

/** The Always send row (#5695): drawn only while Agent drafts is allowed. */
export const ALWAYS_SEND_SETTING = "you.reports.always";

/** Why the row is held, where the project in front turns sending without asking off (#5696). */
export const HELD_BY_PROJECT = {
  label: "Project",
  says: "Your project turns this off: drafts written in it always ask first. Kept in the project's settings, which your team sees.",
};

/** What holds Always send off where the core could not read the project's rule (#5696). */
export const HELD_UNREAD = {
  label: "Project",
  says: "Your project's rule on this could not be read, so drafts written in it ask first. Open Settings again to read it again.",
};

/**
 * Always send, for the project `plane`: drawn only while Agent drafts is allowed, and held off,
 * read-only, while that project's rule turns it off for its members, or could not be read (#5696).
 */
function alwaysSend(plane: string | undefined): LiveSetting {
  return {
    id: ALWAYS_SEND_SETTING,
    label: "Always send drafts",
    help: ALWAYS_SEND_SAYS,
    writes: "this machine",
    useShown: function useDraftsAllowed() {
      return useReportConsent().consent.agent_drafts === true;
    },
    useControl: function useAlwaysSend() {
      const { consent } = useReportConsent();
      const rule = useMembersMayAlwaysSend(plane);
      const held = rule !== "allows";
      return {
        grouped: true,
        ...(held ? { heldBy: rule === "forbids" ? HELD_BY_PROJECT : HELD_UNREAD } : {}),
        control: (ids) => (
          <AlwaysSendChoice
            ids={ids}
            value={held ? false : consent.always_send}
            disabled={held}
            onChange={(always) => void answerReports({ always_send: always })}
          />
        ),
      };
    },
  };
}

const whatIsSent: LiveSetting = {
  id: "you.reports.what",
  label: "What is sent",
  help: NEVER_SENT,
  writes: "nothing",
  useControl: () => ({ control: (ids) => <WhatReportsSend ids={ids} /> }),
};

/**
 * The privacy notice (#10707), read here offline. Drawn only in a build that has a recipient for
 * Usage data, as the question that opens it is asked only there: until then its text is a draft.
 */
const privacyNotice: LiveSetting = {
  id: "you.reports.privacy",
  label: PRIVACY_NOTICE,
  help: "What purlis sends when you say yes, who receives it, and how to have it deleted.",
  writes: "nothing",
  useShown: function useHasARecipient() {
    return !!useUsageData().standing?.question;
  },
  absent: () => !hasARecipient(),
  useControl: () => ({ control: (ids) => <ReadPrivacyNotice ids={ids} /> }),
};

function ReadPrivacyNotice({ ids }: { ids: RowIds }) {
  const [open, setOpen] = useState(false);
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      <Button onPress={() => setOpen(true)}>{READ_PRIVACY_NOTICE}</Button>
      {open && <PrivacyNoticeDialog onClose={() => setOpen(false)} />}
    </div>
  );
}

const sentList: LiveSetting = {
  id: "you.reports.sent",
  label: "Sent from this machine",
  help: "Every report sent in the last 90 days. Open one to see exactly what left.",
  writes: "nothing",
  useControl: () => ({ control: (ids) => <SentReports ids={ids} /> }),
};
