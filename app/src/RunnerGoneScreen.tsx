// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { ServerOff } from "lucide-react";

import type { PlaneId } from "./bindings";
import { READS, useRead } from "./reads";
import { EmptyState } from "./ui/empty-state/EmptyState";

/** What the pane says of how the chat ended, in `HostLostNotice`'s words for it. */
export const RUNNER_GONE_BODY =
  "Its conversation was on that runner, which this machine no longer keeps. Start a new chat to go on.";

/**
 * What the pane says of a chat whose runner purlis left behind on another Docker engine (#8509),
 * in `HostLostNotice`'s words for it (#8473): where its conversation still is, naming that
 * runner's home volume once the core has said it, and what removing that volume does.
 */
export function leftBehindBody(home: string | null): string {
  const where =
    home === null
      ? "Its conversation is still in that runner's home"
      : `Its conversation is still in that runner's home, the volume ${home},`;
  return `${where} on another Docker engine, which purlis no longer reaches. Removing that volume deletes the conversation; \`purlis pool left-behind\` lists it. Start a new chat to go on.`;
}

/**
 * **A chat a launch put back ended with its pool's runner, in its pane** (#8486, #8471): it has
 * no program, so there is no terminal to watch, and its pane says how it ended in the place its
 * terminal takes, as `RestoringPane` says a chat is coming back. Its ways out are the bands
 * above it: the ended band's Clear pane, and the window's own new chat. Nothing here offers
 * Resume, since nothing can resume it (`Unresumable`).
 *
 * `leftBehindIn` is given for one whose runner purlis left behind on another Docker engine
 * (#8509): its conversation is not gone but there, in that runner's home volume (`null` until
 * the core has named it), and the pane says so instead.
 */
export function RunnerGoneScreen({
  name,
  leftBehindIn,
}: {
  name: string;
  leftBehindIn?: string | null;
}) {
  const left = leftBehindIn !== undefined;
  return (
    <EmptyState
      mark={ServerOff}
      headline={left ? `${name}'s runner was left behind` : `${name} ended with its pool's runner`}
      body={left ? leftBehindBody(leftBehindIn) : RUNNER_GONE_BODY}
      testid="runner-gone-screen"
    />
  );
}

/**
 * **A chat a launch put back with its runner left behind, in its pane** (#8509): the
 * {@link RunnerGoneScreen} saying so, naming the home volume the core says, through the same read
 * its pane's `HostLostNotice` names it from, so the two never disagree.
 */
export function RunnerLeftBehindScreen({
  plane,
  session,
  name,
}: {
  plane: PlaneId;
  session: number;
  name: string;
}) {
  const lost = useRead(READS.chatLostWithTheHost(plane, session));
  return <RunnerGoneScreen name={name} leftBehindIn={lost?.left_behind_in ?? null} />;
}
