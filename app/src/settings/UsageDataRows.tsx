// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import type { UsageDataSent, UsageDataStanding } from "../bindings";
import { PrivacyNoticeDialog, READ_PRIVACY_NOTICE } from "../PrivacyNotice";
import { ReadingPane } from "../ReadingPane";
import { Button } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowDescription, RowLabel } from "../ui/list/Row";
import { answerUsageData, forgetDeletedIds } from "../usageDataAnswers";
import { UsageDataChoice } from "../UsageDataQuestion";
import type { RowIds } from "./components";
import { when } from "./SentReports";
import { useUsageDataHere } from "./usageDataHere";

/** The controls of You › Usage data (#10708, `usageData.tsx`). */

/**
 * **Where a person writes to have what was sent deleted.** The one place it is named: the address
 * is not in the repository yet, and this stands in for it. It has to be here before any build has
 * a recipient (#10717 checks that it receives mail).
 */
const DELETION_ADDRESS = "To be completed: the address to write to";

/** Whether `DO_NOT_TRACK` is why nothing is sent: over a yes, or before an answer is asked for. */
export function heldByDoNotTrack({ sends, question }: UsageDataStanding): boolean {
  return (
    sends === "do_not_track" ||
    ((sends === "not_answered" || sends === "other_terms") && question?.asks === false)
  );
}

export const DO_NOT_TRACK_SAYS =
  "DO_NOT_TRACK is set where purlis was started, and it wins over any answer here. To change that, unset it and start purlis again.";

/** Every ID `standing` holds, oldest first, as a no answers them. */
const idsOf = (standing: UsageDataStanding | undefined): readonly string[] =>
  standing ? [...standing.previous_ids, ...(standing.id === null ? [] : [standing.id])] : [];

/** Why nothing is sent, where that is not the person's own answer. */
function whyNot(standing: UsageDataStanding): { title: string; says: string } | undefined {
  if (standing.sends === "no_recipient")
    return {
      title: "This build cannot send usage data",
      says: "It has nobody to send it to, so it sends nothing, whatever you choose.",
    };
  if (heldByDoNotTrack(standing))
    return {
      title: "Usage data is off",
      says: DO_NOT_TRACK_SAYS,
    };
  if (standing.sends !== "yes" && !standing.question)
    return {
      title: "Usage data cannot be turned on now",
      says: "purlis could not make the sample it shows of what would be sent, so it takes no yes. Start purlis again to try again.",
    };
  if (standing.sends === "other_terms")
    return {
      title: "Choose again",
      says: "Who receives usage data, or what its privacy notice says, has changed since you said yes. Nothing is sent until you choose again.",
    };
  return undefined;
}

/**
 * Send or Don't send, nothing chosen until the person chooses, under why nothing is sent. **Don't
 * send is always in reach**: whatever stops the sending now, a yes can be taken back. Send is in
 * reach only where the person can see what it is a yes to.
 */
export function UsageDataAnswer({ ids }: { ids: RowIds }) {
  const { standing, choosing, deleted } = useUsageDataHere();
  const why = standing && whyNot(standing);
  // A yes to other terms is no answer to these.
  const kept = standing?.sends === "other_terms" ? undefined : standing?.answer?.yes;
  const value = choosing ?? kept;
  // A yes that stands is shown chosen and stays in the keyboard's reach: pressing it does nothing.
  const noYes = value !== true && (!standing?.question || heldByDoNotTrack(standing));
  return (
    <>
      {why && (
        <Card className="usage-data-why">
          <CardTitle>{why.title}</CardTitle>
          <p>{why.says}</p>
        </Card>
      )}
      <UsageDataChoice
        ids={ids}
        value={value ?? null}
        noYes={noYes}
        whyNoYes={why?.says}
        onChange={(send) => void answerUsageData(send)}
      />
      {deleted.length > 0 && standing?.sends !== "yes" && <DeletedIdsOffer ids={deleted} />}
    </>
  );
}

/** What a request to delete needs, each with its Copy. */
function WhatToWrite({ ids }: { ids: readonly string[] }) {
  return (
    <>
      <CodeBlock label={ids.length > 1 ? "Your IDs" : "Your ID"} text={ids.join("\n")} />
      <CodeBlock label="Write to" text={DELETION_ADDRESS} />
    </>
  );
}

/** It is off, and this is the last anyone sees of the IDs: they are gone once this closes. */
function DeletedIdsOffer({ ids }: { ids: readonly string[] }) {
  const [these, them] = ids.length > 1 ? ["these IDs", "them"] : ["this ID", "it"];
  return (
    <Dialog
      title="Usage data is off"
      description={`Nothing more is sent, and what was waiting is deleted. To have anything already sent deleted too, write to purlis with ${these}.`}
      onClose={forgetDeletedIds}
      initialFocus="dialog"
      cancel={{ children: "Close" }}
    >
      <WhatToWrite ids={ids} />
      <p>
        purlis forgets {these} when you close this, so copy {them} first. Without {them}, nobody can
        find what was sent, so nobody can delete it.
      </p>
    </Dialog>
  );
}

export function DeleteMyData({ ids }: { ids: RowIds }) {
  const { standing, deleted } = useUsageDataHere();
  const [open, setOpen] = useState(false);
  // Those a no deleted before this yes, too, while this window still holds them.
  const mine = [...deleted, ...idsOf(standing)];
  const [these, find] = mine.length > 1 ? ["these IDs", "They are"] : ["this ID", "It is"];
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      <Button isDisabled={mine.length === 0} onPress={() => setOpen(true)}>
        Delete my data…
      </Button>
      {open && mine.length > 0 && (
        <Dialog
          title="Delete my data"
          description={`Write to purlis with ${these} to have what was sent deleted. ${find} the only thing that finds it.`}
          onClose={() => setOpen(false)}
          initialFocus="dialog"
          cancel={{ children: "Close" }}
        >
          <WhatToWrite ids={mine} />
          <p>This does not turn usage data off. Choose Don't send for that.</p>
        </Dialog>
      )}
    </div>
  );
}

/** A real sample's exact bytes (#10707), where this build has somewhere to send them. */
export function UsageDataSample({ ids }: { ids: RowIds }) {
  const { standing } = useUsageDataHere();
  const [open, setOpen] = useState(false);
  const sample = standing?.question?.sample;
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      {sample === undefined ? (
        <NothingToShow
          none={
            standing?.sends === "no_recipient"
              ? "This build sends nothing, so it has no sample."
              : "purlis could not make a sample to show."
          }
        />
      ) : (
        <Button onPress={() => setOpen(true)}>See exactly what's sent…</Button>
      )}
      {open && sample !== undefined && (
        <Dialog
          title="What usage data sends"
          size="wide"
          onClose={() => setOpen(false)}
          cancel={{ children: "Close" }}
        >
          <ReadingPane title="What usage data sends">
            <CodeBlock label="Usage data, with made-up values" text={sample} />
          </ReadingPane>
        </Dialog>
      )}
    </div>
  );
}

export function ReadPrivacyNotice({ ids }: { ids: RowIds }) {
  const [open, setOpen] = useState(false);
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      <Button onPress={() => setOpen(true)}>{READ_PRIVACY_NOTICE}</Button>
      {open && <PrivacyNoticeDialog onClose={() => setOpen(false)} />}
    </div>
  );
}

/** What stands where nothing is listed: that there is `none`, once the core has said so. */
function NothingToShow({ none }: { none: string }) {
  const { standing, unread } = useUsageDataHere();
  const headline =
    standing !== undefined
      ? none
      : unread === undefined
        ? "Reading usage data…"
        : "Usage data could not be read.";
  return <EmptyState variant="panel" headline={headline} />;
}

export function UsageDataWaits({ ids }: { ids: RowIds }) {
  const { standing } = useUsageDataHere();
  const [open, setOpen] = useState(false);
  const bytes = standing?.waiting;
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      {bytes ? (
        <List aria-label="Waiting to be sent" onAction={() => setOpen(true)}>
          <ListRow id="next" textValue="Next send">
            <RowLabel>Next send</RowLabel>
            <RowDescription>
              {standing.sends === "yes"
                ? "Goes with the next daily send"
                : "Held while nothing is sent"}
            </RowDescription>
          </ListRow>
        </List>
      ) : (
        <NothingToShow none="Nothing is waiting to be sent." />
      )}
      {open && bytes && (
        <Bytes
          title="Waiting to be sent"
          says={
            standing.sends === "yes"
              ? "Exactly what the next send holds now."
              : "Exactly what waits. Nothing is sent now."
          }
          bytes={bytes}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}

export function UsageDataSends({ ids }: { ids: RowIds }) {
  const { standing, sentListLeft } = useUsageDataHere();
  const [open, setOpen] = useState<UsageDataSent>();
  const sent = standing?.sent ?? [];
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      {sent.length > 0 ? (
        <List aria-label="Sent from this computer" onAction={(key) => setOpen(sent[Number(key)])}>
          {sent.map((one, at) => (
            <ListRow key={at} id={at} textValue={when(one.at)}>
              <RowLabel>{when(one.at)}</RowLabel>
              <RowDescription>{cameOf(one)}</RowDescription>
            </ListRow>
          ))}
        </List>
      ) : (
        <NothingToShow
          none={
            sentListLeft !== undefined
              ? "The list of what was sent could not be deleted."
              : standing?.sends === "said_no"
                ? "Don't send keeps no list of what was sent."
                : "Nothing has been sent from this computer."
          }
        />
      )}
      {open && (
        <Bytes
          title={when(open.at)}
          says={`${cameOf(open)}.`}
          bytes={open.bytes}
          onClose={() => setOpen(undefined)}
        />
      )}
    </div>
  );
}

/** What came of a send, in the window's words. */
function cameOf({ outcome, to }: UsageDataSent): string {
  if (outcome === "taken") return `Sent to ${to}`;
  if (outcome === "refused") return `Sent, and ${to} refused it`;
  return `No answer from ${to}, so it may have arrived`;
}

function Bytes({
  title,
  says,
  bytes,
  onClose,
}: {
  title: string;
  says: string;
  bytes: string;
  onClose: () => void;
}) {
  return (
    <Dialog
      title={title}
      description={says}
      size="wide"
      onClose={onClose}
      cancel={{ children: "Close" }}
    >
      <CodeBlock label="Its exact bytes" text={bytes} />
    </Dialog>
  );
}
