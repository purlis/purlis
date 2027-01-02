// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's first screen** (#9910): pairing it with a computer (#9911) until it is paired,
 * then what that computer shows, live (#9912, `Live`). Settings (#10101) and Add a computer are
 * screens of it. It holds the pairings, so a removal's outcome is still read once the computer
 * it was read from is gone, and says it aloud over whichever screen comes next (`Announced`).
 */
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Announced } from "../../app/src/phone/Announced";
import type { Look } from "../../app/src/phone/look";
import { PhonePage } from "../../app/src/phone/Page";
import { removalSaid } from "../../app/src/phone/Settings";
import { usePhoneUsageData } from "../../app/src/phone/usageData";
import { DeletedIdsOffer, UsageDataPage } from "../../app/src/phone/UsageDataPage";
import { Button } from "../../app/src/ui/button/Button";
import { GettingStuck } from "../../app/src/ui/gettingStuck";
import type { Hello, Link, PairedHome, Pairing, Removed, UsageData } from "./bridge";
import { Live } from "./Live";
import { PairWithComputer } from "./PairWithComputer";

/**
 * A line with a value in it is written as one string: WebKit on iOS gives each text node an
 * element of its own, so `Client protocol {version}` would be told in two pieces.
 */
export function Inbox({
  hello,
  pairing,
  link,
  usageData,
  look,
  onLook,
}: {
  hello?: Hello;
  pairing: Pairing;
  link: Link;
  /** This phone's own Usage data: no computer has a part in it. */
  usageData: UsageData;
  look: Look;
  onLook: (look: Look) => void;
}) {
  const [homes, setHomes] = useState<PairedHome[]>();
  const [at, setAt] = useState<"tabs" | "settings" | "adding" | "again" | "usage">("tabs");
  const [removing, setRemoving] = useState<string>();
  // What the last removal came to, until the person goes on from it.
  const [said, setSaid] = useState<string>();
  const [underWay, setUnderWay] = useState(false);
  // Whether the pairing that Add a computer or Pair again is for has been made.
  const [isPaired, setIsPaired] = useState(false);
  const usage = usePhoneUsageData(usageData);
  const shell = useRef<HTMLElement>(null);
  const gone = useRef(false);

  const readHomes = useCallback(
    () =>
      pairing.paired().then(
        (now) => {
          if (!gone.current) setHomes(now);
        },
        // Outside the app nothing answers: there is nothing to link to.
        () => {
          if (!gone.current) setHomes((was) => was ?? []);
        },
      ),
    [pairing],
  );

  useEffect(() => {
    gone.current = false;
    void readHomes();
    return () => {
      gone.current = true;
    };
  }, [readHomes]);

  // A pairing kept aside, that introduced itself and heard nothing back, becomes the pairing
  // once the live link reaches the computer with it: the inbox shows it then.
  const paired = homes === undefined ? undefined : homes.length > 0;
  useEffect(() => {
    if (paired !== false) return;
    let stopped = false;
    const watch = async () => {
      let after = -1;
      while (!stopped) {
        const now = await link.follow(after);
        if (stopped) return;
        after = now.version;
        if (!now.reached) continue;
        const found = await pairing.paired();
        if (!stopped && found.length > 0) return setHomes(found);
      }
    };
    // Outside the app nothing answers, and nothing is followed.
    watch().catch(() => undefined);
    return () => {
      stopped = true;
    };
  }, [paired, link, pairing]);

  const onUnderWay = useCallback((now: boolean) => {
    setUnderWay(now);
    // The person has gone on from what the last removal came to.
    if (now) setSaid(undefined);
  }, []);

  const go = (to: typeof at) => {
    setSaid(undefined);
    setIsPaired(false);
    setAt(to);
  };

  const remove = async (home: PairedHome, name: string) => {
    if (removing !== undefined) return;
    setRemoving(home.home);
    // The tabs go with the computer they show: Settings stays by itself, and says what came of it.
    go("settings");
    const removal = await pairing.unpair(home.home).catch((): Removed => "failed");
    if (gone.current) return;
    // Said first: with the last pairing gone, the screen that comes next says it.
    setSaid(removalSaid(removal, name));
    await readHomes();
    if (!gone.current) setRemoving(undefined);
  };

  const over = (screen: ReactNode) => (
    <Announced said={said}>
      {screen}
      <DeletedIdsOffer usage={usage} />
    </Announced>
  );
  if (homes === undefined) return over(null);
  const isPairedNow = homes.length > 0;
  // With no computer paired too: what this phone sent is the person's to see and delete then as well.
  if (at === "usage")
    return over(
      <div className="phone-live">
        <main className="phone">
          <UsageDataPage
            usage={usage}
            back={{
              to: isPairedNow ? "Settings" : "Inbox",
              go: () => go(isPairedNow ? "settings" : "tabs"),
            }}
          />
        </main>
      </div>,
    );
  if (homes.length > 0 && at !== "adding" && at !== "again")
    return over(
      <Live
        link={link}
        homes={homes}
        inSettings={at === "settings"}
        onSettings={(open) => go(open ? "settings" : "tabs")}
        removing={removing}
        said={said}
        onRemove={(home, name) => void remove(home, name)}
        // Read again first: a computer may have said its name since.
        onAdd={() => void readHomes().then(() => go("adding"))}
        onPairAgain={() => void readHomes().then(() => go("again"))}
        look={look}
        onLook={onLook}
        hello={hello}
        usage={usage}
        onUsageData={() => go("usage")}
        onLookedAtChanges={usageData.lookedAtChanges}
      />,
    );
  if (homes.length > 0)
    return over(
      <div className="phone-live">
        <main className="phone">
          <PhonePage
            title={at === "again" ? "Pair again" : "Add a computer"}
            screen="pair_phone"
            done={isPaired}
            back={{
              to: "Settings",
              go: () => {
                // The pairing under way, if any, ends with the screen it was on.
                void pairing.cancel();
                go("settings");
              },
            }}
          >
            <PairWithComputer
              native={pairing}
              beside={homes}
              isAgain={at === "again"}
              onPaired={() => {
                setIsPaired(true);
                void readHomes();
              }}
              // Paired again, the phone goes on with the computer it showed.
              onDone={() => go(at === "again" ? "tabs" : "settings")}
            />
          </PhonePage>
        </main>
      </div>,
    );
  return over(
    <main ref={shell} className="phone-shell">
      <GettingStuck screen="pair_phone" root={shell} />
      <header className="phone-shell-head">
        <h1>{underWay ? "Pair a computer" : "Inbox"}</h1>
      </header>
      <div className="phone-shell-scroll" data-testid="scroll">
        <PairWithComputer
          native={pairing}
          said={said}
          onUnderWay={onUnderWay}
          onPaired={() => {
            go("tabs");
            void readHomes();
          }}
        />
      </div>
      <footer className="phone-shell-foot">
        {!underWay && usage.standing !== undefined && usage.standing.answer !== null && (
          <Button size="touch" variant="ghost" onPress={() => go("usage")}>
            Usage data
          </Button>
        )}
        {hello !== undefined && !underWay && (
          <p className="phone-facts">{`Client protocol ${hello.protocol}`}</p>
        )}
      </footer>
    </main>,
  );
}
