// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { useEffect } from "react";
import ts from "typescript";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { LayoutPanes } from "./LayoutPanes";
import { RegionFrame } from "./RegionFrame";
import { DEFAULT_ARRANGEMENT, VIEWS, type ViewId } from "./regions";
import { type Content, type Layout } from "./tabs";

/**
 * **No pane and no view is drawn outside an edge** (#10944, `DrawingBoundary.tsx`).
 *
 * Two halves: every kind of pane and every side view there is throws here and is held, from a
 * list the compiler keeps whole; and the source is read, so a second place that draws one, past
 * the edges, fails.
 */

/** Whether a view's pane throws in its clean-up. */
const going = vi.hoisted(() => ({ throws: false }));
vi.mock("./Views", async (original) => ({
  ...(await original<typeof import("./Views")>()),
  ViewPane: () => {
    useEffect(
      () => () => {
        if (going.throws) throw new Error("it failed as it went");
      },
      [],
    );
    return <p>a view</p>;
  },
}));

beforeEach(() => {
  // React says each error it caught on the console too: expected here, and only noise.
  vi.spyOn(console, "error").mockImplementation(() => {});
});

afterEach(() => {
  going.throws = false;
  cleanup();
  vi.restoreAllMocks();
});

const fails = (): never => {
  throw new Error("it failed");
};
const FAILED = "This pane hit an error";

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

      expect(screen.getByText(FAILED)).toBeInTheDocument();
      expect(screen.getByText("Nothing in this pane yet")).toBeInTheDocument();
    },
  );

  it("that fails as it is closed leaves the pane beside it, the first time and the third", () => {
    going.throws = true;
    const split = <LayoutPanes {...propsFor(beside(KINDS.view.content))} />;
    const { rerender } = render(split);
    for (let time = 1; time <= 3; time += 1) {
      rerender(<LayoutPanes {...propsFor(BESIDE)} />);
      expect(screen.getByText("Nothing in this pane yet"), `time ${time}`).toBeInTheDocument();
      expect(screen.queryByText(/hit an error/)).toBeNull();
      rerender(split);
      expect(screen.getByText("a view")).toBeInTheDocument();
    }
  });

  it("is drawn as ever when another tab's pane takes a fallen one's place", () => {
    const one = (content: Content, tab: number) => (
      <LayoutPanes {...propsFor({ kind: "pane", pane: 1, content }, { tab })} />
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
    expect(screen.getByText("This view hit an error")).toBeInTheDocument();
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

const PARSED = new Map(
  SOURCE.map(({ file, text }) => [
    file,
    ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX),
  ]),
);

/** Where the component `name` is written, as `file` names it: there, or where it imports it from.
 *  Nothing for one of a package's. */
function writtenAt(file: string, name: string): { file: string; node: ts.Node } | undefined {
  for (const one of PARSED.get(file)?.statements ?? []) {
    if (ts.isFunctionDeclaration(one) && one.name?.text === name) return { file, node: one };
    if (ts.isVariableStatement(one)) {
      const node = one.declarationList.declarations.find((each) => each.name.getText() === name);
      if (node) return { file, node };
    }
    if (!ts.isImportDeclaration(one) && !ts.isExportDeclaration(one)) continue;
    const names = ts.isImportDeclaration(one) ? one.importClause?.namedBindings : one.exportClause;
    if (!names || !(ts.isNamedImports(names) || ts.isNamedExports(names))) continue;
    const from = one.moduleSpecifier;
    const as = [...names.elements].find((each) => each.name.text === name);
    if (!as || !from || !ts.isStringLiteral(from) || !from.text.startsWith(".")) continue;
    const at = resolve("/", dirname(file), from.text).slice(1);
    const next = [`${at}.tsx`, `${at}/index.tsx`].find((each) => PARSED.has(each));
    return next === undefined ? undefined : writtenAt(next, (as.propertyName ?? as.name).text);
  }
  return undefined;
}

/** What gives each dialog it holds a boundary. */
const EDGES = ["DialogEdge", "DialogEdges"];

/** Every place in `node` that draws a dialog outside all of {@link EDGES}, as the components it is
 *  drawn through: a dialog reached two ways is two places, and one drawn twice is there twice. */
function bareDialogs(file: string, node: ts.Node, through: readonly string[] = []): string[] {
  const found: string[] = [];
  const read = (one: ts.Node): void => {
    if (ts.isJsxElement(one) && EDGES.includes(one.openingElement.tagName.getText())) return;
    if (ts.isJsxOpeningElement(one) || ts.isJsxSelfClosingElement(one)) {
      const name = one.tagName.getText();
      const at = writtenAt(file, name);
      if (at?.file === "ui/dialog/Dialog.tsx") found.push(through.join(" > "));
      // One that draws itself has been read already.
      else if (at && !through.includes(name))
        found.push(...bareDialogs(at.file, at.node, [...through, name]));
    }
    ts.forEachChild(one, read);
  };
  read(node);
  return found;
}

/** Every dialog among the window's notices with no boundary, and how often it is drawn (#11035): an
 *  error in one still takes the window. One given a `DialogEdge` leaves this list; none is added. */
const STILL_BARE = {
  "SessionBusNotice > MidTurn": 1,
  "PoolPinChangedNotice > RemovePool": 2,
  "ForgeSignInEnded > ForgeGitLabSignIn": 1,
  "ForgeSignInEnded > ForgeDeviceSignIn": 1,
  "Onboarding > Welcome > GetProject > YourRepos > ForgeTokenSignIn": 2,
  "Onboarding > Welcome > ForgeSignIn > ForgeBrowserSignIn > ForgeDeviceSignIn": 2,
  "Onboarding > Welcome > ForgeSignIn > ForgeBrowserSignIn > ForgeGitLabSignIn": 2,
  "Onboarding > Welcome > ForgeSignIn > ForgeTokenSignIn": 2,
};

/** How often each of `places` is there. */
const counted = (places: readonly string[]) => {
  const count: Record<string, number> = {};
  for (const place of places) count[place] = (count[place] ?? 0) + 1;
  return count;
};

describe("the source", () => {
  it("draws what a pane holds only from the function its edge is around", () => {
    expect(written(/<(ViewPane|SessionPane|EmptyPane)\b/g)).toEqual({ "LayoutPanes.tsx": 3 });
    expect(written(/<LayoutDrawn\b/g)).toEqual({ "LayoutPanes.tsx": 1 });
  });

  it("draws a side view only from the frame, inside its edge", () => {
    expect(written(/views\?\.\[view\]/g)).toEqual({ "RegionFrame.tsx": 1 });
    expect(written(/<ViewHost\b/g)).toEqual({ "RegionFrame.tsx": 1 });
  });

  it("asks a project's dialogs only through the part that gives each an edge", () => {
    expect(written(/<OnlyInFront\b/g)).toEqual({ "DialogEdges.tsx": 1 });
  });

  it("draws no other dialog among the window's notices outside a boundary of its own", () => {
    const app = PARSED.get("App.tsx") as ts.SourceFile;
    const lists: ts.Node[] = [];
    const look = (one: ts.Node): void => {
      if (ts.isJsxElement(one) && one.openingElement.tagName.getText() === "NoticeList")
        lists.push(one);
      ts.forEachChild(one, look);
    };
    look(app);

    expect(lists).toHaveLength(1);
    expect(counted(bareDialogs("App.tsx", lists[0]))).toEqual(STILL_BARE);
  });

  it("names each place a dialog is drawn bare, one already found elsewhere too", () => {
    const file = "made-up.tsx";
    const text = `
      import { Dialog } from "./ui/dialog/Dialog";
      function Asks() { return <Dialog title="Sure?" />; }
      function One() { return <Asks />; }
      function Two() { return <>{open && <Asks />}</>; }
      function Held() { return <DialogEdge><Asks /></DialogEdge>; }
      const list = <><One /><Two /><Held /><One /></>;`;
    const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    PARSED.set(file, source);
    const list = source.statements[source.statements.length - 1];

    expect(counted(bareDialogs(file, list))).toEqual({ "One > Asks": 2, "Two > Asks": 1 });
    PARSED.delete(file);
  });

  it("starts the window under its last boundary, and nothing else starts one", () => {
    // The theme specimen's hidden page is no window of the person's.
    expect(written(/\bcreateRoot\(/g)).toEqual({ "main.tsx": 1, "specimen/main.tsx": 1 });
    expect(SOURCE.find(({ file }) => file === "main.tsx")?.text).toMatch(
      /<WindowBoundary>[\s\S]*<App \/>[\s\S]*<\/WindowBoundary>/,
    );
  });
});
