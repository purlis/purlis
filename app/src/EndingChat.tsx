// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useRef, useState } from "react";
import { ENDS_IT, type Offer } from "./actions";
import { Choice, SettingRow } from "./settings/components";
import type { WindowDraft } from "./bindings";
import { keepSays } from "./themeDrafts";
import { AlertDialog } from "./ui/dialog/Dialog";

/** The two answers about the chats at work below a closing chat. */
const KEEP = "keep";
const STOP = "stop";

/**
 * What charter asks before it ends a chat.
 *
 * **The operator asked for it in the same breath as the pane controls**: *"closing session
 * should ask confirmation"*. Until now the only guard was the words — `End chat 3 steward` on
 * the `×`, and a tooltip saying *"Ends the program it runs. There is no undo."* That was the
 * fix for charter-app#130, where a glyph reading "hide this tab" was ending live harnesses,
 * and it was the right fix for a *name*. It is not a guard against the press itself, and the
 * press is now one of several: a `×` on a tab, a `×` on a pane, and a row of the palette.
 *
 * **Every route through it, because there is one list of actions.** This is asked in
 * `PlaneView`'s `run`, which is what carries out a row from whichever surface pressed it — so
 * the palette's `End chat 3 steward` asks exactly as the tab's `×` does. A confirmation on one
 * surface and not another is the second answer this app's catalogue exists to not have.
 *
 * **The dialog family's `AlertDialog` and not its `Dialog`** (`ui/dialog/Dialog.tsx`), which is
 * not a style choice: an alert dialog is `role="alertdialog"`, it is announced as an interruption
 * rather than as a surface, and it starts on its safe answer, Cancel (#2980), unless told
 * another (`initialFocus`). The four dialogs in
 * `docs/ui-primitives.md` are questions the operator went looking for; this one arrives
 * *because of* something they did, which is the distinction the role exists for.
 *
 * The two house rules for a modal here are every dialog's, and the family keeps both without
 * being told:
 *
 * - **A click outside answers nothing.** React Aria's modal overlay is not dismissable
 *   (`isDismissable={false}`), for a dialog and an alert dialog alike.
 * - **Escape answers, with the non-destructive answer**: the family's Esc calls `onClose`, which
 *   is Cancel here (`onCancel`).
 *
 * And one that is this dialog's alone: **Cancel is first, and the focus starts on the answer the
 * operator ruled the default** (ADR 0064). Since Smart close there are three answers — Cancel,
 * Close, Smart close — and the focus goes to Smart close on a chat with turns behind it, to
 * Close on one that has had at most one turn (little to record), and to Cancel wherever
 * charter cannot say (`firstAnswer`). Before Smart close, Cancel was always focused; a stray
 * Return on a chat charter knows nothing about still cancels.
 *
 * **Tab reaches every answer, and wraps.** The dialog family moves Tab itself, from each stop to
 * the next and from the last round to the first (`useTabbing`, `tabOrder.ts`), so where it goes
 * is the dialog's and not the engine's. **The engine here is WebKit on both platforms charter
 * ships to, and WebKit leaves a `<button>` out of the tab sequence** unless "tab to all controls"
 * is on, **or the button's `tabindex` is written down**, which the button family does for every
 * button (#190; `HTMLFormControlElement::isKeyboardFocusable`).
 *
 * Until charter-app#186 this dialog was whole for a narrower reason: it had two tabbables and
 * the confirm was the second, so Cancel was the first edge of the focus scope it was drawn in
 * then and the confirm the last, and Shift+Tab from Cancel was that scope's own `focus()` call
 * rather than the engine's tab sequence. That was a property of the *number of buttons*, and the
 * third one Smart close added is why it had to stop being one. `App.test.tsx` and
 * `SmartClose.test.tsx` pin the order and the focus.
 *
 * **What the above is NOT is the reason a scenario cannot press these buttons**, and an earlier
 * version of this comment said it was. Measured in charter-app#176 with a keydown trace in the
 * real WebView: `Enter` on a focused `Cancel` arrives AT that button, unprevented, and does not
 * activate it — WebDriver key actions carry no implicit activation. That is the harness, not the
 * engine and not this dialog, and it is why the keyboard half of the claim is tested in
 * `App.test.tsx` and not in `palette.e2e.ts`. Two findings, one true of the product and one true
 * only of the test rig; keeping them apart is the whole point of writing them down.
 */
export function EndingChat({
  offer,
  smart,
  running = [],
  closing = [],
  waiting = 0,
  waitingIfStopped = waiting,
  ownTabs = 0,
  drafts = [],
  fromALink = false,
  shell = false,
  onEnd,
  onSmartClose,
  onCancel,
}: {
  /** The catalogue row waiting on an answer: a chat's End… (`chat.end:<n>`, #4753), the one
   *  row that ends a chat (#4756). Its title is what the dialog is about, so there is no second
   *  wording of what is being ended. */
  offer: Offer;
  /** Whether the chat is offered **Smart close** (ADR 0064), as the core answered — or none,
   *  when charter could not say, which offers Close only. */
  smart?: SmartAsk;
  /**
   * The chats at work below this chat, by name: its persona chats that have not reported, the
   * chats it handed work to that are mid-turn, and the same below those. With any, the dialog
   * asks once what becomes of them, and the answer rides whichever close is pressed.
   */
  running?: readonly string[];
  /** Its persona chats that have reported and close with it, by name. */
  closing?: readonly string[];
  /** How many tasks that wait on their requests end with it (#10654), and how many do where the
   *  chats at work below it are stopped too. */
  waiting?: number;
  waitingIfStopped?: number;
  /** How many tasks below the closing session have a tab of their own (#1489): the dialog
   *  says so, since those tabs go with the answer about the tasks. */
  ownTabs?: number;
  /** The chat's theme drafts, by theme folder (#2332): the dialog asks Keep or Revert, and
   *  neither close is offered until it is answered, so nothing is kept or dropped silently. */
  drafts?: readonly DraftClosing[];
  /** Whether a link asked for this close (#2761): the dialog says so, and closes nothing until
   *  it is answered here. */
  fromALink?: boolean;
  /** **A shell's End…** (#4761, ADR 0062 as amended 2026-11-02): it runs no harness, so it has
   *  no record to write and no chats it asked for, and the dialog asks only Cancel or End. */
  shell?: boolean;
  /** `stop` is the answer about the running persona chats: stop them, or keep them running.
   *  `keepDrafts` is the answer about its theme drafts, where it has any. Resolves to why the
   *  core refused, which is said here (#10931); once it ended, the caller takes the dialog away. */
  onEnd: (stop: boolean, keepDrafts?: boolean) => Promise<string | undefined> | undefined;
  onSmartClose: (stop: boolean, keepDrafts?: boolean) => void;
  onCancel: () => void;
}) {
  // Keep is where it starts: the answer that ends nothing more than was asked for.
  const [stop, setStop] = useState(false);
  const waitingEnds = stop ? waitingIfStopped : waiting;
  // No answer about the drafts until the person gives one.
  const [drafted, setDrafted] = useState<"" | typeof KEEP_DRAFTS | typeof REVERT_DRAFTS>("");
  const unanswered = drafts.length > 0 && drafted === "";
  const keepDrafts = drafts.length > 0 ? drafted === KEEP_DRAFTS : undefined;
  /** Whether the end pressed here is still out, and why the last one was refused. */
  const [ending, setEnding] = useState(false);
  const [refused, setRefused] = useState<string>();
  const end = () => {
    if (ending) return undefined;
    setEnding(true);
    setRefused(undefined);
    return Promise.resolve(keepDrafts === undefined ? onEnd(stop) : onEnd(stop, keepDrafts))
      .then(setRefused)
      .finally(() => setEnding(false));
  };
  // Not while the core is ending it: a refusal would land on a dialog nobody sees.
  const leave = () => {
    if (!ending) onCancel();
  };
  const said = refused !== undefined && (
    <p className="trouble" role="alert">
      {refused}
    </p>
  );
  const cancel = useRef<HTMLButtonElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const smartClose = useRef<HTMLButtonElement>(null);
  // A close a link asked for starts on Cancel: a Return the person meant for something else
  // never ends a chat they did not ask to close here.
  const first = fromALink ? "cancel" : firstAnswer(smart);
  if (shell)
    return (
      <AlertDialog
        onClose={leave}
        title={`${offer.title}?`}
        description={<p className="honest mid-turn">{ENDS_IT}</p>}
        alsoDescribedBy={[fromALink && FROM_A_LINK_ID]}
        initialFocus="cancel"
        cancel={{ ref: cancel, unavailable: ending }}
        main={{
          children: "End",
          variant: "danger",
          ref: close,
          onPress: end,
        }}
      >
        {fromALink && (
          <p className="honest" id={FROM_A_LINK_ID}>
            {FROM_A_LINK_SAYS}
          </p>
        )}
        {said}
      </AlertDialog>
    );
  return (
    <AlertDialog
      onClose={leave}
      title={`${offer.title}?`}
      // The catalogue's own sentence, not a second one written here. It is the same string the
      // `×`'s tooltip has carried since charter-app#130.
      description={
        <p className="honest mid-turn">
          {ENDS_IT} {smart?.available ? SMART_CLOSE_SAYS : null}
        </p>
      }
      // What else goes with it, which a screen reader says as the question opens (#11105).
      alsoDescribedBy={[
        fromALink && FROM_A_LINK_ID,
        ownTabs > 0 && "ending-own-tabs",
        closing.length > 0 && "ending-closes",
        waitingEnds > 0 && "ending-waiting",
      ]}
      // **The focus is put on the default answer** (`firstAnswer`): Smart close for a chat with
      // turns behind it, Close for one with at most one (the operator's ruling, ADR 0064), and
      // Cancel wherever charter cannot say — so a stray Return never ends a chat charter knows
      // nothing about.
      initialFocus={{ cancel, close, smart: smartClose }[first]}
      // Cancel first and Smart close last, at the edge where the main answer sits.
      cancel={{ ref: cancel, unavailable: ending }}
      alternative={{
        children: "Close",
        variant: "danger",
        ref: close,
        isDisabled: unanswered,
        tooltip: unanswered ? CHOOSE_DRAFTS : undefined,
        onPress: end,
      }}
      main={{
        children: "Smart close",
        ref: smartClose,
        isDisabled: !smart?.available || unanswered,
        tooltip: unanswered ? CHOOSE_DRAFTS : undefined,
        "aria-describedby": smart?.why ? "smart-close-why" : undefined,
        unavailable: ending,
        onPress: () => {
          // Return in the dialog's form reaches this past the button.
          if (ending) return;
          if (keepDrafts === undefined) onSmartClose(stop);
          else onSmartClose(stop, keepDrafts);
        },
        className: "smart-close",
      }}
    >
      {fromALink && (
        <p className="honest" id={FROM_A_LINK_ID}>
          {FROM_A_LINK_SAYS}
        </p>
      )}
      {smart?.why && (
        <p className="honest" id="smart-close-why">
          {smart.why}
        </p>
      )}
      {/* Its tasks in tabs of their own: no tab of theirs outlives the session's (#1489). */}
      {ownTabs > 0 && (
        <p className="honest" id="ending-own-tabs">
          {OWN_TABS_SAYS(ownTabs)}
        </p>
      )}
      {/* What else this close closes, said before it is answered. */}
      {closing.length > 0 && (
        <p className="honest" id="ending-closes">
          {CLOSING_SAYS(closing)}
        </p>
      )}
      {waitingEnds > 0 && (
        <p className="honest" id="ending-waiting">
          {WAITING_SAYS(waitingEnds)}
        </p>
      )}
      {/* **Asked once, here, with both answers** (`RUNNING_SAYS`): the chats this one asked for
          are not ended by its close unless the person says so. */}
      {running.length > 0 && (
        // The settings set's radio group (#630, DS-8), each answer saying what it does under
        // itself.
        <SettingRow
          label={RUNNING_SAYS(running)}
          grouped
          control={(ids) => (
            <Choice
              ids={ids}
              kind="radio"
              options={[
                { value: KEEP, label: "Keep them running", says: KEEP_SAYS },
                { value: STOP, label: "Stop them", says: STOP_SAYS },
              ]}
              value={stop ? STOP : KEEP}
              onValueChange={(to) => setStop(to === STOP)}
            />
          )}
        />
      )}
      {/* **Its theme drafts are asked about here** (#2332): Keep puts each in the folder it is a
          draft of, Revert deletes it. */}
      {drafts.length > 0 && (
        <SettingRow
          label={DRAFTS_SAY(drafts.map((one) => one.folder))}
          grouped
          control={(ids) => (
            <Choice
              ids={ids}
              kind="radio"
              options={[
                { value: KEEP_DRAFTS, label: "Keep", says: KEEP_DRAFTS_SAY(drafts) },
                { value: REVERT_DRAFTS, label: "Revert", says: REVERT_DRAFTS_SAYS },
              ]}
              value={drafted === "" ? undefined : drafted}
              onValueChange={(to) => setDrafted(to === KEEP_DRAFTS ? KEEP_DRAFTS : REVERT_DRAFTS)}
            />
          )}
        />
      )}
      {said}
    </AlertDialog>
  );
}

/** The id of what the dialog says of a close a link asked for. */
const FROM_A_LINK_ID = "ending-from-a-link";

/** What the dialog says of a close a link asked for (#2761). */
export const FROM_A_LINK_SAYS =
  "A link asked for this close. Nothing closes until you answer here.";

/**
 * **What the dialog says of the tasks whose tabs go with this close, in one line** (#1488,
 * #1489): the tasks among what is being closed, by name, and how many of the closing
 * session's tasks have a tab of their own. Neither is ended by a close.
 */
/** The two answers about a closing chat's theme drafts (#2332). */
const KEEP_DRAFTS = "keep-drafts";
const REVERT_DRAFTS = "revert-drafts";

export function DRAFTS_SAY(drafts: readonly string[]): string {
  return drafts.length === 1
    ? `This chat has a theme draft, ${drafts[0]}.`
    : `This chat has theme drafts: ${drafts.join(", ")}.`;
}

/** A closing chat's theme draft, as the close question says what Keep does with it. */
export type DraftClosing = Pick<
  WindowDraft,
  "folder" | "kept_to" | "workspace" | "replaces" | "changed"
>;

/** What Keep does with each draft: where it puts it, and what it replaces there; then the one
 *  question who draws it. */
export function KEEP_DRAFTS_SAY(drafts: readonly DraftClosing[]): string {
  const each = drafts.map((one) =>
    drafts.length === 1 ? keepSays(one) : `${one.folder}: ${keepSays(one)}`,
  );
  return `${each.join(" ")} Then you are asked who draws it.`;
}

export const REVERT_DRAFTS_SAYS = "Each is deleted, and the theme as it was kept is drawn.";

export const CHOOSE_DRAFTS = "Choose Keep or Revert for the theme drafts first.";

/**
 * What a close says of the closing session's tasks that have a tab of their own (#1489,
 * V100-39): how many, and that their tabs go either way. A task kept running is in the Chats
 * list; one that is stopped ends.
 */
export function OWN_TABS_SAYS(count: number): string {
  const tasks =
    count === 1
      ? "1 of its tasks has a tab of its own"
      : `${count} of its tasks have tabs of their own`;
  const those = count === 1 ? "That tab closes" : "Those tabs close";
  const kept = count === 1 ? "a task that goes on working stays" : "tasks that go on working stay";
  return `${tasks}. ${those} with this one: ${kept} in the Chats list.`;
}

/** What the dialog asks about the chats at work below a closing chat. */
export function RUNNING_SAYS(running: readonly string[]): string {
  const count = running.length === 1 ? "1 chat" : `${running.length} chats`;
  return `${count} it started ${running.length === 1 ? "is" : "are"} still at work: ${running.join(", ")}.`;
}

/** What keeping them does, said under the choice. */
export const KEEP_SAYS =
  "They go on working. A task's report goes to this chat's workspace, where the next chat to start reads it.";

/** What stopping them does, said under the choice. */
export const STOP_SAYS =
  "They are stopped now, and so are the chats they started: each gets one short turn to write what it did, then ends. There is no undo.";

/** What the dialog says of the reported tasks that close with a closing chat. */
export function CLOSING_SAYS(closing: readonly string[]): string {
  const count =
    closing.length === 1 ? "1 reported task closes" : `${closing.length} reported tasks close`;
  return `${count} with it, each once its session record is written: ${closing.join(", ")}.`;
}

/** What a close says of the tasks waiting on their requests that end with it (#10654). */
export function WAITING_SAYS(waiting: number): string {
  return waiting === 1
    ? "1 task waiting on its request closes."
    : `${waiting} tasks waiting on their requests close.`;
}

/** What **Smart close** does, said beside Close's cost when it is offered. */
export const SMART_CLOSE_SAYS =
  "Smart close first asks the chat to write its session record, and closes it once the record is saved.";

/** Whether a chat is offered Smart close, as the dialog draws it: the core's answer
 *  (`smart_close_offer`), or the window's own reason where the close is about more than one chat. */
export type SmartAsk = {
  available: boolean;
  why: string | null;
  /** Close is the default: the chat has had at most one turn. */
  close_first: boolean;
};

/** The answer the dialog's focus starts on (ADR 0064). */
export function firstAnswer(smart: SmartAsk | undefined): "smart" | "close" | "cancel" {
  if (smart === undefined) return "cancel";
  if (smart.close_first) return "close";
  return smart.available ? "smart" : "cancel";
}
