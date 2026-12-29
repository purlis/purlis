// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { mockIPC } from "@tauri-apps/api/mocks";
import type {
  ReportConsent,
  UsageDataDeleted,
  UsageDataSends,
  UsageDataStanding,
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
export const USAGE_SAMPLE =
  '{"events":[{"event_id":"5a0f7c1e-2d3b-4c4d-8e5f-60718293a4b5","event":"milestone",' +
  '"milestone":"first_chat_answered","day":"2026-12-28","id":"7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4",' +
  '"format":1,"version":"0.52.0","channel":"stable","os":"macos","os_version":26,"device":"computer"}]}';

/** What the core's envelope builders make of a sample panic and draft, as it answers them. */
export const REPORT_SAMPLES = {
  crash: '{"event_id":"9f1c"}\n{"type":"event"}\n{"exception":{"values":[{"type":"panic"}]}}\n',
  draft: '{"event_id":"7a2b"}\n{"type":"event"}\n{"tags":{"written_by":"agent"}}\n',
};

/** The IDs of a device that said yes once, the older replaced since. */
export const ID = "7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4";
export const OLD_ID = "0b7e2f10-93d1-4c55-8a1e-6f2d90ab7c31";

/** Usage data as a build with a recipient holds it: a yes, even to other terms, has its IDs. */
export function standing(sends: UsageDataSends, doNotTrack = false): UsageDataStanding {
  const said = sends === "yes" || sends === "other_terms";
  return {
    sends,
    answer: null,
    id: said ? ID : null,
    previous_ids: said ? [OLD_ID] : [],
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
  };
}

/** The core, holding what it is told. */
export type Core = {
  reports: ReportConsent;
  usage: UsageDataStanding;
  /** Each answer about Usage data it was given, in order. */
  answers: boolean[];
  /** Why it keeps no answer about Usage data, while it does not. */
  fails?: string;
  /** What it says of a sent list a no could not delete, while it cannot. */
  sentListLeft?: string;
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
      if (core.unreadAfter !== undefined && core.answers.length > 0) throw core.unreadAfter;
      return core.usage;
    }
    if (cmd === "answer_usage_data") {
      // A command's own refusal arrives as its words (`typedError`).
      if (core.fails !== undefined) throw core.fails;
      const { yes } = args as { yes: boolean };
      core.answers.push(yes);
      const { id, previous_ids } = core.usage;
      core.usage = standing(yes ? "yes" : "said_no");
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
