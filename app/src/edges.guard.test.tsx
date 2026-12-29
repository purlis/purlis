// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { LayoutPanes, TabPanes } from "./LayoutPanes";
import { RegionFrame } from "./RegionFrame";
import { DEFAULT_ARRANGEMENT, VIEWS, type ViewId } from "./regions";
import { type Content, type Layout } from "./tabs";

/**
 * **No pane and no view is drawn outside an edge** (#10944, `PartEdge.tsx`).
 *
 * Two halves: every kind of pane and every side view there is throws here and is held, from a
 * list the compiler keeps whole; and the source is read, so a second place that draws one, past
 * the edges, fails.
 */

beforeEach(() => {
  // React says each error it caught on the console too: expected here, and only noise.
  vi.spyOn(console, "error").mockImplementation(() => {});
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const fails = (): never => {
  throw new Error("it failed");
};
const FAILED = "purlis could not draw this pane: it failed.";

type Props = Parameters<typeof LayoutPanes>[0];

/** Each kind of pane, and the prop it alone reads, which fails. A new kind does not compile
 *  until it is here. */
const KINDS: Record<Content["kind"], { content: Content; broken: Partial<Props> }> = {
  session: {
    content: { kind: "session", session: 7, chat: "steward 7" },
    broken: { heads: fails },
  },
  view: {
    content: { kind: "view", view: { from: null, view: "vault", key: "ops" }, workspace: "ops" },
    broken: { split: { of: fails, moved: vi.fn() } },
  },
  empty: { content: { kind: "empty", workspace: "broken" }, broken: {} },
};

/** The pane beside it: empty, and whole. */
const BESIDE: Layout = { kind: "pane", pane: 2, content: { kind: "empty", workspace: "ops" } };

function propsFor(layout: Layout, more: Partial<Props> = {}): Props {
  const read = {
    plane: "/home/op/project",
    layout,
    tab: 1,
    focused: 2,
    crumbs: {},
    placed: {},
    endedTasks: {},
    endedChats: new Map(),
    unread: new Set(),
    finished: {},
    others: {},
    asked: {},
    onFocus: vi.fn(),
    offerFor: () => undefined,
    closeOf: () => undefined,
    onPaneDoes: vi.fn(),
    runningIn: (workspace: string) => (workspace === "broken" ? fails() : 0),
    memory: {},
    split: { of: () => undefined, moved: vi.fn() },
    ...more,
  };
  return read as unknown as Props;
}

const beside = (content: Content): Layout => ({
  kind: "split",
  direction: "row",
  share: 500,
  children: [{ kind: "pane", pane: 1, content }, BESIDE],
});

describe("every kind of pane", () => {
  it.each(Object.entries(KINDS))(
    "%s, failing in a split, takes its own pane and leaves the one beside it",
    (_, { content, broken }) => {
      render(<LayoutPanes {...propsFor(beside(content), broken)} />);

      expect(screen.getByText((said) => said.startsWith(FAILED))).toBeInTheDocument();
      expect(screen.getByText("Nothing in this pane yet")).toBeInTheDocument();
    },
  );

  it("closes from what it says as it would have from its head", () => {
    const close = { id: "pane.close", title: "Close pane", available: true };
    const onPaneDoes = vi.fn();
    render(
      <LayoutPanes
        {...propsFor(beside(KINDS.empty.content), {
          onPaneDoes,
          closeOf: (pane: number) => (pane === 1 ? close : undefined) as never,
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Close pane" }));

    expect(onPaneDoes).toHaveBeenCalledWith(1, close);
  });

  it("offers no close where the pane is its tab's only one, whose × is the tab's", () => {
    const close = { id: "pane.close", title: "Close pane", available: true };
    render(
      <LayoutPanes
        {...propsFor(
          { kind: "pane", pane: 1, content: KINDS.empty.content },
          { alone: true, closeOf: () => close as never },
        )}
      />,
    );

    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close pane" })).toBeNull();
  });

  it("is drawn as ever when another tab's pane takes a fallen one's place", () => {
    const one = (content: Content, tab: number) => (
      <TabPanes {...propsFor({ kind: "pane", pane: 1, content }, { tab })} />
    );
    const { rerender } = render(one(KINDS.empty.content, 1));
    expect(screen.getByText(FAILED)).toBeInTheDocument();
    rerender(one({ kind: "empty", workspace: "ops" }, 2));

    expect(screen.getByText("Nothing in this pane yet")).toBeInTheDocument();
  });
});

describe("every side view", () => {
  const Broken = () => fails();
  it.each(Object.keys(VIEWS) as ViewId[])("%s, failing, leaves the panes and the bar", (view) => {
    render(
      <RegionFrame
        arrangement={DEFAULT_ARRANGEMENT}
        content={{}}
        views={{ [view]: <Broken /> }}
        previews={["skills"]}
        centre={<div>the panes</div>}
        onResized={vi.fn()}
      />,
    );

    expect(screen.getByText("the panes")).toBeInTheDocument();
    expect(screen.getAllByRole("tab").length).toBeGreaterThan(0);
    expect(screen.getByText("purlis could not draw this view: it failed.")).toBeInTheDocument();
  });
});

/** Every source file of the window, but its tests and stories. */
const SOURCE = readdirSync(__dirname, { recursive: true, encoding: "utf8" })
  .filter((file) => file.endsWith(".tsx") && !/\.(test|stories|testkit)\.tsx$/.test(file))
  .map((file) => ({
    file: relative(__dirname, join(__dirname, file)).split(sep).join("/"),
    text: readFileSync(join(__dirname, file), "utf8"),
  }));

/** How often `what` is written, by file. */
const written = (what: RegExp) =>
  Object.fromEntries(
    SOURCE.map(({ file, text }) => [file, text.match(what)?.length ?? 0] as const).filter(
      ([, count]) => count > 0,
    ),
  );

describe("the source", () => {
  it("draws what a pane holds only from the function its edge is around", () => {
    expect(written(/<(ViewPane|SessionPane|EmptyPane)\b/g)).toEqual({ "LayoutPanes.tsx": 3 });
    // Once for a split, which is no pane, and once inside the pane's edge.
    expect(written(/<PanesDrawn\b/g)).toEqual({ "LayoutPanes.tsx": 2 });
  });

  it("draws a tab's panes only inside the tab's edge", () => {
    // The tab's own, and each side of a split.
    expect(written(/<LayoutPanes\b/g)).toEqual({ "LayoutPanes.tsx": 2 });
    expect(written(/<TabPanes\b/g)).toEqual({ "PlaneView.tsx": 1 });
  });

  it("draws a side view only from the frame, inside its edge", () => {
    expect(written(/views\?\.\[view\]/g)).toEqual({ "RegionFrame.tsx": 1 });
    expect(written(/<ViewHost\b/g)).toEqual({ "RegionFrame.tsx": 1 });
  });

  it("asks a project's dialogs only through the part that gives each an edge", () => {
    expect(written(/<OnlyInFront\b/g)).toEqual({ "PartEdge.tsx": 1 });
  });

  it("starts the window under its last page, and nothing else starts one", () => {
    // The theme specimen's hidden page is no window of the person's.
    expect(written(/\bcreateRoot\(/g)).toEqual({ "main.tsx": 1, "specimen/main.tsx": 1 });
    expect(SOURCE.find(({ file }) => file === "main.tsx")?.text).toMatch(
      /<LastPage>\s*<App \/>\s*<\/LastPage>/,
    );
  });
});
