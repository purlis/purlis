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
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type ChatFromBefore } from "../bindings";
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

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

export const olderChats: LiveSetting = {
  id: "you.machine.phones.older",
  label: "Older chats",
  help: "purlis may not know every secret these chats have shown, as after an update or a restart. A phone sees their conversation only. Show on phones adds the screen, the changes and the asks of a chat, and a secret it showed earlier may reach your phone unmasked. Stop showing takes them away again.",
  writes: "this machine",
  useControl: function useOlderChats() {
    const [chats, setChats] = useState<readonly ChatFromBefore[]>();
    const [trouble, setTrouble] = useState<string>();
    /** Why the last press was refused. */
    const [refused, setRefused] = useState<string>();
    /** What the last press did. */
    const [done, setDone] = useState<string>();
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
      setDone(undefined);
      const whole = !one.shown;
      const said = await commands
        .showChatOnPhones(one.plane, one.session, one.chat, whole)
        .catch(failed);
      if (said.status === "error") setRefused(said.error);
      else
        setDone(
          whole
            ? `Phones now show all of ${one.name}.`
            : `Phones now show only the conversation of ${one.name}.`,
        );
      await reread();
    };
    const why = refused ?? trouble;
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
            <p className="ui-setting-help ui-text-secondary">
              Phones can be shown every open chat.
            </p>
          )}
          {chats !== undefined && chats.length > 0 && (
            <OlderChatsTable chats={chats} onPress={press} />
          )}
          <p className="ui-setting-help ui-text-secondary" role="status">
            {done}
          </p>
        </div>
      ),
    };
  },
};

function OlderChatsTable({
  chats,
  onPress,
}: {
  chats: readonly ChatFromBefore[];
  onPress: (one: ChatFromBefore) => Promise<void>;
}) {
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
          <ControlRow key={keyOf(one)}>
            <ControlRowHeading>
              <bdi>{one.name}</bdi>
            </ControlRowHeading>
            <ControlCell heading="Project">
              <bdi>{one.project}</bdi>
            </ControlCell>
            <ControlCell actions>
              <Button
                variant={one.shown ? "secondary" : "grants"}
                aria-label={`${one.shown ? "Stop showing" : "Show on phones"}: ${one.name}`}
                onPress={() => onPress(one)}
              >
                {one.shown ? "Stop showing" : "Show on phones"}
              </Button>
            </ControlCell>
          </ControlRow>
        ))}
      </ControlBody>
    </ControlTable>
  );
}
