// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { ServerOff } from "lucide-react";

import { EmptyState } from "./ui/empty-state/EmptyState";

/** What the pane says of how the chat ended, in `HostLostNotice`'s words for it. */
export const RUNNER_GONE_BODY =
  "Its conversation was on that runner, which this machine no longer keeps. Start a new chat to go on.";

/**
 * **A chat a launch put back ended with its pool's runner, in its pane** (#8486, #8471): it has
 * no program, so there is no terminal to watch, and its pane says how it ended in the place its
 * terminal takes, as `RestoringPane` says a chat is coming back. Its ways out are the bands
 * above it: the ended band's Clear pane, and the window's own new chat. Nothing here offers
 * Resume, since nothing can resume it (`Unresumable`).
 */
export function RunnerGoneScreen({ name }: { name: string }) {
  return (
    <EmptyState
      mark={ServerOff}
      headline={`${name} ended with its pool's runner`}
      body={RUNNER_GONE_BODY}
      testid="runner-gone-screen"
    />
  );
}
