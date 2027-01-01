// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat's terminal screen, on a phone** (#9763, #9918): followed while this tab is open, as
 * text the home masked, and drawn by the window's read-only terminal. It takes no input, and there
 * is none to send: the phone never types into a terminal. It is what the Screen tab of the chat's
 * page holds.
 *
 * - **Each screen takes the place of the one before it.** One the home could not mask is not
 *   shown, and nor is the one before it: the page says to open it on the computer, or to try
 *   again, since the home may have stopped following it.
 * - **A chat from before what the home knows of its secrets** is not tried again, as that says the
 *   same. The page says how the person lets phones be shown it, and the screen then comes by itself.
 * - **It is followed only while it is open here.** Leaving the tab ends it, and so does a link
 *   that went or the app leaving the front. It never starts again by itself: the person asks.
 * - **What scrolled off is read when it is asked for**, a page at a time, and stands above the
 *   screen as it was when it was read. A value the home learns afterwards was not masked in them,
 *   so they are cleared, and an answer still on its way then is not drawn.
 */
import { useEffect, useState } from "react";
import { ReadOnlyTerminal } from "../ReadOnlyTerminal";
import { DEFAULT_TEXT } from "../textDefaults";
import { Button } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import type { Home, ScreenSaid } from "./home";
import { FROM_BEFORE, NotShownYet } from "./Reading";

/** What the screen and the lines above it say of themselves. */
const NOTE = "Read-only. The secrets purlis gave this chat are masked.";

/** What is said where the earlier lines were, once they were cleared. */
const CLEARED = "purlis has a new secret to mask, so the earlier lines were cleared.";

/** `rows` as the terminal is written them: text alone, whatever a row holds. */
const written = (rows: readonly string[]) =>
  rows.map((row) => row.replace(/\p{Cc}/gu, " ")).join("\r\n");

/** The lines read above the screen, or why there are none more. */
interface Above {
  /** How many values the home had learned as they were asked for ({@link Screen.learned}). */
  learned: number;
  rows: readonly string[];
  /** What to read the ones before them by: none where there are no more. */
  earlier?: number;
  reading?: boolean;
  /** The last read of them came to nothing, and why. */
  failed?: string;
}

function EarlierLines({
  chat,
  name,
  columns,
  learned,
  history,
}: {
  chat: string;
  name: string;
  columns: number;
  learned: number;
  history: Home["history"];
}) {
  const [held, setHeld] = useState<Above>();
  // Lines asked for before the home learned a value are not drawn, whenever they come.
  const above = held?.learned === learned ? held : undefined;
  const cleared =
    held !== undefined && above === undefined && (held.rows.length > 0 || held.reading === true);
  const read = () => {
    const was: Above = above ?? { rows: [], learned };
    setHeld({ ...was, reading: true, failed: undefined });
    // A later read's lines stand, whichever answer comes last.
    const settle = (now: Above) =>
      setHeld((later) => (later !== undefined && later.learned > learned ? later : now));
    const failed = (why: string) => settle({ ...was, reading: false, failed: why });
    history(chat, was.earlier).then(
      (page) => {
        if (page.masked)
          settle({
            rows: [...page.shown.rows, ...was.rows],
            earlier: page.shown.earlier,
            learned,
          });
        else if (page.waits)
          failed("Those lines can't be shown yet. They may be shown in a moment. Try again.");
        else failed("Those lines can't be shown here. Open them on your computer.");
      },
      () => failed("Your computer didn't answer. Try again."),
    );
  };
  const reading = above?.reading === true;
  // The last page says nothing is before it. The button stays, so the keyboard stays on it.
  const none =
    above !== undefined && !reading && above.failed === undefined && above.earlier === undefined;
  return (
    <>
      <Button size="touch" onPress={read} pending={reading} unavailable={none}>
        Show earlier lines
      </Button>
      <p className="phone-said ui-text-secondary" role="status">
        {above?.failed ?? (none ? "Your phone can show no earlier lines." : cleared ? CLEARED : "")}
      </p>
      {above !== undefined && above.rows.length > 0 && (
        <ReadOnlyTerminal
          screen={written(above.rows)}
          label={`Earlier lines of ${name}`}
          note="These lines were read once. They don't follow the screen."
          cols={columns}
          rows={above.rows.length}
          fontSize={DEFAULT_TEXT.terminal}
        />
      )}
    </>
  );
}

export function ScreenView({
  chat,
  name,
  screen,
  history,
}: {
  chat: string;
  /** The chat's name. */
  name: string;
  screen: Home["screen"];
  history: Home["history"];
}) {
  const [asked, setAsked] = useState(0);
  const [heard, setHeard] = useState<{ asked: number; said: ScreenSaid }>();
  useEffect(() => {
    let left = false;
    const leave = screen(chat, (said) => {
      if (!left) setHeard({ asked, said });
    });
    return () => {
      left = true;
      leave();
    };
  }, [screen, chat, asked]);
  const said = heard?.asked === asked ? heard.said : undefined;
  return (
    <Said
      said={said}
      chat={chat}
      name={name}
      history={history}
      onAgain={() => setAsked((was) => was + 1)}
    />
  );
}

function Said({
  said,
  chat,
  name,
  history,
  onAgain,
}: {
  said?: ScreenSaid;
  chat: string;
  name: string;
  history: Home["history"];
  onAgain: () => void;
}) {
  switch (said?.is) {
    case undefined:
      return <EmptyState role="status" variant="panel" headline="Reading the screen" />;
    case "shown":
      return (
        <>
          <EarlierLines
            chat={chat}
            name={name}
            columns={said.columns}
            learned={said.learned ?? 0}
            history={history}
          />
          <ReadOnlyTerminal
            screen={written(said.rows)}
            label={`The screen of ${name}`}
            note={NOTE}
            cols={said.columns}
            rows={said.rows.length}
            cursor={said.cursor}
            fontSize={DEFAULT_TEXT.terminal}
          />
        </>
      );
    case "withheld":
      if (said.waits) return <NotShownYet what="screen" onAgain={onAgain} />;
      return (
        <EmptyState
          role="status"
          variant="panel"
          headline="This screen can't be shown here"
          body={said.fromBefore ? FROM_BEFORE : "Open it on your computer."}
          action={
            said.fromBefore ? undefined : (
              <Button size="touch" onPress={onAgain}>
                Try again
              </Button>
            )
          }
        />
      );
    case "too_large":
      return (
        <EmptyState
          role="status"
          variant="panel"
          headline="This screen is too large to show on a phone"
          body="Open it on your computer."
        />
      );
    case "gone":
      return (
        <EmptyState
          role="status"
          variant="panel"
          headline="This chat has ended or started again"
          body="The conversation shows it as it is now."
        />
      );
    case "ended":
      return (
        <EmptyState
          role="status"
          variant="panel"
          headline="This phone no longer follows the screen"
          body="It stops when your computer can't be reached, or when you leave the app."
          action={
            <Button size="touch" onPress={onAgain}>
              Follow it again
            </Button>
          }
        />
      );
  }
}
