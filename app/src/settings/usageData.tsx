// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { PRIVACY_NOTICE } from "../PrivacyNotice";
import { NEVER_SENT } from "../ReportConsent";
import { hasARecipient, useHasARecipient, useUsageData } from "../usageDataAnswers";
import { addressSays, notKeptSays, USAGE_SAYS, usageSays } from "../UsageDataQuestion";
import { USAGE_DATA_ALSO } from "./catalogue";
import type { LiveSetting, SettingsGroup } from "./groups";
import {
  DeleteMyData,
  DO_NOT_TRACK_SAYS,
  heldByDoNotTrack,
  ReadPrivacyNotice,
  UsageDataAnswer,
  UsageDataSample,
  UsageDataSends,
  UsageDataWaits,
} from "./UsageDataRows";
import { useUsageDataHere } from "./usageDataHere";
import { weeklyCount } from "./weeklyCount";

/**
 * **You › Usage data** (#10708, spec #10702, the prototype's variant A): the person's answer, a
 * sample, what waits and every send with its exact bytes, and Delete my data. The core keeps all
 * of it on this machine (`purlis_core::usagedata`) and only the window reads or answers it.
 *
 * Turning it off is one press: it stops and is deleted at once, and only then is the person
 * offered the deleted IDs, which are the one way to have what was already sent deleted.
 *
 * The weekly count's switch stands last (#10709): no part of Usage data, and decided beside it.
 */
export function usageDataGroup(): SettingsGroup {
  return {
    id: "you.usage",
    label: "Usage data",
    help: "Which main features you use and where you got stuck, if you say so. No usage data is sent before you choose.",
    also: USAGE_DATA_ALSO,
    settings: [answer, whatIsSent, privacyNotice, waiting, sentList, deleteMyData, weeklyCount],
  };
}

/** What holds the answer while `DO_NOT_TRACK` is set. */
const HELD = { label: "DO_NOT_TRACK", says: DO_NOT_TRACK_SAYS };

const answer: LiveSetting = {
  id: "you.usage.answer",
  label: "Usage data",
  help: USAGE_SAYS,
  writes: "this machine",
  useControl: function useAnswer() {
    const { standing, trouble, unread, sentListLeft } = useUsageDataHere();
    // An answer that was not kept changed nothing, so what was last read says what still happens.
    const last = useUsageData().standing;
    const why = [
      trouble === undefined ? undefined : notKeptSays(trouble, last),
      unread,
      // A yes given since has deleted that list.
      last?.sends === "yes" ? undefined : sentListLeft,
    ].filter((one) => one !== undefined);
    return {
      help: standing?.question ? usageSays(standing.question.terms) : undefined,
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
  help: NEVER_SENT,
  writes: "nothing",
  useControl: function useWhatIsSent() {
    const terms = useUsageDataHere().standing?.question?.terms;
    return {
      grouped: true,
      help: terms && `${NEVER_SENT} ${addressSays(terms)}`,
      control: (ids) => <UsageDataSample ids={ids} />,
    };
  },
};

/**
 * The privacy notice (#10707), read here offline, and in Settings here alone. Drawn only in a build
 * that has a recipient, as the question that opens it is asked only there: until then its text is a
 * draft.
 */
const privacyNotice: LiveSetting = {
  id: "you.usage.privacy",
  label: PRIVACY_NOTICE,
  help: "What purlis sends when you say yes, who receives it, and how to have it deleted.",
  writes: "nothing",
  useShown: useHasARecipient,
  absent: () => !hasARecipient(),
  useControl: () => ({ grouped: true, control: (ids) => <ReadPrivacyNotice ids={ids} /> }),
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
  help: "Gives you your ID and where to write, to have what was sent deleted. Choosing Don't send deletes the ID here.",
  writes: "nothing",
  useControl: () => ({ grouped: true, control: (ids) => <DeleteMyData ids={ids} /> }),
};
