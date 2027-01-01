// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  ReportConsent,
  UsageDataDeleted,
  UsageDataSends,
  UsageDataSent,
  UsageDataStanding,
  WeeklyCount,
} from "./bindings";
import { forgetReportConsent, UNANSWERED } from "./reportAnswers";
import { forgetUsageData } from "./usageDataAnswers";

/**
 * **A build with a test recipient, stood in at the command boundary** (#10707): no build has a
 * real one yet. It answers as `app/src-tauri/src/usagedata.rs` does: an answer is kept, and one
 * that stands is not asked again.
 */

/** The company and the recipient the ticket's wording names. */
export const TERMS = { company: "EasyDMARC, Inc.", recipient: "PostHog in the EU", notice: 1 };

/** A body as the core's recording stand-in makes it (`crates/usage-data/tests/fixtures`). */
const body = (day: string) =>
  '{"events":[{"event_id":"5a0f7c1e-2d3b-4c4d-8e5f-60718293a4b5","event":"milestone",' +
  `"milestone":"first_chat_answered","day":"${day}","id":"7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4",` +
  '"format":1,"version":"0.52.0","channel":"stable","os":"macos","os_version":26,"device":"computer"}]}';

export const USAGE_SAMPLE = body("2026-12-28");

/** What the next send holds. */
export const WAITING = body("2026-12-29");

/** Every send, newest first, as the core answers them: one of each outcome. */
export const SENT: UsageDataSent[] = [
  {
    at: "2026-12-26T10:12:00Z",
    to: "a recording",
    bytes: body("2026-12-26"),
    outcome: "no_answer",
  },
  { at: "2026-12-24T08:30:00Z", to: "a recording", bytes: body("2026-12-23"), outcome: "taken" },
  { at: "2026-12-23T16:05:00Z", to: "a recording", bytes: body("2026-12-22"), outcome: "refused" },
];

/** What the core's envelope builders make of a sample panic and draft, as it answers them. */
export const REPORT_SAMPLES = {
  crash: '{"event_id":"9f1c"}\n{"type":"event"}\n{"exception":{"values":[{"type":"panic"}]}}\n',
  draft: '{"event_id":"7a2b"}\n{"type":"event"}\n{"tags":{"written_by":"agent"}}\n',
};

/** The IDs of a device that said yes once, the older replaced since. */
export const ID = "7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4";
export const OLD_ID = "0b7e2f10-93d1-4c55-8a1e-6f2d90ab7c31";

/**
 * Usage data as a build with a recipient holds it, but for what `held` says: a yes, even one that
 * sends nothing now, has its IDs.
 */
export function standing(
  sends: UsageDataSends,
  doNotTrack = false,
  held: Partial<UsageDataStanding> = {},
): UsageDataStanding {
  const yes = sends === "yes" || sends === "do_not_track" || sends === "other_terms";
  return {
    sends,
    do_not_track: doNotTrack || sends === "do_not_track",
    answer: yes || sends === "said_no" ? { yes, day: "2026-12-20", terms: TERMS } : null,
    id: yes ? ID : null,
    previous_ids: yes ? [OLD_ID] : [],
    waiting: null,
    sent: [],
    question:
      sends === "no_recipient"
        ? null
        : {
            asks: !doNotTrack && (sends === "not_answered" || sends === "other_terms"),
            terms: TERMS,
            sample: USAGE_SAMPLE,
          },
    ...held,
  };
}

/** The core, holding what it is told. */
export type Core = {
  reports: ReportConsent;
  usage: UsageDataStanding;
  /** The updater's weekly count, which is no part of Usage data (#10709). */
  weekly: WeeklyCount;
  /** Why it keeps no change of the weekly count, while it does not. */
  weeklyFails?: string;
  /** Why it cannot say whether the weekly count is on, while it cannot. */
  weeklyUnread?: string;
  /** Each answer about Usage data it was given, in order. */
  answers: boolean[];
  /** Why it keeps no answer about Usage data, while it does not. */
  fails?: string;
  /** What it says of a sent list a no could not delete, while it cannot. */
  sentListLeft?: string;
  /** Why it cannot say what it holds, while it cannot. */
  unread?: string;
  /** Why it cannot say what it holds once it was given an answer, while it cannot. */
  unreadAfter?: string;
  /** Why it makes no samples of reports, while it does not. */
  noReportSamples?: string;
};

/** Stands the core in, on a new launch: what the window read before is forgotten. */
export function standIn(held: Partial<Core> = {}): Core {
  const core: Core = {
    reports: UNANSWERED,
    usage: standing("not_answered"),
    weekly: { on: true, do_not_track: false },
    answers: [],
    ...held,
  };
  forgetReportConsent();
  forgetUsageData();
  mockIPC((cmd, args) => {
    if (cmd === "report_consent") return core.reports;
    if (cmd === "report_samples") {
      if (core.noReportSamples !== undefined) throw core.noReportSamples;
      return REPORT_SAMPLES;
    }
    if (cmd === "keep_report_consent") {
      core.reports = (args as { consent: ReportConsent }).consent;
      return null;
    }
    if (cmd === "usage_data") {
      if (core.unread !== undefined) throw core.unread;
      if (core.unreadAfter !== undefined && core.answers.length > 0) throw core.unreadAfter;
      return core.usage;
    }
    if (cmd === "weekly_count") {
      if (core.weeklyUnread !== undefined) throw core.weeklyUnread;
      // One variable stops both.
      return {
        ...core.weekly,
        do_not_track: core.weekly.do_not_track || core.usage.do_not_track,
      };
    }
    if (cmd === "set_weekly_count") {
      if (core.weeklyFails !== undefined) throw core.weeklyFails;
      core.weekly = { ...core.weekly, on: (args as { on: boolean }).on };
      return null;
    }
    if (cmd === "answer_usage_data") {
      // A command's own refusal arrives as its words (`typedError`).
      if (core.fails !== undefined) throw core.fails;
      const { yes } = args as { yes: boolean };
      core.answers.push(yes);
      const { id, previous_ids, do_not_track } = core.usage;
      core.usage = yes
        ? standing(do_not_track ? "do_not_track" : "yes", do_not_track, {
            previous_ids: id === null ? [] : [...previous_ids, id],
          })
        : standing(core.usage.sends === "no_recipient" ? "no_recipient" : "said_no", do_not_track);
      const deleted: UsageDataDeleted = {
        ids: yes || id === null ? [] : [...previous_ids, id],
        sent_list_left: yes ? null : (core.sentListLeft ?? null),
      };
      return deleted;
    }
    return null;
  });
  return core;
}
