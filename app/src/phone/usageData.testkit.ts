// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **An iPhone that holds its own Usage data, stood in for** (#10713): it answers as
 *  `ios/bridge/src/usage_data.rs` does, and reaches nothing. */
import type { UsageDataDeleted, UsageDataStanding } from "../bindings";
import { ID, OLD_ID, standing, TERMS } from "../usageData.testkit";
import type { UsageDataWays } from "./usageData";

/** A phone's day, as the crate writes one (`crates/usage-data/tests/fixtures/posthog-bodies.jsonl`). */
const body = (day: string) =>
  '{"api_key":"phc_MADE_UP_FOR_A_TEST","batch":[{"event":"daily_summary",' +
  `"distinct_id":"${ID}","uuid":"5a0f7c1e-2d3b-4c4d-8e5f-60718293a4b5",` +
  `"timestamp":"${day}T00:00:00Z","properties":{"claude_code":true,"codex":false,` +
  '"opencode":false,"other_agent":false,"chats":"2-5","change_review":"1",' +
  `"day":"${day}","format":1,"version":"0.1.0","channel":"stable","os":"ios",` +
  '"os_version":26,"device":"phone","$process_person_profile":false,"$geoip_disable":true}}]}';

export const PHONE_SAMPLE = body("2026-12-28");
export const PHONE_WAITING = body("2026-12-27");
export const PHONE_SENT = body("2026-12-23");

/** The phone before it was asked, in a build that can send. */
export const UNASKED: UsageDataStanding = standing("not_answered", false, {
  question: { asks: true, terms: TERMS, sample: PHONE_SAMPLE },
});

/** The phone after a yes, with something waiting and one send. */
export const ON: UsageDataStanding = standing("yes", false, {
  question: { asks: false, terms: TERMS, sample: PHONE_SAMPLE },
  waiting: PHONE_WAITING,
  sent: [{ at: "2026-12-24T08:30:00Z", to: TERMS.recipient, bytes: PHONE_SENT, outcome: "taken" }],
});

export interface StoodIn extends UsageDataWays {
  held: UsageDataStanding;
  /** Each answer it was given, in order. */
  answers: boolean[];
  /** Why it keeps no answer, while it does not. */
  fails?: string;
  /** Why it can't say what it holds, while it can't. */
  unread?: string;
}

/** A phone that holds `held`, and keeps what it is answered. */
export function aPhone(held: UsageDataStanding = UNASKED): StoodIn {
  const phone: StoodIn = {
    held,
    answers: [],
    standing: () =>
      phone.unread === undefined
        ? Promise.resolve(phone.held)
        : Promise.reject(new Error(phone.unread)),
    answer: (send) => {
      phone.answers.push(send);
      if (phone.fails !== undefined) return Promise.reject(new Error(phone.fails));
      const { question, id, previous_ids } = phone.held;
      const kept: Partial<UsageDataStanding> = {
        question: question && { ...question, asks: false },
      };
      const deleted: UsageDataDeleted = { ids: [], sent_list_left: null };
      if (!send) deleted.ids = [...previous_ids, ...(id === null ? [] : [id])];
      phone.held = send
        ? standing("yes", false, { ...kept, previous_ids: [] })
        : standing("said_no", false, kept);
      return Promise.resolve(deleted);
    },
  };
  return phone;
}

export { ID, OLD_ID };
