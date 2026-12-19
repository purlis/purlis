// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's first screen** (#9910): the inbox, empty until the phone is paired with a home,
 * and pairing it (#9911). The live link is #9912; the screens that fill it are #9763's.
 */
import type { Hello, Pairing } from "./bridge";
import { PairWithComputer } from "./PairWithComputer";

/**
 * A line with a value in it is written as one string: WebKit on iOS gives each text node an
 * element of its own, so `Client protocol {version}` would be told in two pieces.
 */
export function Inbox({ hello, pairing }: { hello?: Hello; pairing: Pairing }) {
  return (
    <main className="phone">
      <header className="phone-head">
        <h1>Inbox</h1>
      </header>
      <div className="phone-scroll" data-testid="scroll">
        <PairWithComputer native={pairing} />
      </div>
      <footer className="phone-foot">
        {hello !== undefined && (
          <p className="phone-facts">{`Client protocol ${hello.protocol}`}</p>
        )}
      </footer>
    </main>
  );
}
