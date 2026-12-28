// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › This machine › Phones › Older chats** (#10585; ADR 0138 as amended 2026-12-28): the open
 * chats that began before what purlis knows of their secrets, of which a phone is shown the
 * conversation only, each with the person's one press that lets phones be shown it whole.
 *
 * **The press names the chat it was drawn with**, so where that one closed since it does nothing, and
 * the row says so. The list is read again on a beat while it is drawn, as chats close by themselves.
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

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

export const olderChats: LiveSetting = {
  id: "you.machine.phones.older",
  label: "Older chats",
  help: "These chats began before purlis was updated or restarted, so purlis may not know every secret they showed. A phone sees their conversation only. Show on phones adds the screen, the changes and the asks of a chat, and a secret it showed back then may reach your phone unmasked.",
  writes: "this machine",
  useControl: function useOlderChats() {
    const [chats, setChats] = useState<readonly ChatFromBefore[]>();
    const [trouble, setTrouble] = useState<string>();
    /** Why the last press was refused. */
    const [refused, setRefused] = useState<string>();
    /** The chat the last press let phones be shown, by its name. */
    const [shown, setShown] = useState<string>();
    /** The newest read out: an answer to an older one is dropped. */
    const reading = useRef(0);
    const group = useRef<HTMLDivElement>(null);
    const reread = useCallback(async () => {
      const mine = ++reading.current;
      const said = await commands.chatsFromBefore().catch(failed);
      if (mine !== reading.current) return;
      if (said.status === "error") setTrouble(said.error);
      // A core that answered nothing is said as trouble, never drawn.
      else if (!Array.isArray(said.data)) setTrouble("purlis did not say which chats these are.");
      else {
        setTrouble(undefined);
        setChats(said.data);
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
    const show = async (one: ChatFromBefore) => {
      setRefused(undefined);
      setShown(undefined);
      const said = await commands.showChatOnPhones(one.plane, one.session, one.chat).catch(failed);
      if (said.status === "error") setRefused(said.error);
      else setShown(one.name);
      // Its row goes, and the keyboard stays in the list.
      group.current?.focus();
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
          tabIndex={-1}
          aria-labelledby={ids.labelledBy}
          aria-describedby={ids.describedBy}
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
            <OlderChatsTable chats={chats} onShow={show} />
          )}
          <p className="ui-setting-help ui-text-secondary" role="status">
            {shown === undefined ? "" : `Phones are now shown ${shown}.`}
          </p>
        </div>
      ),
    };
  },
};

function OlderChatsTable({
  chats,
  onShow,
}: {
  chats: readonly ChatFromBefore[];
  onShow: (one: ChatFromBefore) => Promise<void>;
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
          <ControlRow key={`${one.plane} ${one.chat}`}>
            <ControlRowHeading>
              <bdi>{one.name}</bdi>
            </ControlRowHeading>
            <ControlCell heading="Project">
              <bdi>{one.project}</bdi>
            </ControlCell>
            <ControlCell actions>
              <Button
                variant="grants"
                aria-label={`Show on phones: ${one.name}`}
                // Never as at work: that is announced by a label naming this button, which goes with its
                // row. The line under the list says what came of the press.
                onPress={() => void onShow(one)}
              >
                Show on phones
              </Button>
            </ControlCell>
          </ControlRow>
        ))}
      </ControlBody>
    </ControlTable>
  );
}
