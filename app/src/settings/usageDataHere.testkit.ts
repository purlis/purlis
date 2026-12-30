// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { mockIPC } from "@tauri-apps/api/mocks";
import type { UsageDataSends, UsageDataSent } from "../bindings";
import { forgetUsageDataHere, type Standing } from "./usageDataHere";

/**
 * **A build with a test recipient, stood in at the command boundary** (#10708): no build has a
 * real one yet. A no answers every ID it deletes, oldest first, once, and leaves nothing.
 */
export const ID = "7c1e9b52-4f0a-4d3e-9a68-2b5d7f13c0e4";
export const OLD_ID = "0b7e2f10-93d1-4c55-8a1e-6f2d90ab7c31";

const body = (day: string) =>
  '{"events":[{"event_id":"5a0f7c1e-2d3b-4c4d-8e5f-60718293a4b5","event":"milestone",' +
  `"milestone":"first_chat_answered","day":"${day}","id":"${ID}",` +
  '"format":1,"version":"0.52.0","channel":"stable","os":"macos","os_version":26,"device":"computer"}]}';

export const WAITING = body("2026-12-28");

/** Newest first, as the core answers them. */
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

/** Usage data as a machine holds it, standing at `sends`. */
export function usage(
  sends: UsageDataSends,
  held: Partial<Standing> = {},
  doNotTrack = false,
): Standing {
  const terms = { company: "EasyDMARC, Inc.", recipient: "PostHog in the EU", notice: 1 };
  const yes = sends === "yes" || sends === "do_not_track" || sends === "other_terms";
  return {
    sends,
    answer: yes || sends === "said_no" ? { yes, day: "2026-12-20", terms } : null,
    id: null,
    previous_ids: [],
    waiting: null,
    sent: [],
    question:
      sends === "no_recipient"
        ? null
        : {
            asks: !doNotTrack && (sends === "not_answered" || sends === "other_terms"),
            terms,
            sample: WAITING,
          },
    ...held,
  };
}

export type Core = {
  usage: Standing;
  /** Each answer it kept, in order. */
  answers: boolean[];
  /** Why it keeps no answer, while it does not. */
  fails?: string;
  /** Why a no it kept is still answered as a failure, without the IDs it deleted. */
  keptButFails?: string;
  /** Why it cannot say what it holds, while it cannot. */
  unread?: string;
};

/** Stands the core in, on a new launch: what the window read before is forgotten. */
export function standIn(held: Partial<Core> = {}): Core {
  const core: Core = { usage: usage("not_answered"), answers: [], ...held };
  forgetUsageDataHere();
  mockIPC((cmd, args) => {
    if (cmd === "usage_data") {
      if (core.unread !== undefined) throw core.unread;
      return core.usage;
    }
    if (cmd === "answer_usage_data") {
      if (core.fails !== undefined) throw core.fails;
      const { yes } = args as { yes: boolean };
      core.answers.push(yes);
      if (yes) {
        core.usage = usage("yes", { id: ID });
        return [];
      }
      const { id, previous_ids } = core.usage;
      core.usage = usage("said_no");
      if (core.keptButFails !== undefined) throw core.keptButFails;
      return id === null ? previous_ids : [...previous_ids, id];
    }
    return null;
  });
  return core;
}
