// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **One screen of the phone layout** (#9763): its Back, its heading and what it holds. The
 * heading takes the keyboard as the screen opens, so a reader starts at its top. Back is drawn
 * at phone width, and on a screen opened from another one at every width (`phone.css`).
 */
import { useEffect, useId, useRef, type ReactNode } from "react";
import { ArrowLeft } from "lucide-react";
import { Button } from "../ui/button/Button";

export interface Back {
  /** Where it goes: "Inbox", or a chat's name. */
  to: string;
  go: () => void;
  /** It goes to the Inbox, which stands beside this screen where there is room for both. */
  toInbox?: boolean;
}

export function PhonePage({
  title,
  back,
  children,
}: {
  title: string;
  back: Back;
  children: ReactNode;
}) {
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <section className="phone-page" aria-labelledby={id}>
      <header className="phone-head">
        <Button
          size="touch"
          variant="ghost"
          className={back.toInbox === true ? "phone-back to-inbox" : "phone-back"}
          icon={<ArrowLeft aria-hidden size={16} />}
          aria-label={`Back to ${back.to}`}
          onPress={back.go}
        >
          Back
        </Button>
        <h2 id={id} ref={heading} tabIndex={-1} className="ui-text-title">
          {title}
        </h2>
      </header>
      <div className="phone-scroll">{children}</div>
    </section>
  );
}
