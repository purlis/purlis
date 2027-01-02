// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The iPhone's own Usage data, seen, stopped and deleted on the phone** (#10714, spec #10702, the
 * prototype's variant B): one row in Settings that says On or Off, and the page it opens, with the
 * answer, what waits and every send as the bytes they are, and Delete my data.
 *
 * - **The sent list is this phone's record of what it sent**: each with when it left, who it went to
 *   and its exact bytes. The phone keeps no other network log.
 * - **Turning it off is one press.** It stops and everything kept is deleted at once; only then are
 *   the deleted IDs offered ({@link DeletedIdsOffer}), once, as they are the one way to have what was
 *   already sent deleted.
 * - **It asks no computer anything**, so it is the same with none in reach and with none paired.
 */
import { useEffect, useId, useState, type ReactNode } from "react";
import type { UsageDataSent } from "../bindings";
import { PRIVACY_NOTICE, PrivacyNotice, READ_PRIVACY_NOTICE } from "../PrivacyNotice";
import { Button } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Dialog } from "../ui/dialog/Dialog";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel } from "../ui/list/Row";
import {
  addressSays,
  cameOf,
  deletedSays,
  DELETION_ADDRESS,
  deletionSays,
  NEVER_SENT,
  notKeptSays,
  TERMS_CHANGED_SAYS,
  USAGE_SAYS,
  usageSays,
} from "../usageDataWords";
import { when } from "../when";
import { PhonePage, type Back } from "./Page";
import type { PhoneUsageData } from "./usageData";
import { ONLY_THIS_IPHONE, SEE_WHAT_IS_SENT, WHAT_IS_SENT } from "./UsageDataQuestion";

const USAGE_DATA = "Usage data";

/** What the row says: on or off, or why it is neither. */
export function stateSaid({ standing, unread }: PhoneUsageData): string {
  if (standing === undefined) return unread === undefined ? "Reading…" : "Couldn't be read";
  switch (standing.sends) {
    case "yes":
      return standing.sent.length === 0 ? "On" : `On · last sent ${when(standing.sent[0].at)}`;
    case "other_terms":
      return "Choose again. Nothing is sent until you do";
    case "not_answered":
      return "Not answered, so nothing is sent";
    case "no_recipient":
      return "Off · this build sends none";
    default:
      return "Off";
  }
}

/** **The row in Settings**, which opens the page. */
export function UsageDataGroup({ usage, onOpen }: { usage: PhoneUsageData; onOpen: () => void }) {
  const id = useId();
  const says = stateSaid(usage);
  return (
    <section aria-labelledby={id}>
      <h3 id={id} className="phone-group-name ui-text-label">
        What this iPhone sends
      </h3>
      <List aria-labelledby={id} size="touch" onAction={onOpen}>
        <ListRow id="usage-data" textValue={`${USAGE_DATA}, ${says}`}>
          <RowLabel>{USAGE_DATA}</RowLabel>
          <RowBelow clamp={2}>{says}</RowBelow>
        </ListRow>
      </List>
    </section>
  );
}

/** What a request to delete needs, each with its Copy. */
function WhatToWrite({ ids }: { ids: readonly string[] }) {
  return (
    <>
      <CodeBlock touch label={ids.length > 1 ? "Your IDs" : "Your ID"} text={ids.join("\n")} />
      <CodeBlock touch label="Write to" text={DELETION_ADDRESS} />
    </>
  );
}

/**
 * **It is off, and what was already sent can be deleted too**: the last anyone sees of the IDs, which
 * are gone once this closes. Drawn once over whichever screen the person is on.
 */
export function DeletedIdsOffer({ usage }: { usage: PhoneUsageData }) {
  const { deleted, standing } = usage;
  if (deleted.length === 0 || standing?.sends === "yes") return null;
  const says = deletedSays(deleted);
  return (
    <Dialog
      size="sheet"
      title="Usage data is off"
      description={says.offer}
      onClose={usage.forgetDeleted}
      initialFocus="dialog"
      cancel={{ children: "Close" }}
    >
      <WhatToWrite ids={deleted} />
      <p>{says.forgets}</p>
    </Dialog>
  );
}

/** Why nothing is sent, where that is not the person's own answer. */
function whyNot({ standing }: PhoneUsageData): { title: string; says: string } | undefined {
  if (standing === undefined) return undefined;
  if (standing.sends === "no_recipient")
    return {
      title: "This build cannot send usage data",
      says: "It has nobody to send it to, so it sends nothing, whatever you choose.",
    };
  if (standing.sends === "yes") return undefined;
  if (standing.question === null)
    return {
      title: "Usage data cannot be turned on now",
      says: "purlis could not make the sample it shows of what would be sent, so it takes no yes. Open purlis again to try again.",
    };
  if (standing.sends === "other_terms") return { title: "Choose again", says: TERMS_CHANGED_SAYS };
  return undefined;
}

function Answer({ usage }: { usage: PhoneUsageData }) {
  const id = useId();
  const { standing, choosing, trouble, unread, sentListLeft } = usage;
  const why = whyNot(usage);
  // A yes to other terms is no answer to these.
  const kept = standing?.sends === "other_terms" ? undefined : standing?.answer?.yes;
  const value = choosing ?? kept;
  const troubles = [
    trouble === undefined ? undefined : notKeptSays(trouble, standing),
    unread,
    standing?.sends === "yes" ? undefined : sentListLeft,
  ].filter((one) => one !== undefined);
  return (
    <Card as="section" aria-labelledby={`${id}-name`}>
      <CardTitle as="h3" id={`${id}-name`}>
        {why?.title ?? "May this iPhone send usage data?"}
      </CardTitle>
      {why && <p className="ui-text-body">{why.says}</p>}
      <p id={`${id}-says`} className="ui-text-body">
        {standing?.question ? usageSays(standing.question.terms) : USAGE_SAYS}
      </p>
      <p className="ui-text-secondary">{`${NEVER_SENT} ${ONLY_THIS_IPHONE}`}</p>
      <div className="phone-choice">
        <RadioGroup
          aria-label={USAGE_DATA}
          aria-describedby={`${id}-says`}
          value={value === undefined ? null : value ? "send" : "dont"}
          onChange={(to) => void usage.answer(to === "send")}
        >
          {/* In reach only where the person can see what it is a yes to. One that stands stays chosen. */}
          <Radio value="send" isDisabled={value !== true && !standing?.question}>
            Send
          </Radio>
          {/* Always in reach: whatever stops the sending now, a yes can be taken back. */}
          <Radio value="dont">Don't send</Radio>
        </RadioGroup>
      </div>
      <div role="alert">
        {troubles.map((one) => (
          <p key={one} className="ui-text-body">
            {one}
          </p>
        ))}
      </div>
    </Card>
  );
}

/** One thing to read, opened from the page. */
type Opened =
  { at: "sample" } | { at: "privacy" } | { at: "waiting" } | { at: "sent"; one: UsageDataSent };

function Group({ name, children }: { name: string; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id}>
      <h3 id={id} className="phone-group-name ui-text-label">
        {name}
      </h3>
      {children}
    </section>
  );
}

/** **The page, and what is opened from it**, each a screen that Back leaves. */
export function UsageDataPage({ usage, back }: { usage: PhoneUsageData; back: Back }) {
  const [opened, setOpened] = useState<Opened>();
  const [deleting, setDeleting] = useState(false);
  const { standing, unread, deleted, reread } = usage;
  // It may have sent something since it was last read.
  useEffect(() => reread(), [reread]);

  const question = standing?.question ?? undefined;
  const toHere: Back = { to: USAGE_DATA, go: () => setOpened(undefined) };
  const isOn = standing?.sends === "yes";

  if (opened?.at === "sample" && question !== undefined)
    return (
      <PhonePage key="sample" title={WHAT_IS_SENT} back={toHere}>
        <p className="ui-text-secondary">{`${NEVER_SENT} ${addressSays(question.terms)}`}</p>
        <CodeBlock touch label="Usage data, with made-up values" text={question.sample} />
      </PhonePage>
    );
  if (opened?.at === "privacy")
    return (
      <PhonePage key="privacy" title={PRIVACY_NOTICE} back={toHere}>
        <PrivacyNotice />
      </PhonePage>
    );
  if (opened?.at === "waiting" && standing?.waiting)
    return (
      <PhonePage key="waiting" title="Waiting to be sent" back={toHere}>
        <p className="ui-text-secondary">
          {isOn
            ? "Exactly what the next send holds now."
            : "Exactly what waits. Nothing is sent now."}
        </p>
        <CodeBlock touch label="Its exact bytes" text={standing.waiting} />
      </PhonePage>
    );
  if (opened?.at === "sent")
    return (
      <PhonePage key="sent" title={when(opened.one.at)} back={toHere}>
        <p className="ui-text-secondary">{`${cameOf(opened.one)}.`}</p>
        <CodeBlock touch label="Its exact bytes" text={opened.one.bytes} />
      </PhonePage>
    );

  const none = (said: string) => (
    <EmptyState
      variant="panel"
      headline={
        standing !== undefined
          ? said
          : unread === undefined
            ? "Reading usage data…"
            : "Usage data could not be read."
      }
    />
  );
  const sent = standing?.sent ?? [];
  const mine = [
    ...deleted,
    ...(standing?.previous_ids ?? []),
    ...(standing?.id ? [standing.id] : []),
  ];
  return (
    <PhonePage key="usage" title={USAGE_DATA} back={back} screen="settings">
      <Answer usage={usage} />
      {question !== undefined && (
        <div className="phone-reads">
          <Button size="touch" variant="ghost" onPress={() => setOpened({ at: "sample" })}>
            {SEE_WHAT_IS_SENT}
          </Button>
          {/* Its text is a draft until a build has somebody to send to. */}
          <Button size="touch" variant="ghost" onPress={() => setOpened({ at: "privacy" })}>
            {READ_PRIVACY_NOTICE}
          </Button>
        </div>
      )}
      <Group name="Waiting to be sent">
        {standing?.waiting ? (
          <List
            aria-label="Waiting to be sent"
            size="touch"
            onAction={() => setOpened({ at: "waiting" })}
          >
            <ListRow id="next" textValue="Next send">
              <RowLabel>Next send</RowLabel>
              <RowBelow clamp={2}>
                {isOn
                  ? "Goes at most once a day, as you open purlis"
                  : "Held while nothing is sent"}
              </RowBelow>
            </ListRow>
          </List>
        ) : (
          none("Nothing is waiting to be sent.")
        )}
      </Group>
      <Group name="Sent from this iPhone">
        {sent.length > 0 ? (
          <List
            aria-label="Sent from this iPhone"
            size="touch"
            onAction={(key) => {
              const one = sent[Number(key)];
              if (one !== undefined) setOpened({ at: "sent", one });
            }}
          >
            {sent.map((one, at) => (
              <ListRow key={at} id={String(at)} textValue={`${when(one.at)}, ${cameOf(one)}`}>
                <RowLabel>{when(one.at)}</RowLabel>
                <RowBelow clamp={2}>{cameOf(one)}</RowBelow>
              </ListRow>
            ))}
          </List>
        ) : (
          none(
            usage.sentListLeft !== undefined
              ? "The list of what was sent could not be deleted."
              : standing?.sends === "said_no"
                ? "Don't send keeps no list of what was sent."
                : "This iPhone lists no sends.",
          )
        )}
      </Group>
      <Group name="Delete my data">
        <div className="phone-group">
          <p className="phone-line phone-group-note ui-text-secondary">
            {mine.length === 0
              ? "This iPhone has no ID, so nothing it sent can be found by one."
              : "Gives you this iPhone's ID and where to write, to have what was sent deleted."}
          </p>
          <Button size="touch" isDisabled={mine.length === 0} onPress={() => setDeleting(true)}>
            Delete my data…
          </Button>
        </div>
      </Group>
      {deleting && mine.length > 0 && (
        <Dialog
          size="sheet"
          title="Delete my data"
          description={deletionSays(mine)}
          onClose={() => setDeleting(false)}
          initialFocus="dialog"
          cancel={{ children: "Close" }}
        >
          <WhatToWrite ids={mine} />
          <p>This does not turn usage data off. Choose Don't send for that.</p>
        </Dialog>
      )}
    </PhonePage>
  );
}
