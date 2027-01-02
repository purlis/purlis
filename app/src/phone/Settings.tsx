// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Settings** (#10101), as the approved prototype draws them: each paired computer
 * with how it stands and its own Remove pairing, Add a computer, the theme, and the version.
 *
 * - **It asks for nothing itself.** The page over it holds the pairings and the choice of theme,
 *   and says what a removal came to (`ios/web/Inbox.tsx`).
 * - **This version shows one computer's chats at a time**, the first one paired, and says which:
 *   showing them all together is #10097.
 * - **A computer not linked now is not told it was removed**, so the words say to remove this
 *   phone there too.
 * - **What this phone approves with** stands under the computers: with Face ID or Touch ID, why it is
 *   reading only, or the step to a new key (`Approvals.tsx`, ADR 0136 as amended 2026-12-26).
 * - **This phone's own Usage data** is one row that says On or Off, and opens a page of its own
 *   (`UsageDataPage.tsx`, #10714).
 * - **Nothing is drawn of notifications or of quiet on this phone** until the phone has
 *   notifications (#9767): a switch here would do nothing.
 */
import { useId, useState } from "react";
import { useNow } from "../rowClock";
import { Button } from "../ui/button/Button";
import { Card } from "../ui/card/Card";
import { Fact, Facts } from "../ui/card/Facts";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Select } from "../ui/select/Select";
import { hasKeyStep, KeyStep, ReadsOnly, unlockName } from "./Approvals";
import type { Approval, ApprovalWays } from "./home";
import { lookOf, LOOKS, type Look } from "./look";
import { oneLine } from "./said";
import type { PhoneUsageData } from "./usageData";
import { UsageDataGroup } from "./UsageDataPage";

/** How a paired computer stands. */
export type Standing =
  | { is: "reached" }
  /** Not reached now; `heard` is when it last was, in ms by this phone's clock. */
  | { is: "away"; heard?: number }
  /** The link to it is over until the person does something: its tab says why. */
  | { is: "ended" }
  /** Paired, and not the one whose chats this version shows. */
  | { is: "not_shown" };

/** A computer this phone is paired with, as Settings lists it. */
export interface PairedComputer {
  /** Its device id. */
  id: string;
  /** Its name, where it has said one. */
  name?: string;
  address: string;
  standing: Standing;
}

/** What removing a pairing did (`ios/web/bridge.ts` says each). */
export type Removal = "removed" | "not_reached" | "unconfirmed" | "declined" | "failed";

/** What names a computer. */
export type Named = Pick<PairedComputer, "id" | "name" | "address">;

/** What a computer is called: its name, or where it is until it has said one. */
export const computerSaid = ({ name, address }: Pick<PairedComputer, "name" | "address">) =>
  name === undefined || name.trim() === "" ? `Computer at ${address}` : oneLine(name);

/** **What each of `computers` is called**, by its id: its name, and where another could be read as
 *  the same, its address too, then the end of its id, so a removal is always of the one meant. */
export function computersSaid(computers: readonly Named[]): ReadonlyMap<string, string> {
  const each = computers.map((one) => {
    const said = computerSaid(one);
    const unnamed = said === computerSaid({ address: one.address });
    const where = unnamed ? said : `${said} (${one.address})`;
    return {
      id: one.id,
      ways: [said, where, `${where}, ID ${one.id.slice(-6)}`, `${where}, ID ${one.id}`],
    };
  });
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  return new Map(
    each.map(({ id, ways }) => {
      const others = each.filter((one) => one.id !== id).flatMap((one) => one.ways);
      const own = ways.find((way) => !others.some((other) => same(way, other)));
      return [id, own ?? ways[ways.length - 1]];
    }),
  );
}

const THERE_TOO = "Remove this phone there too, under Settings, Phones, Paired phones.";

/** What removing the pairing with `name` came to, as the person is told it. */
export function removalSaid(removal: Removal, name: string): string {
  switch (removal) {
    case "removed":
      return `${name} is no longer paired with this phone, and it removed this phone too.`;
    case "not_reached":
      return `This phone forgot ${name}, but couldn't reach it. ${THERE_TOO}`;
    case "unconfirmed":
      return `This phone forgot ${name}, but it didn't confirm it removed this phone. ${THERE_TOO}`;
    case "declined":
      return "The removal wasn't confirmed on this phone, so the pairing stays.";
    case "failed":
      return "The pairing wasn't removed. Try again.";
  }
}

/** How long ago `heard` was, as a computer's line says it. */
export function heardSaid(heard: number, now: number): string {
  const minutes = Math.floor((now - heard) / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? `${hours} h ago` : `${Math.floor(hours / 24)} d ago`;
}

function standingSaid(standing: Standing, now: number): string {
  switch (standing.is) {
    case "reached":
      return "Reached · heard just now";
    case "away":
      return standing.heard === undefined
        ? "Out of reach"
        : `Out of reach · heard ${heardSaid(standing.heard, now)}`;
    case "ended":
      return "Not linked. Go back to see why.";
    case "not_shown":
      return "Paired · its chats aren't shown";
  }
}

/** What removing `leaving`, called `called`, will do, said before it is done. A phone that is reading
 *  only can't sign its own removal, so its computer is not told. */
function leavingSaid(
  leaving: PairedComputer,
  called: string,
  others: number,
  readsOnly: boolean,
): string {
  const name = others === 0 ? "your computer" : called;
  const reached = leaving.standing.is === "reached";
  return [
    reached
      ? readsOnly
        ? `This phone forgets ${name}. It is reading only, so remove this phone there too, under Settings, Phones, Paired phones.`
        : `This phone forgets ${name}, and ${name} removes this phone.`
      : `This phone forgets ${name}. It isn't linked to it now, so remove this phone there too, under Settings, Phones, Paired phones.`,
    others === 0
      ? "To use it again, pair it again."
      : others === 1
        ? "Your other computer stays paired."
        : "Your other computers stay paired.",
  ].join(" ");
}

export function PhoneSettings({
  computers,
  removing,
  said,
  onRemove,
  onAdd,
  look,
  onLook,
  version,
  protocol,
  approval,
  ways,
  usage,
  onUsageData,
}: {
  /** In the order they were paired. */
  computers: readonly PairedComputer[];
  /** The computer whose pairing is being removed: nothing else is removed meanwhile. */
  removing?: string;
  /** What the last removal came to. It is only drawn here: `Announced` says it aloud. */
  said?: string;
  onRemove: (id: string) => void;
  onAdd: () => void;
  look: Look;
  onLook: (look: Look) => void;
  /** The app's version and its client protocol's, where the app has said them. */
  version?: string;
  protocol?: string;
  /** What this phone approves with on the computer whose chats it shows. */
  approval?: Approval;
  ways?: ApprovalWays;
  /** This phone's own Usage data, and what opens its page (#10714). */
  usage?: PhoneUsageData;
  onUsageData?: () => void;
}) {
  const id = useId();
  const now = useNow();
  const [asking, setAsking] = useState<PairedComputer>();
  const many = computers.length > 1;
  const names = computersSaid(computers);
  const nameOf = (one: PairedComputer) => names.get(one.id) ?? computerSaid(one);
  const shownNow = computers.find((one) => one.standing.is !== "not_shown");
  return (
    <>
      <section aria-labelledby={`${id}-computers`}>
        <h3 id={`${id}-computers`} className="phone-group-name ui-text-label">
          {many ? "Computers" : "Your computer"}
        </h3>
        <div className="phone-group">
          <Card>
            {computers.map((one) => {
              const name = nameOf(one);
              const busy = removing === one.id;
              return (
                <div key={one.id} className="phone-computer" role="group" aria-label={name}>
                  <p className="phone-computer-name ui-text-body">{name}</p>
                  <p className="ui-text-secondary">{standingSaid(one.standing, now)}</p>
                  <Button
                    size="touch"
                    variant="danger"
                    aria-label={many ? `Remove pairing with ${name}…` : undefined}
                    pending={busy}
                    pendingSays="Removing pairing…"
                    unavailable={removing !== undefined}
                    onPress={() => setAsking(one)}
                  >
                    Remove pairing…
                  </Button>
                </div>
              );
            })}
          </Card>
          <p className="phone-line ui-text-secondary">{said}</p>
          <Button size="touch" variant="secondary" onPress={onAdd}>
            Add a computer
          </Button>
        </div>
        <p className="phone-group-note ui-text-meta">
          {many
            ? `This version shows one computer's chats at a time${
                shownNow === undefined ? "" : `, now those on ${nameOf(shownNow)}`
              }. Each computer is paired on its own, and removing one leaves the others.`
            : "You can pair another computer too. This version shows one computer's chats at a time, and stays on this one."}
        </p>
      </section>
      {approval !== undefined && (
        <section aria-labelledby={`${id}-approvals`}>
          <h3 id={`${id}-approvals`} className="phone-group-name ui-text-label">
            Approvals
          </h3>
          <Card>
            {approval.reads_only !== undefined ? (
              <ReadsOnly approval={approval} ways={ways} />
            ) : hasKeyStep(approval) ? (
              <KeyStep approval={approval} ways={ways} />
            ) : (
              <p className="phone-line ui-text-body">
                {`This phone approves with ${unlockName(approval)}.`}
              </p>
            )}
          </Card>
        </section>
      )}
      <section aria-labelledby={`${id}-look`}>
        <h3 id={`${id}-look`} className="phone-group-name ui-text-label">
          Look
        </h3>
        <Card>
          <div className="phone-setting">
            <label id={`${id}-theme-name`} className="ui-text-body" htmlFor={`${id}-theme`}>
              Theme
            </label>
            <Select
              id={`${id}-theme`}
              aria-labelledby={`${id}-theme-name`}
              size="touch"
              value={look}
              onValueChange={(to) => onLook(lookOf(to))}
              options={LOOKS}
            />
          </div>
        </Card>
      </section>
      {usage !== undefined && onUsageData !== undefined && (
        <UsageDataGroup usage={usage} onOpen={onUsageData} />
      )}
      {(version !== undefined || protocol !== undefined) && (
        <section aria-labelledby={`${id}-about`}>
          <h3 id={`${id}-about`} className="phone-group-name ui-text-label">
            About
          </h3>
          <Card>
            <Facts aria-label="About">
              {version !== undefined && <Fact label="Version">{version}</Fact>}
              {protocol !== undefined && <Fact label="Client protocol">{protocol}</Fact>}
            </Facts>
          </Card>
        </section>
      )}
      <AlertDialog
        isOpen={asking !== undefined}
        onClose={() => setAsking(undefined)}
        title={
          many && asking !== undefined
            ? `Remove the pairing with ${nameOf(asking)}?`
            : "Remove this pairing?"
        }
        initialFocus="cancel"
        description={
          asking === undefined
            ? ""
            : leavingSaid(
                asking,
                nameOf(asking),
                computers.length - 1,
                approval?.reads_only !== undefined,
              )
        }
        main={{
          children: "Remove pairing",
          variant: "danger",
          onPress: () => {
            setAsking(undefined);
            if (asking !== undefined) onRemove(asking.id);
          },
        }}
      />
    </>
  );
}
