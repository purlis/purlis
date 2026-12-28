// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { NEVER_SENT } from "../ReportConsent";
import { USAGE_DATA_ALSO } from "./catalogue";
import type { LiveSetting, SettingsGroup } from "./groups";
import {
  DeleteMyData,
  heldByDoNotTrack,
  UsageDataAnswer,
  UsageDataSample,
  UsageDataSends,
  UsageDataWaits,
} from "./UsageDataRows";
import { useUsageDataHere } from "./usageDataHere";

/**
 * **You › Usage data** (#10708, spec #10702, the prototype's variant A): the person's answer, a
 * sample, what waits and every send with its exact bytes, and Delete my data. The core keeps all
 * of it on this machine (`purlis_core::usagedata`) and only the window reads or answers it.
 *
 * Turning it off is one press: it stops and is deleted at once, and only then is the person
 * offered the deleted IDs, which are the one way to have what was already sent deleted.
 */
export const USAGE_DATA_GROUP = "you.usage";

export function usageDataGroup(): SettingsGroup {
  return {
    id: USAGE_DATA_GROUP,
    label: "Usage data",
    help: "Which main features you use and where you got stuck, if you say so. Nothing is sent before you choose.",
    also: USAGE_DATA_ALSO,
    settings: [answer, whatIsSent, waiting, sentList, deleteMyData],
  };
}

/** The ticket's wording (#10707, as changed for #10805), word for word. */
const USAGE_SAYS =
  "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.";

const ADDRESS_SAYS =
  "PostHog sees your IP address when purlis connects. It is not stored, and not used to find where you are.";

/** What holds the answer while `DO_NOT_TRACK` is set. */
const HELD = {
  label: "DO_NOT_TRACK",
  says: "Nothing is sent: DO_NOT_TRACK is set where purlis was started, and it wins over your answer here.",
};

const answer: LiveSetting = {
  id: "you.usage.answer",
  label: "Usage data",
  help: USAGE_SAYS,
  writes: "this machine",
  useControl: function useAnswer() {
    const { standing, trouble, unread } = useUsageDataHere();
    const why = [trouble, unread].filter((one) => one !== undefined);
    return {
      grouped: true,
      error: why.length === 0 ? undefined : why,
      ...(standing && heldByDoNotTrack(standing) ? { heldBy: HELD } : {}),
      control: (ids) => <UsageDataAnswer ids={ids} />,
    };
  },
};

const whatIsSent: LiveSetting = {
  id: "you.usage.what",
  label: "What is sent",
  help: `${NEVER_SENT} ${ADDRESS_SAYS}`,
  writes: "nothing",
  useControl: () => ({ grouped: true, control: (ids) => <UsageDataSample ids={ids} /> }),
};

const waiting: LiveSetting = {
  id: "you.usage.waiting",
  label: "Waiting to be sent",
  help: "Exactly what the next daily send holds. Choose Don't send to delete it first.",
  writes: "nothing",
  useControl: () => ({ grouped: true, control: (ids) => <UsageDataWaits ids={ids} /> }),
};

const sentList: LiveSetting = {
  id: "you.usage.sent",
  label: "Sent from this computer",
  help: "Every send, newest first. Open one to see exactly what left.",
  writes: "nothing",
  useControl: () => ({ grouped: true, control: (ids) => <UsageDataSends ids={ids} /> }),
};

const deleteMyData: LiveSetting = {
  id: "you.usage.delete",
  label: "Delete my data",
  help: "Gives you your ID and where to write, to have what was sent deleted.",
  writes: "nothing",
  useControl: () => ({ grouped: true, control: (ids) => <DeleteMyData ids={ids} /> }),
};
