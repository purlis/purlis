// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's first screen** (#9910): the inbox, empty until the phone is paired with a home.
 * Pairing is #9911 and the live link #9912; the screens that fill it are #9763's.
 */
import { EmptyState } from "../../app/src/ui/empty-state/EmptyState";
import type { Hello } from "./bridge";

/**
 * A line with a value in it is written as one string: WebKit on iOS gives each text node an
 * element of its own, so `Client protocol {version}` would be told in two pieces.
 */
export function Inbox({ hello }: { hello?: Hello }) {
  return (
    <main className="phone">
      <header className="phone-head">
        <h1>Inbox</h1>
      </header>
      <div className="phone-scroll" data-testid="scroll">
        <EmptyState
          headline="No computer is paired with this phone"
          body="Once one is, what waits on you there shows here."
        />
      </div>
      <footer className="phone-foot">
        {hello !== undefined && (
          <p className="phone-facts">{`Client protocol ${hello.protocol}`}</p>
        )}
      </footer>
    </main>
  );
}
