// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useContext, useId, useMemo, useState } from "react";
import { commands, type PlaneId, type Shown } from "./bindings";
import { asksMoved } from "./asks";
import { useAskPersona } from "./AskPersona";
import { useDispatchesHeld } from "./dispatchesHeld";
import { Notice, NoticeOf, type NoticeAction } from "./Notice";
import { runGrantsMoved } from "./sandboxAsked";
import { useVaultRefusals } from "./vaultRefusals";
import { ALLOWED_LIST, OPEN_ALLOWED_LIST } from "./settings/links";
import { showSettings } from "./settings/show";

/** What a press answers: the sentence the Notice then says, or nothing for Keep blocked. */
type Answer =
  | { status: "ok"; data: { said: string; allowed_list: boolean } | null }
  | { status: "error"; error: string };

/**
 * **A vault this chat was refused for its persona, on its tab** (#1430), like a blocked host's:
 * which vault, which persona the chat runs as, and who the vault is tagged for. It is never a
 * dead end. It offers
 *
 * - **Allow {persona} to use this vault**: every chat opened as that persona may use the vault
 *   in this project on this machine. The core takes the persona from its own record of the
 *   chat, audits it, and keeps it where no chat writes; it is listed in Settings › Sandbox ›
 *   Network, and removed there. The chat does not restart: its next run reads it. The core
 *   tells the chat what now runs only when that is safe (a waiting chat now, a
 *   chat mid-turn when its turn ends), and otherwise the Notice says to ask the chat.
 * - **Keep blocked**: puts the Notice away, and the chat is told in one line not to retry
 *   (#1987). The chat's next try raises it again.
 *
 * **It never loops** (qw385): after any press, every chat's refusals of the project are read
 * again, so a Notice the core no longer holds (answered by an Allow on another chat of the same
 * persona) goes, saying once what the press answered.
 *
 * - **Dispatch to {persona}…**, where the vault is tagged for a persona the project defines
 *   (#1438): opens Ask {persona} for this chat, the dialog its tab's menu opens, and you type
 *   what to ask, and puts the Notice away (`put_away_refused_vault`), telling the chat nothing:
 *   nothing was kept blocked (#1987). The chat's own refusal also told it how to dispatch to
 *   that persona.
 *
 * **The dialog opens empty.** What is typed there reaches the new chat as your own words, so
 * this Notice hands it nothing a chat produced: not the command that was refused, and not the
 * vault's name. It names the chat and the persona, which are purlis's own records. The dialog
 * says so when it is opened from here.
 *
 * - **Show the request**, in place of Dispatch to {persona}…, where this chat has already asked
 *   that persona and its dispatch is held for you (#1481): the Notice says so and the button
 *   goes to that question, on this pane. Dispatching is the chat's own work; the manual way is
 *   for when the chat has not asked, and offering both sent the person to an empty form while
 *   the chat's own request waited for an answer.
 *
 * Only a press does any of it. Where an administrator's policy forbids Allow, it is not
 * offered, and the Notice says what policy forbids and who set it.
 *
 * **Drawn for a chat that is not on screen** (#1538), on the pane it returns to: the Notice starts
 * with the chat's whole path (`NoticeOf`), so its own sentences say "it" and "that chat", never
 * "this chat", which would read as the chat on screen. On its own pane it says "this chat".
 *
 * The persona the chat runs as is drawn as the sentence's mark, on what Allow answered too
 * (#1454).
 *
 * The core holds what was refused; this reads it when the pane mounts and each time the core
 * says a chat was refused (`chat-vault-refused`), so a refusal that arrives while the pane is
 * away is on it when it comes back.
 */
export function VaultRefusedNotice({
  plane,
  session,
  requestHere = true,
  onShowInbox,
  asks,
  onWay,
}: {
  plane: PlaneId;
  session: number;
  /**
   * **Whether this pane draws the chat's held dispatch** (#1695): a pane draws at most two of
   * its chat's asks, so the request may wait in the Inbox alone. Then this says so, and Show
   * the request opens the Inbox, never a press that goes nowhere.
   */
  requestHere?: boolean;
  /** Opens the project's Inbox. */
  onShowInbox?: () => void;
  /**
   * **This chat's vault asks the registry lists for its pane** (#5160): the Inbox's own, so the
   * Notice draws a refusal only while the Inbox lists it too. Nothing before the first read,
   * when it draws what the core holds.
   */
  asks?: readonly Shown[];
  /** An answer of its ask's was taken here: the label pressed, and that ask (#1700). */
  onWay?: (answer: string, ask: Shown) => void;
}) {
  const id = useId();
  /** "this chat" on its own pane; "it" where its path is said first (#1538). */
  const offScreen = useContext(NoticeOf) !== null;
  const self = offScreen ? "it" : "this chat";
  const Self = offScreen ? "It" : "This chat";
  const that = offScreen ? "that chat" : "this chat";
  const That = offScreen ? "That chat" : "This chat";
  const { refused: held, heard, read } = useVaultRefusals(plane, session);
  const refused = useMemo(() => {
    if (asks === undefined) return held;
    const listed = new Set(
      asks.flatMap((ask) => (ask.answer.via === "vault" ? [ask.answer.vault] : [])),
    );
    return held.filter((one) => listed.has(one.vault));
  }, [asks, held]);
  /** What the last press answered, and the persona it was for, said until it is put away; and
   *  whether it sends the person to Settings › Sandbox › Network › Allowed, which it then links to (#5939). */
  const [answered, setAnswered] = useState<{
    persona: string;
    said: string;
    allowedList: boolean;
  }>();
  const [said, setSaid] = useState<string>();
  const [busy, setBusy] = useState(false);
  const askPersona = useAskPersona();
  const { waiting } = useDispatchesHeld(plane, session);

  // The core said this chat was refused again: what the last press answered is put away, so
  // the new refusal is what the pane says. Adjusted while rendering, as React has state
  // follow what it is drawn from.
  const [heardAt, setHeardAt] = useState(heard);
  if (heardAt !== heard) {
    setHeardAt(heard);
    setAnswered(undefined);
  }

  if (answered !== undefined)
    return (
      <Notice
        cause={`vault-refused:${session}:answered`}
        at="pane"
        tone="news"
        label="Vault"
        persona={answered.persona}
        link={
          answered.allowedList
            ? {
                label: OPEN_ALLOWED_LIST,
                onPress: () =>
                  showSettings({
                    level: "project",
                    plane,
                    link: ALLOWED_LIST,
                    origin: { plane, chat: session },
                  }),
              }
            : undefined
        }
        onDismiss={() => setAnswered(undefined)}
      >
        {answered.said}
      </Notice>
    );

  const newest = refused[refused.length - 1];
  // A press the core refused because the refusal is gone (answered from another chat's Notice,
  // or put away since): the Notice is not drawn again, and what the press answered is said
  // once, so no press can loop (qw385).
  if (newest === undefined)
    return said === undefined ? null : (
      <Notice
        cause={`vault-refused:${session}:said`}
        at="pane"
        tone="news"
        label="Vault"
        onDismiss={() => setSaid(undefined)}
      >
        {said}
      </Notice>
    );
  const { vault, persona } = newest;
  const theirs = newest.tagged_for;
  const more = refused.length - 1;
  const behind =
    more > 0 ? ` ${more} more ${more === 1 ? "vault" : "vaults"} behind this one.` : "";

  /** The ask the registry lists for this refusal, whose words its answers are drawn in (#1700).
   *  The Notice's own stand only until the registry is first read. */
  const itsAsk = asks?.find((ask) => ask.answer.via === "vault" && ask.answer.vault === vault);
  const labelOf = (option: string, before: string) =>
    itsAsk?.options.find((one) => one.id === option)?.label ?? before;

  const press = (ask: () => Promise<Answer>, label?: string) => {
    if (busy) return;
    setBusy(true);
    setSaid(undefined);
    void ask()
      .then((done) => {
        if (done.status === "error") setSaid(done.error);
        else {
          if (done.data !== null)
            setAnswered({ persona, said: done.data.said, allowedList: done.data.allowed_list });
          if (label !== undefined && itsAsk !== undefined) onWay?.(label, itsAsk);
        }
        // Whatever the press answered, the Notice draws what the core holds now (qw385), and
        // so does the Inbox, which lists it too (#5160), and the Allowed list, since Keep
        // blocked takes back the chat's Run grants on the vault (#5617).
        read();
        asksMoved(plane);
        runGrantsMoved();
      })
      .catch((err: unknown) => setSaid(`purlis could not do that: ${String(err)}`))
      .finally(() => setBusy(false));
  };

  // Allow only where policy leaves it open; Keep blocked always.
  const keepSaid = labelOf("keep", "Keep blocked");
  const keep: NoticeAction = {
    label: keepSaid,
    onPress: () => press(() => commands.keepVaultBlocked(plane, session, vault, null), keepSaid),
  };
  const allowSaid = labelOf("allow", `Allow ${persona} to use this vault`);
  // Ask the vault's own persona, where the project defines it: the dialog, and nothing typed
  // for you (see above). Policy that forbids Allow does not forbid this; what it does forbid
  // of dispatch, the dialog's answer says.
  // Unless this chat has already asked that persona: then the way forward is its own request,
  // waiting on this pane, and the button goes there.
  const asked =
    newest.dispatch_to !== null && waiting.some((one) => one.target === newest.dispatch_to);
  const dispatchTo: NoticeAction[] =
    newest.dispatch_to === null
      ? []
      : asked
        ? [
            {
              label: "Show the request",
              onPress: () => {
                if ((!requestHere || !showTheRequest(session)) && onShowInbox) onShowInbox();
              },
            },
          ]
        : [
            {
              label: `Dispatch to ${newest.dispatch_to}…`,
              onPress: () => {
                if (newest.dispatch_to === null) return;
                askPersona(session, newest.dispatch_to, undefined, "notice");
                // The way forward is taken: the Notice is put away, as Keep blocked puts it
                // (qw385). The chat's next try at the vault raises it again.
                // Nothing was kept blocked, so the chat is told nothing (#1987): it hears how
                // the work went from that persona or the person.
                press(() => commands.putAwayRefusedVault(plane, session, vault));
              },
            },
          ];
  const fixes: readonly [NoticeAction, ...NoticeAction[]] =
    newest.locked === null
      ? [
          {
            label: allowSaid,
            onPress: () =>
              press(() => commands.allowRefusedVault(plane, session, vault), allowSaid),
            allows: true,
          },
          ...dispatchTo,
          keep,
        ]
      : dispatchTo.length > 0
        ? [dispatchTo[0], keep]
        : [keep];

  // What a press would do, on screen before it, and the way forward that is the chat's own.
  const dispatch = newest.dispatch_to;
  const under =
    newest.locked !== null && dispatch === null ? undefined : (
      <div className="block-allow" id={id}>
        {newest.locked === null && (
          <p>
            Allow lets every chat opened as {persona} use vault{" "}
            <code className="block-allow-target">{vault}</code> in this project on this machine.{" "}
            {That} does not restart. You can remove it in Settings › Sandbox › Network.
          </p>
        )}
        {dispatch !== null && !asked && (
          <p>
            {newest.locked === null ? "The other way" : "The way forward"} is to have {dispatch} do
            the work. Dispatch to {dispatch}… asks it from {that}, in your words. purlis also told{" "}
            {that} how to dispatch to {dispatch}.
          </p>
        )}
        {dispatch !== null && asked && (
          <p>
            {newest.locked === null ? "The other way" : "The way forward"} is to have {dispatch} do
            the work, and {self} has asked {dispatch} to. Nothing starts until you answer that
            request.
          </p>
        )}
      </div>
    );

  return (
    <Notice
      cause={`vault-refused:${session}:${vault}`}
      at="pane"
      tone="trouble"
      label="Vault"
      persona={persona}
      fixes={fixes}
      under={under}
    >
      {Self} runs as {persona}, and vault <code className="block-allow-target">{vault}</code> is{" "}
      {theirs === null ? "tagged for no persona" : `tagged for ${theirs}`}, so purlis did not open
      it.{newest.login != null && ` It's for the browser login ${newest.login}.`}
      {newest.locked !== null && ` ${newest.locked}`}
      {asked &&
        ` ${Self} has already asked ${newest.dispatch_to}: answer that ${requestHere ? "above" : "in the Inbox"}.`}
      {said !== undefined && ` ${said}`}
      {behind}
    </Notice>
  );
}

/**
 * **Show the request**: brings this chat's held dispatch, the Notice that asks about it on the
 * same pane, into view and puts the keyboard on it.
 *
 * On its line, never on one of its buttons: the focus moves on a press, and the next key must
 * not be able to answer the question.
 */
function showTheRequest(session: number): boolean {
  const request = document.querySelector<HTMLElement>(`[data-cause^="dispatch-grant:${session}:"]`);
  if (request === null) return false;
  request.scrollIntoView?.({ block: "nearest" });
  request.tabIndex = -1;
  request.focus();
  return true;
}
