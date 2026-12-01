// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { Terminal } from "@xterm/xterm";
import { useCallback, useRef, useState } from "react";
import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as Bench from "./bench";
import { dropPane, PlacingHere, STRIP, TAB, usePaneDrag } from "./paneDrag";
import type { DropContext } from "./paneDrop";
import { contentsOf, type Layout, noTabs, openTab, type Tabs } from "./tabs";

/**
 * **The bench's `move beside`: two shells in one tab, as a person puts them there** (run
 * 46358494406). L2's pane switch split the pane in front, but the benchmark's plane declares no
 * harness, so Split right asks for one (the picker, or the harness setup tab, FR-29c) and opens
 * no pane: the job waited ten minutes for one. Shells are opened a tab each, the way `next pane`
 * does it, and the one in front is then moved beside the other by placement mode (#4764), the
 * keyboard's drag: ⌘⇧M, a press on the other tab, and its pane's right-hand target.
 *
 * The placement below is the window's own (`usePaneDrag`), over a strip and panes drawn the way
 * `ChatStrip` and `LayoutPanes` mark them; jsdom lays nothing out, so each says its own box.
 */

let bench: typeof Bench;

beforeEach(async () => {
  vi.stubEnv("VITE_E2E", "1");
  vi.resetModules();
  bench = await import("./bench");
  bench.attach();
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const [left, top, width, height] = (this.getAttribute("data-box") ?? "0,0,0,0")
      .split(",")
      .map(Number);
    const box = { left, top, width, height, right: left + width, bottom: top + height };
    return { ...box, x: left, y: top, toJSON: () => ({}) } as DOMRect;
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
});

const ctx: DropContext = {
  filedIn: () => "ops",
  name: (content) => (content.kind === "session" ? `shell ${content.session}` : "the empty pane"),
};

/** A shell's pane: its frame as `LayoutPanes` marks it, and a terminal the bench is told of. */
function Shell({
  session,
  tab,
  pane,
  at,
}: {
  session: number;
  tab: number;
  pane: number;
  at: number;
}) {
  const told = useRef<Terminal | undefined>(undefined);
  const holder = useCallback(
    (element: HTMLDivElement | null) => {
      if (element === null) {
        if (told.current) bench.paneClosed(session, told.current);
        told.current = undefined;
        return;
      }
      const textarea = element.querySelector("textarea") as HTMLTextAreaElement;
      const terminal = {
        element,
        textarea,
        focus: () => textarea.focus(),
        onRender: () => ({ dispose: () => undefined }),
      } as unknown as Terminal;
      told.current = terminal;
      bench.paneOpened(session, terminal, "/p");
    },
    [session],
  );
  return (
    <div
      className="pane-frame pane-headed"
      {...dropPane(tab, pane)}
      data-box={`${at * 800},40,800,600`}
    >
      <div data-testid="pane" data-session={session}>
        <div ref={holder}>
          <textarea aria-label={`terminal ${session}`} />
        </div>
      </div>
    </div>
  );
}

/** Two tabs, a shell each, the second in front, as two `next pane`s leave them. */
function twoShells(): Tabs {
  return openTab(openTab(noTabs(), 1, "1", "shell"), 2, "2", "shell");
}

/** Two tabs: the first with shells 1 and 3 side by side, as one `move beside` leaves them, and
 *  the second, in front, with shell 2. */
function threeShells(): Tabs {
  const tabs = twoShells();
  const [first] = tabs.order;
  const one = tabs.byId[first];
  const pane = tabs.named.panes + 1;
  const layout: Layout = {
    kind: "split",
    direction: "row",
    children: [
      one.layout,
      { kind: "pane", pane, content: { kind: "session", session: 3, chat: "3" } },
    ],
  };
  return {
    ...tabs,
    byId: { ...tabs.byId, [first]: { ...one, layout } },
    named: { ...tabs.named, panes: pane },
  };
}

function Window({ heard, first = twoShells() }: { heard: (tabs: Tabs) => void; first?: Tabs }) {
  const [tabs, setTabs] = useState(first);
  const now = useRef(first);
  const change = useCallback(
    (how: (tabs: Tabs) => Tabs) => {
      const next = how(now.current);
      now.current = next;
      setTabs(next);
      heard(next);
      return next;
    },
    [heard],
  );
  const drag = usePaneDrag({
    tabs,
    change,
    ctx,
    onHoldTab: (id: number) => change((t) => ({ ...t, inFront: id })),
    onHoldOver: () => undefined,
    chatNameOf: (session: number) => String(session),
  });
  const front = tabs.inFront ?? tabs.order[0];
  return (
    <PlacingHere placing={drag.placing}>
      <div data-strip="Tabs" {...{ [STRIP]: "" }} data-box="0,0,1600,30">
        {tabs.order.map((id, at) => (
          <div key={id} {...{ [TAB]: String(id) }} data-box={`${at * 100},0,100,30`}>
            <span role="tab" tabIndex={0} aria-selected={id === tabs.inFront}>
              {`shells ${id}`}
            </span>
          </div>
        ))}
      </div>
      {contentsOf(tabs, front).map(({ pane, content }, at) =>
        content.kind === "session" ? (
          <Shell key={content.session} session={content.session} tab={front} pane={pane} at={at} />
        ) : null,
      )}
      {drag.layer}
    </PlacingHere>
  );
}

async function finished(plan: Bench.Plan, withinMs = 3_000) {
  const seam = window.charterBench as Bench.Bench;
  seam.begin(plan, withinMs);
  const until = performance.now() + withinMs + 500;
  while (performance.now() < until) {
    const state = seam.poll();
    if (!state.running) return state;
    await new Promise((next) => setTimeout(next, 20));
  }
  return seam.poll();
}

it("moves the shell in front beside the other tab's, so both are panes of that tab", async () => {
  let last: Tabs | undefined;
  render(<Window heard={(tabs) => (last = tabs)} />);
  const into = () => (last ?? noTabs()).order[0];

  const state = await finished({
    kind: "move beside",
    session: 2,
    tab: "shells 1",
    patienceMs: 1_000,
  });

  expect(state.trouble).toBeUndefined();
  expect(state.result).toMatchObject({ session: 2 });
  const tabs = last as Tabs;
  expect(tabs.inFront).toBe(into());
  expect(
    contentsOf(tabs, into()).map(({ content }) =>
      content.kind === "session" ? content.session : 0,
    ),
  ).toEqual([1, 2]);
  expect(document.querySelectorAll('[data-testid="pane"]')).toHaveLength(2);
});

it("puts the shell below the pane of the session it is asked to be beside, of several", async () => {
  let last: Tabs | undefined;
  render(<Window heard={(tabs) => (last = tabs)} first={threeShells()} />);

  const state = await finished({
    kind: "move beside",
    session: 2,
    tab: "shells 1",
    beside: 3,
    place: "bottom",
    patienceMs: 1_000,
  });

  expect(state.trouble).toBeUndefined();
  const tabs = last as Tabs;
  const into = tabs.byId[tabs.order[0]].layout;
  const sessionIn = (layout: Layout) =>
    layout.kind === "pane" && layout.content.kind === "session" ? layout.content.session : 0;
  // Shell 1 stays where it was; 3 and, under it, 2 share the right-hand side.
  expect(into.kind === "split" && into.direction).toBe("row");
  const right = into.kind === "split" ? into.children[1] : into;
  expect(right.kind === "split" && right.direction).toBe("column");
  expect(right.kind === "split" ? right.children.map(sessionIn) : []).toEqual([3, 2]);
});

it("says so when the session it is asked to be beside has no pane in that tab", async () => {
  render(<Window heard={() => undefined} />);

  const state = await finished({
    kind: "move beside",
    session: 2,
    tab: "shells 1",
    beside: 7,
    place: "bottom",
    patienceMs: 300,
  });

  expect(state.trouble).toMatch(/offered no place below session 7's pane for session 2/);
});

it("says so when no tab on the strip is called what it was asked for", async () => {
  render(<Window heard={() => undefined} />);

  const state = await finished({ kind: "move beside", session: 2, tab: "nowhere" });

  expect(state.trouble).toMatch(/no tab called nowhere/);
});
