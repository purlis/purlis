// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState, useSyncExternalStore } from "react";
import {
  commands,
  type PhoneNetworkShown,
  type PhoneRouteShown,
  type PhoneRouteTrouble,
  type PhoneShown,
  type PhoneWaitingKeyShown,
  type PhonesShown,
} from "../bindings";
import { useNow } from "../stateClock";
import { everyWhileShown } from "../whileShown";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Button, ButtonRow } from "../ui/button/Button";
import {
  ControlBody,
  ControlCell,
  ControlColumn,
  ControlHead,
  ControlRow,
  ControlRowHeading,
  ControlTable,
} from "../ui/table/ControlTable";
import { Choice, Field } from "./components";
import type { LiveSetting, SettingsGroup } from "./groups";
import { heldBack } from "./heldBack";
import { olderChats } from "./olderChats";
import { PairPhone } from "./PairPhone";
import { approvesSaid, keyChangedSaid, newKeySaid, shortKey } from "./phoneKeyWords";

/**
 * **You › This machine › Phones** (#9759, #9760; ADR 0136): the phones paired with this
 * computer, each with Remove, and the route they come in on: whether it is on, the one network it
 * listens on, and its port. And the open chats a phone is shown only the conversation of, each with
 * the press that lets phones be shown it whole (`olderChats.tsx`), and what phones aren't shown until the
 * person says so (`heldBack.tsx`).
 *
 * **Nothing listens until the person turns it on here**, and then only on the network they chose,
 * while a phone is paired or a pairing code is live. What it listens on now, or why it listens on
 * nothing, is said under the switch.
 *
 * **One read, shared by the rows** and read again on a beat while the group is drawn, since a
 * phone links and leaves on its own. Every refusal is said in its row, in the core's words.
 */
export function phonesGroup(): SettingsGroup {
  return {
    id: PHONES,
    label: "Phones",
    help: "The phones that answer this machine's chats, and how they reach it. A phone reads the Inbox and answers questions. It has no terminal, reads no secret and changes no rule.",
    sub: true,
    settings: [pairedPhones, heldBack, olderChats, routeOn, routeNetwork, routePort],
  };
}

/** The group's address. */
export const PHONES = "you.machine.phones";

/** How often the phones are read again while the group is drawn. */
const READ_EVERY = 2_000;

/** The port a phone's route has until the person chooses another, as the host has it. */
const DEFAULT_PORT = 47_810;

type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; shown: PhonesShown };

type Row = "phones" | "on" | "network" | "port";

let read: Read = { state: "reading" };
let refused: Partial<Record<Row, string>> = {};
/** The new key a press found in the place of the one it named, by its phone. */
let changed: Readonly<Record<string, string>> = {};
const listeners = new Set<() => void>();
/** The newest read out: an answer to an older one is dropped. */
let reading = 0;
let stopReading: (() => void) | undefined;

function told() {
  for (const one of listeners) one();
}

async function reread() {
  const mine = ++reading;
  const said = await commands
    .phonesShown()
    .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  if (mine !== reading) return;
  read =
    said.status === "error"
      ? { state: "trouble", trouble: said.error }
      : // A core that answered nothing is said as trouble, never drawn.
        typeof said.data === "object" && said.data !== null
        ? { state: "read", shown: said.data }
        : { state: "trouble", trouble: "purlis did not say which phones are paired." };
  told();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (listeners.size === 1) {
    void reread();
    stopReading = everyWhileShown(READ_EVERY, () => void reread());
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    stopReading?.();
    stopReading = undefined;
    // What was refused, or read, is not said of a later visit.
    reading += 1;
    read = { state: "reading" };
    refused = {};
    changed = {};
  };
}

const usePhones = () => useSyncExternalStore(subscribe, () => read);

/** Does one thing a row asked for, says in that row why it was refused, then reads again. */
async function done(
  row: Row,
  act: () => Promise<{ status: "ok" } | { status: "error"; error: string }>,
) {
  const said = await act().catch((err: unknown) => ({
    status: "error" as const,
    error: String(err),
  }));
  const rest = { ...refused };
  Reflect.deleteProperty(rest, row);
  refused = said.status === "error" ? { ...rest, [row]: said.error } : rest;
  await reread();
}

/** **The person's press on `key`**, the new key `phone` made: use it, or drop it. The press names
 *  the key it was drawn with, so where the phone has made another since it does nothing, and the
 *  row says so. */
async function settle(phone: PhoneShown, key: PhoneWaitingKeyShown, useIt: boolean) {
  changed = Object.fromEntries(Object.entries(changed).filter(([one]) => one !== phone.device));
  await done("phones", () => commands.settlePhoneKey(phone.device, key.key, useIt));
  if (refused.phones === undefined || read.state !== "read") return;
  const now = read.shown.phones.find((one) => one.device === phone.device)?.waiting_key;
  if (now === undefined || now === null || now.key === key.key) return;
  changed = { ...changed, [phone.device]: now.key };
  const rest = { ...refused };
  Reflect.deleteProperty(rest, "phones");
  refused = rest;
  told();
}

/** Why a row has nothing to show, or why its last change was refused. */
function errorOf(now: Read, row: Row): string[] | undefined {
  const said = refused[row];
  if (said !== undefined) return [said];
  // Said once, in the first row.
  return row === "phones" && now.state === "trouble" ? [now.trouble] : undefined;
}

const routeOf = (now: Read): PhoneRouteShown | undefined =>
  now.state === "read" ? (now.shown.route ?? undefined) : undefined;

/** A network as the person picks it: what it is, what this machine calls it, and its addresses. */
const networkSaid = (one: PhoneNetworkShown): string =>
  `${one.kind === "private" ? "Private network" : "Local network"} ${one.name}, ${one.range}`;

const TROUBLE: Record<PhoneRouteTrouble, string> = {
  another_network:
    "Not listening: this machine is not on the network you chose. It listens again once it is back, or choose another network.",
  port_taken: "Not listening: another program uses this port. Choose another port.",
  port_a_chat_may_reach:
    "Not listening: a running chat may reach this port. End that chat or choose another port.",
  cannot_listen: "Not listening: purlis could not open the port on this network.",
  no_key: "Not listening: purlis could not read this machine's key from the keychain.",
  other: "Not listening: the session host gave a reason this version of purlis does not know.",
};

/** What the route does now, in a sentence. */
export function routeSaid(route: PhoneRouteShown, phones: number): string {
  if (!route.on) return "Off. This machine listens for no phone.";
  if (route.trouble !== null) return TROUBLE[route.trouble];
  if (route.listening.length > 0) return `Listening on ${route.listening.join(" and ")}.`;
  return phones === 0 ? "On. It listens once you pair a phone." : "On. It is starting to listen.";
}

export const pairedPhones: LiveSetting = {
  id: `${PHONES}.paired`,
  label: "Paired phones",
  help: "",
  writes: "this machine",
  useControl: function usePairedPhones() {
    const now = usePhones();
    const [asking, setAsking] = useState<PhoneShown>();
    const [pairing, setPairing] = useState(false);
    const phones = now.state === "read" ? now.shown.phones : [];
    const route = routeOf(now);
    return {
      grouped: true,
      error: errorOf(now, "phones"),
      control: (ids) => (
        <div role="group" aria-labelledby={ids.labelledBy} aria-describedby={ids.describedBy}>
          {now.state === "reading" && (
            <p className="ui-setting-help ui-text-secondary">Reading the paired phones…</p>
          )}
          {now.state === "read" &&
            (phones.length === 0 ? (
              <p className="ui-setting-help ui-text-secondary">No phone is paired yet.</p>
            ) : (
              <PhonesTable phones={phones} onRemove={setAsking} />
            ))}
          <ButtonRow>
            <Button isDisabled={route?.on !== true} onPress={() => setPairing(true)}>
              Pair a phone…
            </Button>
          </ButtonRow>
          {route !== undefined && !route.on && (
            <p className="ui-setting-help ui-text-secondary">
              Turn on Let phones connect below to pair a phone.
            </p>
          )}
          {asking !== undefined && (
            <RemovePhone
              phone={asking}
              onCancel={() => setAsking(undefined)}
              onRemove={() => {
                setAsking(undefined);
                void done("phones", () => commands.removePhone(asking.device));
              }}
            />
          )}
          {pairing && (
            <PairPhone
              onClose={() => {
                setPairing(false);
                void reread();
              }}
            />
          )}
        </div>
      ),
    };
  },
};

function PhonesTable({
  phones,
  onRemove,
}: {
  phones: readonly PhoneShown[];
  onRemove: (phone: PhoneShown) => void;
}) {
  return (
    <ControlTable className="ui-record-table" stacks aria-label="Paired phones">
      <ControlHead>
        <ControlColumn>Phone</ControlColumn>
        <ControlColumn>Approval</ControlColumn>
        <ControlColumn>Last connected</ControlColumn>
        <ControlColumn actions hideName>
          Actions
        </ControlColumn>
      </ControlHead>
      <ControlBody>
        {phones.map((phone) => (
          <ControlRow key={phone.device}>
            <ControlRowHeading>
              {/* The phone's own words, kept from turning what is beside them around. */}
              <bdi>{phone.name}</bdi>
            </ControlRowHeading>
            <ControlCell heading="Approval">
              {approvesSaid(phone.approves)}
              {phone.waiting_key != null && <NewKey phone={phone} waiting={phone.waiting_key} />}
            </ControlCell>
            <ControlCell heading="Last connected">
              <LastConnected phone={phone} />
            </ControlCell>
            <ControlCell actions>
              <Button
                variant="danger"
                aria-label={`Remove ${phone.name}`}
                onPress={() => onRemove(phone)}
              >
                Remove
              </Button>
            </ControlCell>
          </ControlRow>
        ))}
      </ControlBody>
    </ControlTable>
  );
}

/** **A phone's new key, and the press that admits it** (ADR 0136 as amended 2026-12-26): it signs
 *  nothing until the person presses Use this key here. */
function NewKey({ phone, waiting }: { phone: PhoneShown; waiting: PhoneWaitingKeyShown }) {
  /** Which of the two was pressed, while it is on its way. */
  const [pressed, setPressed] = useState<"use" | "drop">();
  const press = (useIt: boolean) => {
    if (pressed !== undefined) return;
    setPressed(useIt ? "use" : "drop");
    void settle(phone, waiting, useIt).finally(() => setPressed(undefined));
  };
  return (
    <div className="ui-phone-new-key" role="group" aria-label={`New key from ${phone.name}`}>
      <p role={changed[phone.device] === waiting.key ? "alert" : undefined}>
        {changed[phone.device] === waiting.key
          ? keyChangedSaid(waiting, new Date())
          : newKeySaid(phone.name, waiting, new Date())}
      </p>
      <p className="ui-text-secondary">
        New key from <bdi>{phone.name}</bdi>:{" "}
        <code className="ui-text-code">{shortKey(waiting.key)}</code>
      </p>
      <ButtonRow>
        <Button
          variant="grants"
          aria-label={`Use this key for ${phone.name}`}
          pending={pressed === "use"}
          unavailable={pressed !== undefined}
          onPress={() => press(true)}
        >
          Use this key
        </Button>
        <Button
          aria-label={`Don't use it for ${phone.name}`}
          pending={pressed === "drop"}
          unavailable={pressed !== undefined}
          onPress={() => press(false)}
        >
          Don't use it
        </Button>
      </ButtonRow>
    </div>
  );
}

/** When a phone was last connected, in words that move with the clock. */
function LastConnected({ phone }: { phone: PhoneShown }) {
  const now = useNow();
  if (phone.linked) return <>Connected now</>;
  if (phone.last_seen === null) return <>Not yet</>;
  return <>{agoSaid(now / 1000 - phone.last_seen)}</>;
}

/** How long ago, to the minute, the hour or the day. */
export function agoSaid(seconds: number): string {
  const said = (count: number, unit: string) => `${count} ${unit}${count === 1 ? "" : "s"} ago`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return "Less than a minute ago";
  if (minutes < 60) return said(minutes, "minute");
  if (minutes < 24 * 60) return said(Math.floor(minutes / 60), "hour");
  return said(Math.floor(minutes / (24 * 60)), "day");
}

/** **Remove {phone}?**: what goes, and that the phone itself is told nothing it must be trusted
 *  to do. */
export function RemovePhone({
  phone,
  onCancel,
  onRemove,
}: {
  phone: PhoneShown;
  onCancel: () => void;
  onRemove: () => void;
}) {
  return (
    <AlertDialog
      onClose={onCancel}
      title={`Remove ${phone.name}?`}
      description="Its connection ends at once, and it can no longer read or answer anything here. To use it again, pair it again."
      main={{ children: "Remove phone", variant: "danger", onPress: onRemove }}
    />
  );
}

const routeOn: LiveSetting = {
  id: `${PHONES}.on`,
  label: "Let phones connect",
  help: "While on, this machine listens for your paired phones on the network you choose, and on no other. A phone proves its key before anything it says is read.",
  writes: "this machine",
  useControl: function useRouteOn() {
    const now = usePhones();
    const route = routeOf(now);
    const phones = now.state === "read" ? now.shown.phones.length : 0;
    const turn = (on: boolean) => {
      if (route === undefined) return;
      // The first time on, the one network there is: with more than one, the person chooses.
      const only =
        route.network === null && route.networks.length === 1 ? route.networks[0].id : null;
      void done("on", () => commands.setPhoneRoute(on, on ? only : null, null));
    };
    return {
      error: errorOf(now, "on"),
      control: (ids) => (
        <>
          <Choice
            kind="switch"
            ids={ids}
            checked={route?.on ?? false}
            disabled={route === undefined}
            onCheckedChange={turn}
          />
          {route !== undefined && (
            <p className="ui-setting-help ui-text-secondary" role="status">
              {routeSaid(route, phones)}
            </p>
          )}
        </>
      ),
    };
  },
};

const routeNetwork: LiveSetting = {
  id: `${PHONES}.network`,
  label: "Network",
  help: "The one network phones reach this machine on: your local network, or a private network such as a VPN.",
  writes: "this machine",
  useControl: function useRouteNetwork() {
    const now = usePhones();
    const route = routeOf(now);
    const here = route?.networks ?? [];
    const chosen = route?.network ?? undefined;
    const away = chosen !== undefined && !here.some((one) => one.id === chosen.id);
    return {
      error: errorOf(now, "network"),
      control: (ids) => (
        <Choice
          kind="select"
          ids={ids}
          value={chosen?.id}
          unset={chosen === undefined ? "Choose a network" : undefined}
          disabled={route === undefined || here.length === 0}
          options={[
            ...here.map((one) => ({ value: one.id, label: networkSaid(one) })),
            // The one chosen stays named while this machine is away from it.
            ...(away
              ? [
                  {
                    value: chosen.id,
                    label: `${networkSaid(chosen)} (not here now)`,
                    disabled: true,
                  },
                ]
              : []),
          ]}
          onValueChange={(to) => {
            if (route === undefined || to === "" || to === chosen?.id) return;
            void done("network", () => commands.setPhoneRoute(route.on, to, null));
          }}
        />
      ),
    };
  },
};

const routePort: LiveSetting = {
  id: `${PHONES}.port`,
  label: "Port",
  help: "The port this machine listens on for phones. A phone paired before you change it finds the new one on the same network.",
  writes: "this machine",
  useControl: function useRoutePort() {
    const now = usePhones();
    const route = routeOf(now);
    const [typed, setTyped] = useState<string>();
    // What the host holds replaces what was typed once it is read again.
    useEffect(() => setTyped(undefined), [route?.port]);
    const write = (port: number) => {
      if (route !== undefined)
        void done("port", () => commands.setPhoneRoute(route.on, null, port));
    };
    const commit = () => {
      if (typed === undefined || route === undefined) return;
      const said = typed.trim();
      setTyped(undefined);
      if (said === "" || said === String(route.port)) return;
      const port = Number(said);
      if (!Number.isInteger(port) || port < 1024 || port > 65_535) {
        refused = { ...refused, port: "Nothing was changed: choose a port from 1024 to 65535." };
        told();
        return;
      }
      write(port);
    };
    return {
      error: errorOf(now, "port"),
      control: (ids) => (
        <Field
          kind="text"
          ids={ids}
          inputMode="numeric"
          size={6}
          disabled={route === undefined}
          value={typed ?? (route === undefined ? "" : String(route.port))}
          onChange={setTyped}
          onCommit={commit}
        />
      ),
      reset:
        route === undefined
          ? undefined
          : {
              label: `Reset to ${DEFAULT_PORT}`,
              nothing: route.port === DEFAULT_PORT,
              onReset: () => write(DEFAULT_PORT),
            },
    };
  },
};
