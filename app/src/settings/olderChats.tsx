// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › This machine › Phones › Older chats** (#10585; ADR 0138 as amended 2026-12-28): the open
 * chats that began before what purlis knows of their secrets, of which a phone is shown the
 * conversation only, each with the person's one press that lets phones be shown it whole, and with the
 * press that takes it back once they have.
 *
 * **The press names the chat it was drawn with**, so where that one closed since it does nothing, and
 * the row says so. The list is read again on a beat while it is drawn, as chats close by themselves.
 *
 * **No row moves while the pointer or the keyboard is in the list** ({@link inPlace}), so a press lands
 * on the chat it was aimed at. A row that was pressed stays in its place too.
 *
 * **A press is acted on once**: a row's two presses stand in one place, so one that comes within
 * {@link SETTLE_MS} of the row changing from the one to the other does nothing, and the line under
 * the list says so, and names the press the row has now.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type ChatFromBefore } from "../bindings";
import { placedAt } from "../inboxRowParts";
import { SETTLE_MS } from "../noticeSettle";
import { pressBegan } from "../pressBegan";
import { Button } from "../ui/button/Button";
import {
  ControlBody,
  ControlCell,
  ControlColumn,
  ControlHead,
  ControlRow,
  ControlRowHeading,
  ControlTable,
} from "../ui/table/ControlTable";
import { everyWhileShown } from "../whileShown";
import type { LiveSetting } from "./groups";

/** How often the list is read again while it is drawn. */
const READ_EVERY = 5_000;

const keyOf = (one: ChatFromBefore) => `${one.plane} ${one.chat}`;

/** `now` with each chat of `was` where it was, one that closed since too, and the new ones last. */
function inPlace(
  was: readonly ChatFromBefore[],
  now: readonly ChatFromBefore[],
): readonly ChatFromBefore[] {
  const left = new Map(now.map((one) => [keyOf(one), one]));
  const kept = was.map((one) => {
    const said = left.get(keyOf(one));
    left.delete(keyOf(one));
    return said ?? one;
  });
  return [...kept, ...left.values()];
}

/** What phones are shown of the chat `name`. */
const shownSaid = (name: string, whole: boolean) =>
  whole ? `Phones now show all of ${name}.` : `Phones now show only the conversation of ${name}.`;

/** What a row's press reads, by whether phones are shown its chat whole. */
const pressSays = (shown: boolean) => (shown ? "Stop showing" : "Show on phones");

/** What is said of a press that came as its row had just changed: how it stands, and what to do. */
const heldSaid = ({ name, shown }: ChatFromBefore) =>
  `${shownSaid(name, shown)} The button had just changed, so your last press did nothing. ` +
  `Press ${pressSays(shown)} to ${shown ? "take it back" : "show all of it"}.`;

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

export const olderChats: LiveSetting = {
  id: "you.machine.phones.older",
  label: "Older chats",
  help: "purlis may not know every secret these chats have shown, as after an update or a restart. A phone sees their conversation only. Show on phones adds the screen, the changes and the asks of a chat, and a secret it showed earlier may reach your phone unmasked. Stop showing takes them away again.",
  writes: "this machine",
  useControl: function useOlderChats() {
    const [chats, setChats] = useState<readonly ChatFromBefore[]>();
    const [trouble, setTrouble] = useState<string>();
    /** Why the last press was refused, and the row it was on. */
    const [refused, setRefused] = useState<{ row: string; why: string }>();
    /** What the last press did, with a count, so the same words said twice are a new node, heard
     *  again. */
    const [done, setDone] = useState({ said: "", count: 0 });
    const say = (said: string) => setDone((was) => ({ said, count: was.count + 1 }));
    /** The newest read out: an answer to an older one is dropped. */
    const reading = useRef(0);
    const group = useRef<HTMLDivElement>(null);
    const pointerIn = useRef(false);
    const reread = useCallback(async () => {
      const mine = ++reading.current;
      const said = await commands.chatsFromBefore().catch(failed);
      if (mine !== reading.current) return;
      if (said.status === "error") setTrouble(said.error);
      // A core that answered nothing is said as trouble, never drawn.
      else if (!Array.isArray(said.data)) setTrouble("purlis did not say which chats these are.");
      else {
        setTrouble(undefined);
        const inUse = pointerIn.current || group.current?.contains(document.activeElement);
        setChats((was) => (inUse && was !== undefined ? inPlace(was, said.data) : said.data));
      }
    }, []);
    useEffect(() => {
      void reread();
      const stop = everyWhileShown(READ_EVERY, () => void reread());
      return () => {
        reading.current += 1;
        stop();
      };
    }, [reread]);
    const press = async (one: ChatFromBefore) => {
      setRefused(undefined);
      say("");
      const whole = !one.shown;
      const said = await commands
        .showChatOnPhones(one.plane, one.session, one.chat, whole)
        .catch(failed);
      if (said.status === "error") setRefused({ row: keyOf(one), why: said.error });
      else say(shownSaid(one.name, whole));
      await reread();
    };
    const pressedTooSoon = (one: ChatFromBefore) => {
      // Why a press on another row was refused still stands.
      setRefused((was) => (was?.row === keyOf(one) ? undefined : was));
      say(heldSaid(one));
    };
    const why = refused?.why ?? trouble;
    return {
      grouped: true,
      error: why === undefined ? undefined : [why],
      control: (ids) => (
        <div
          ref={group}
          role="group"
          aria-labelledby={ids.labelledBy}
          aria-describedby={ids.describedBy}
          onPointerEnter={() => {
            pointerIn.current = true;
          }}
          onPointerLeave={() => {
            pointerIn.current = false;
          }}
        >
          {chats === undefined && trouble === undefined && (
            <p className="ui-setting-help ui-text-secondary">Reading the open chats…</p>
          )}
          {chats?.length === 0 && (
            <p className="ui-setting-help ui-text-secondary">No open chat is an older one.</p>
          )}
          {chats !== undefined && chats.length > 0 && (
            <OlderChatsTable chats={chats} onPress={press} onTooSoon={pressedTooSoon} />
          )}
          <p className="ui-setting-help ui-text-secondary" role="status">
            {done.said === "" ? null : <span key={done.count}>{done.said}</span>}
          </p>
        </div>
      ),
    };
  },
};

interface Presses {
  onPress: (one: ChatFromBefore) => Promise<void>;
  /** A press that did nothing, as its row had just changed. */
  onTooSoon: (one: ChatFromBefore) => void;
}

function OlderChatsTable({ chats, ...presses }: Presses & { chats: readonly ChatFromBefore[] }) {
  return (
    <ControlTable className="ui-record-table" stacks aria-label="Older chats">
      <ControlHead>
        <ControlColumn>Chat</ControlColumn>
        <ControlColumn>Project</ControlColumn>
        <ControlColumn actions hideName>
          Actions
        </ControlColumn>
      </ControlHead>
      <ControlBody>
        {chats.map((one) => (
          <OlderChatRow key={keyOf(one)} one={one} {...presses} />
        ))}
      </ControlBody>
    </ControlTable>
  );
}

function OlderChatRow({ one, onPress, onTooSoon }: Presses & { one: ChatFromBefore }) {
  // When the row changed to the press it has now, taken in the render that draws it. The one it was
  // first drawn with took no other's place.
  const [drawn, setDrawn] = useState({ shown: one.shown, at: -Infinity });
  if (drawn.shown !== one.shown) setDrawn({ shown: one.shown, at: placedAt() });
  const says = pressSays(one.shown);
  return (
    <ControlRow>
      <ControlRowHeading>
        <bdi>{one.name}</bdi>
      </ControlRowHeading>
      <ControlCell heading="Project">
        <bdi>{one.project}</bdi>
      </ControlCell>
      <ControlCell actions>
        <Button
          variant={one.shown ? "secondary" : "grants"}
          aria-label={`${says}: ${one.name}`}
          onPress={() => (pressBegan() - drawn.at < SETTLE_MS ? onTooSoon(one) : onPress(one))}
        >
          {says}
        </Button>
      </ControlCell>
    </ControlRow>
  );
}
