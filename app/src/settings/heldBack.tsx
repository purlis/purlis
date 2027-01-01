// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › This machine › Phones › What phones aren't shown** (#10619; ADR 0138 as amended 2026-12-31):
 * where purlis can't tell which chats were given a secret it can't mask, paired phones are shown less, and
 * nothing but the person's yes here ends that. The row says what is held back and names the chats. Its button
 * asks first (`ShowPhonesAgain.tsx`).
 *
 * **The yes names what was read**, so where more became unknown since, or a chat would be shown that was not
 * named, nothing changes and the row says so.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type HeldBack } from "../bindings";
import { Button } from "../ui/button/Button";
import { everyWhileShown } from "../whileShown";
import type { LiveSetting } from "./groups";
import { heldBackMoved } from "./heldBackMoved";
import { heldBackSaid } from "./heldBackWords";
import { ShowPhonesAgain } from "./ShowPhonesAgain";

/** How often it is read again while the row is drawn. */
const READ_EVERY = 5_000;

const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });

export const heldBack: LiveSetting = {
  id: "you.machine.phones.held",
  label: "What phones aren't shown",
  help: "purlis masks the secrets it knows in all that a paired phone is shown. Where it can't tell which chats were given a secret it can't mask, it shows phones less until you say otherwise here.",
  writes: "this machine",
  useControl: function useHeldBack() {
    /** What is held back: null for nothing, and undefined until it was read. */
    const [held, setHeld] = useState<HeldBack | null>();
    /** What the person is asked about, as it was when they were. */
    const [asked, setAsked] = useState<HeldBack>();
    const [trouble, setTrouble] = useState<string>();
    const [refused, setRefused] = useState<string>();
    const [said, setSaid] = useState("");
    /** The newest read out: an answer to an older one is dropped. */
    const reading = useRef(0);
    const reread = useCallback(async () => {
      const mine = ++reading.current;
      const now = await commands.phonesHeldBack().catch(failed);
      if (mine !== reading.current) return;
      if (now.status === "error") return setTrouble(now.error);
      setTrouble(undefined);
      setHeld(now.data ?? null);
      // What was let go on no longer says how it is.
      if (now.data) setSaid("");
    }, []);
    useEffect(() => {
      void reread();
      const stop = everyWhileShown(READ_EVERY, () => void reread());
      return () => {
        reading.current += 1;
        stop();
      };
    }, [reread]);
    const show = async ({ read }: HeldBack) => {
      setAsked(undefined);
      setRefused(undefined);
      const done = await commands.showPhonesAgain(read).catch(failed);
      if (done.status === "error") setRefused(done.error);
      setSaid(done.status === "ok" ? "Phones are shown these chats again." : "");
      heldBackMoved();
      await reread();
    };
    const why = refused ?? trouble;
    return {
      grouped: true,
      error: why === undefined ? undefined : [why],
      control: (ids) => (
        <div role="group" aria-labelledby={ids.labelledBy} aria-describedby={ids.describedBy}>
          {held === null && said === "" && (
            <p className="ui-setting-help ui-text-secondary">Nothing is held back.</p>
          )}
          {held && (
            <>
              <p className="ui-setting-help">{heldBackSaid(held)}</p>
              {!held.another_app && !held.older_host && (
                <Button onPress={() => setAsked(held)}>Show again…</Button>
              )}
            </>
          )}
          <p className="ui-setting-help ui-text-secondary" role="status">
            {said}
          </p>
          {asked && (
            <ShowPhonesAgain
              held={asked}
              onCancel={() => setAsked(undefined)}
              onShow={() => void show(asked)}
            />
          )}
        </div>
      ),
    };
  },
};
