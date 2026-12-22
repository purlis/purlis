// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat's terminal screen, on a phone** (#9763): as it stood when it was read, with the secrets
 * purlis handed out masked by the home, drawn by the window's read-only terminal. It takes no
 * input. Where one could not be masked, nothing of it arrives and it says so (`Reading`).
 */
import { useCallback } from "react";
import { ReadOnlyTerminal } from "../ReadOnlyTerminal";
import { DEFAULT_TEXT } from "../textDefaults";
import type { Home } from "./home";
import { PhonePage, type Back } from "./Page";
import { Reading } from "./Reading";

export function ScreenPage({
  chat,
  name,
  back,
  screen,
}: {
  chat: string;
  /** The chat's name. */
  name: string;
  back: Back;
  screen: Home["screen"];
}) {
  const read = useCallback(() => screen(chat), [screen, chat]);
  return (
    <PhonePage title="Screen" back={back}>
      <Reading read={read} what="screen">
        {({ text, cols, rows }) => (
          <ReadOnlyTerminal
            screen={text}
            label={`The screen of ${name}`}
            note="Read-only. The secrets purlis gave this chat are masked."
            cols={cols}
            rows={rows}
            fontSize={DEFAULT_TEXT.terminal}
          />
        )}
      </Reading>
    </PhonePage>
  );
}
