// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's first screen** (#9910): pairing it with a computer (#9911) until it is paired,
 * then what that computer shows, live (#9912, `Live`). This phone's pairing, and removing it, is
 * a screen away.
 */
import { useEffect, useRef, useState } from "react";
import { Button } from "../../app/src/ui/button/Button";
import type { Hello, Link, Pairing } from "./bridge";
import { Live } from "./Live";
import { PairWithComputer } from "./PairWithComputer";

/**
 * A line with a value in it is written as one string: WebKit on iOS gives each text node an
 * element of its own, so `Client protocol {version}` would be told in two pieces.
 */
export function Inbox({ hello, pairing, link }: { hello?: Hello; pairing: Pairing; link: Link }) {
  const [paired, setPaired] = useState<boolean>();
  const [onPairing, setOnPairing] = useState(false);
  const gone = useRef(false);

  useEffect(() => {
    gone.current = false;
    pairing.paired().then(
      (homes) => !gone.current && setPaired(homes.length > 0),
      // Outside the app nothing answers: there is nothing to link to.
      () => !gone.current && setPaired(false),
    );
    return () => {
      gone.current = true;
    };
  }, [pairing]);

  // A pairing kept aside, that introduced itself and heard nothing back, becomes the pairing
  // once the live link reaches the computer with it: the inbox shows it then.
  useEffect(() => {
    if (paired !== false) return;
    let stopped = false;
    const watch = async () => {
      let after = -1;
      while (!stopped) {
        const said = await link.follow(after);
        if (stopped) return;
        after = said.version;
        if (!said.reached) continue;
        const homes = await pairing.paired();
        if (!stopped && homes.length > 0) return setPaired(true);
      }
    };
    // Outside the app nothing answers, and nothing is followed.
    watch().catch(() => undefined);
    return () => {
      stopped = true;
    };
  }, [paired, link, pairing]);

  if (paired === undefined) return null;
  if (paired && !onPairing) return <Live link={link} onPairing={() => setOnPairing(true)} />;
  return (
    <main className="phone-shell">
      <header className="phone-shell-head">
        <h1>{paired ? "This phone's pairing" : "Inbox"}</h1>
      </header>
      <div className="phone-shell-scroll" data-testid="scroll">
        <PairWithComputer
          native={pairing}
          onPaired={() => {
            setPaired(true);
            setOnPairing(false);
          }}
          onUnpaired={() => setPaired(false)}
        />
      </div>
      <footer className="phone-shell-foot">
        {paired && (
          <Button size="touch" onPress={() => setOnPairing(false)}>
            Back to Inbox
          </Button>
        )}
        {hello !== undefined && (
          <p className="phone-facts">{`Client protocol ${hello.protocol}`}</p>
        )}
      </footer>
    </main>
  );
}
