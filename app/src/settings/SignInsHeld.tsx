// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The pool sign-ins under way, held above the pages that show them** (#10005, spec #9987 story
 * 65). Settings' cover holds them, so moving around inside Settings (another level, another group,
 * a search, a file's text) ends no sign-in: its strip leaves the document with its page, runs on,
 * and is there again when the page is. Leaving Settings asks first, as unsaved work: Discard and
 * leave ends them on the runner; a strip that goes without that ends nothing, as the core follows
 * its login to the end (#10170). Drawn outside Settings, a pool's profiles hold their own
 * (`PoolProfiles.tsx`), which go with them.
 *
 * Each strip is drawn once, here, into an element of its own, which {@link SignInSlot} puts on
 * the page: so its login, its steps and its terminal are the same ones throughout.
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import type { PoolProfileRow, PoolProfiles } from "../bindings";
import { askProfiles } from "../pools";
import { keepUnsaved } from "../unsavedWork";
import { askProfileSignIn } from "./links";
import { PoolSignIn, approvesIn, type PoolSignInHandle, type SignInStanding } from "./PoolSignIn";

/** **One pool's sign-in under way**: one a pool. */
export type HeldSignIn = {
  row: PoolProfileRow;
  /** The plan it signs in to, for a harness that serves several. */
  plan?: string;
  /** The rows it was opened from: asked again meanwhile, they stay drawn. */
  rows: PoolProfiles;
  /** What its line says. */
  strip: SignInStanding;
  /** What its strip is drawn into. */
  drawnIn: HTMLElement;
};

type Held = {
  signIns: ReadonlyMap<string, HeldSignIn>;
  /** The profiles whose last sign-in on a pool failed, by pool. */
  failed: ReadonlyMap<string, ReadonlySet<string>>;
  open: (pool: string, row: PoolProfileRow, rows: PoolProfiles, plan?: string) => void;
};

const Holding = createContext<Held | undefined>(undefined);

/** The sign-ins held above here, or `undefined` where nothing holds any. */
export const useSignInsHeld = () => useContext(Holding);

/** **Holds the sign-ins of the pages in it**, whose window has `plane` in front. */
export function SignInsHeld({
  plane,
  children,
}: {
  plane: string | undefined;
  children: ReactNode;
}) {
  const [signIns, setSignIns] = useState<ReadonlyMap<string, HeldSignIn>>(new Map());
  const [failed, setFailed] = useState<ReadonlyMap<string, ReadonlySet<string>>>(new Map());
  const open = useCallback<Held["open"]>((pool, row, rows, plan) => {
    const drawnIn = document.createElement("div");
    setSignIns((was) => new Map(was).set(pool, { row, plan, rows, strip: "signing-in", drawnIn }));
  }, []);
  const letGo = useCallback((pool: string) => {
    setSignIns((was) => {
      const next = new Map(was);
      next.delete(pool);
      return next;
    });
  }, []);
  const stands = useCallback((pool: string, strip: SignInStanding) => {
    setSignIns((was) => {
      const one = was.get(pool);
      if (one === undefined || one.strip === strip) return was;
      return new Map(was).set(pool, { ...one, strip });
    });
  }, []);
  /** Its strip was closed: whether the try failed stays with the pool, for the profile's line. */
  const ended = (pool: string, one: HeldSignIn, signedIn: boolean) => {
    setFailed((was) => {
      const names = new Set(was.get(pool));
      if (one.strip === "failed") names.add(one.row.name);
      else names.delete(one.row.name);
      return new Map(was).set(pool, names);
    });
    letGo(pool);
    if (signedIn) void askProfiles(pool, plane);
  };
  const held = useMemo(() => ({ signIns, failed, open }), [signIns, failed, open]);
  return (
    <Holding.Provider value={held}>
      {children}
      {[...signIns].map(([pool, one]) => (
        <HeldStrip
          key={pool}
          pool={pool}
          one={one}
          plane={plane}
          onEnd={(signedIn) => ended(pool, one, signedIn)}
          letGo={letGo}
          stands={stands}
        />
      ))}
    </Holding.Provider>
  );
}

function HeldStrip({
  pool,
  one,
  plane,
  onEnd,
  letGo,
  stands,
}: {
  pool: string;
  one: HeldSignIn;
  plane: string | undefined;
  onEnd: (signedIn: boolean) => void;
  letGo: (pool: string) => void;
  stands: (pool: string, strip: SignInStanding) => void;
}) {
  const { row, plan, strip } = one;
  const onStanding = useCallback((now: SignInStanding) => stands(pool, now), [pool, stands]);
  const drawn = useRef<PoolSignInHandle>(null);
  /**
   * **A sign-in that runs is unsaved work** (#10005, spec #9987 story 65): leaving Settings, or
   * quitting, asks before it is ended, whichever page is shown. It is no project's, so a project's
   * close or move does not ask about it; nor is it saved, so the question offers no Save and
   * leave. Its Discard ends the login on the runner, as the strip's Cancel does, and lets the
   * strip go. The strip going any other way ends nothing: the core follows the login to its end
   * and saves what it signed in (#10170), so only the person's Discard cancels it.
   */
  const running = strip === "signing-in" || strip === "in-the-terminal";
  useEffect(() => {
    if (!running) return;
    const key = `pool-sign-in\u0000${pool}`;
    keepUnsaved(key, {
      key,
      plane: "",
      name: `the sign-in of ${row.name} on pool ${pool}`,
      kind: "pool-sign-in",
      handOver: () => null,
      discard: () => {
        drawn.current?.cancel();
        letGo(pool);
      },
      goesWithSettings: true,
    });
    return () => keepUnsaved(key, undefined);
  }, [running, row.name, pool, letGo]);
  const openInATerminal = () => {
    if (plane === undefined) return;
    onEnd(false);
    // The harness's browser flow in a terminal has no way back to the runner, so a login
    // approved in the browser runs its device flow there.
    askProfileSignIn(plane, row.name, plan, pool, approvesIn(row.kind, plan) || undefined);
  };
  return createPortal(
    <PoolSignIn
      ref={drawn}
      pool={pool}
      profile={row.name}
      kind={row.kind}
      harness={row.harness}
      provider={plan}
      onEnd={onEnd}
      onStanding={onStanding}
      onTerminal={plane === undefined ? undefined : openInATerminal}
    />,
    one.drawnIn,
  );
}

/** **Where a held sign-in's strip is on the page**: its element, while this is drawn. */
export function SignInSlot({ of }: { of: HeldSignIn }) {
  const here = useRef<HTMLDivElement>(null);
  const { drawnIn } = of;
  useLayoutEffect(() => {
    here.current?.append(drawnIn);
    return () => drawnIn.remove();
  }, [drawnIn]);
  return <div ref={here} />;
}
