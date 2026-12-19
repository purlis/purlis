// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **One chat on a phone** (#9763): what it reported, in its own words, and the ways to what its
 *  branch changed and to its screen; and, while it runs, a message to it and its stop (#9912,
 *  `ChatActs`). */
import { useCallback } from "react";
import { ChatText } from "../ChatText";
import { Button, ButtonRow } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { ChatActs } from "./ChatActs";
import type { Chat, Home, Unlock } from "./home";
import { PhonePage, type Back } from "./Page";
import { Reading } from "./Reading";
import { ago, whole } from "./said";

export function ChatPage({
  chat,
  name,
  project,
  now,
  back,
  report,
  act,
  unlock,
  reached,
  onChanges,
  onScreen,
}: {
  chat: Chat;
  name: string;
  /** Its project's name, where the home reports one. */
  project?: string;
  /** The home's clock, in seconds. */
  now: number;
  back: Back;
  report: Home["report"];
  act: Home["act"];
  unlock: Unlock;
  /** Whether the computer is reached now. */
  reached: boolean;
  onChanges: () => void;
  onScreen: () => void;
}) {
  const id = chat.chat;
  const read = useCallback(() => report(id), [report, id]);
  const state = chat.state === "running" ? "Running" : "Ended";
  return (
    <PhonePage title={name} back={back}>
      <p className="ui-text-secondary">{project === undefined ? state : `${state} · ${project}`}</p>
      <ButtonRow size="touch" role="group" aria-label="More of this chat">
        <Button onPress={onChanges}>See what changed</Button>
        <Button onPress={onScreen}>See its screen</Button>
      </ButtonRow>
      <ChatActs chat={chat} reached={reached} act={act} unlock={unlock} />
      <section aria-labelledby="phone-report">
        <h3 id="phone-report" className="ui-text-heading">
          Report
        </h3>
        <Reading read={read} what="report">
          {({ text, at }) => {
            if (text === undefined || text.trim() === "")
              return <EmptyState variant="panel" headline="This chat has reported nothing yet" />;
            const when = at === undefined ? undefined : ago(at, now);
            return (
              <>
                {when !== undefined && (
                  <p className="ui-text-meta">
                    {when === "now" ? "Reported just now" : `Reported ${when} ago`}
                  </p>
                )}
                <ChatText text={whole(text)} whole />
              </>
            );
          }}
        </Reading>
      </section>
    </PhonePage>
  );
}
