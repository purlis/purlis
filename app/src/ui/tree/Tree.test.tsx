// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The tree family's wrapper** (#2911): what a person walks, opens and runs, and the attributes
 * a theme's parts are keyed on (ADR 0103). The look itself is held by the stories, in a real
 * browser (`Tree.stories.tsx`).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useState } from "react";
import { Menu, MenuItem, MenuWords } from "../menu/Menu";
import { drawnWith } from "../../cascade.testkit";
import { RowLabel, RowLead, RowTrail } from "../list/Row";
import {
  Tree,
  TreeLine,
  TreePending,
  TreeRow,
  TreeSection,
  useRowDescription,
  type Key,
} from "./Tree";

afterEach(cleanup);

/** A branch's files: `src` holds `main.ts` and `lib`, which holds `util.ts`. */
function Files({
  fixed = false,
  twist,
  onAction,
  open: first = ["src"],
}: {
  fixed?: boolean;
  twist?: "lead" | "trail";
  onAction?: (key: string) => void;
  open?: string[];
}) {
  const [open, setOpen] = useState<Set<Key>>(new Set(fixed ? ["src", "lib"] : first));
  return (
    <>
      <Tree
        aria-label="Files of main"
        size="sm"
        fixed={fixed}
        twist={twist}
        expandedKeys={open}
        onExpandedChange={setOpen}
        onAction={onAction === undefined ? undefined : (key) => onAction(String(key))}
      >
        <TreeRow
          id="src"
          textValue="src"
          content={<RowLabel>src</RowLabel>}
          menu={() => (
            <Menu aria-label="src">
              <MenuItem id="copy" textValue="Copy path">
                <MenuWords said="Copy path" />
              </MenuItem>
            </Menu>
          )}
        >
          <TreeRow id="main" textValue="main.ts" content={<RowLabel>main.ts</RowLabel>} />
          <TreeRow id="lib" textValue="lib" content={<RowLabel>lib</RowLabel>}>
            <TreeRow id="util" textValue="util.ts" content={<RowLabel>util.ts</RowLabel>} />
          </TreeRow>
        </TreeRow>
        <TreeRow
          id="readme"
          textValue="README.md"
          content={
            <>
              <RowLead>M</RowLead>
              <RowLabel>README.md</RowLabel>
              <RowTrail>2</RowTrail>
            </>
          }
        />
      </Tree>
      <p role="status">{[...open].join(",")}</p>
    </>
  );
}

const row = (name: string) => screen.getByRole("row", { name });

describe("a tree", () => {
  it("is a tree of rows, each at its level and its place among its siblings", () => {
    render(<Files />);
    const tree = screen.getByRole("treegrid", { name: "Files of main" });
    expect(tree).toHaveAttribute("data-scope", "tree");
    expect(tree).toHaveAttribute("data-part", "body");
    expect(tree).toHaveAttribute("data-twist", "lead");
    expect(row("src")).toHaveAttribute("aria-level", "1");
    expect(row("src")).toHaveAttribute("aria-expanded", "true");
    expect(row("main.ts")).toHaveAttribute("aria-level", "2");
    expect(row("main.ts")).toHaveAttribute("aria-posinset", "1");
    expect(row("lib")).toHaveAttribute("aria-setsize", "2");
    expect(row("lib")).toHaveAttribute("aria-expanded", "false");
    expect(row("README.md")).not.toHaveAttribute("aria-expanded");
    expect(row("src")).toHaveAttribute("data-scope", "tree");
    expect(row("src")).toHaveAttribute("data-part", "root");
    expect(row("src")).toHaveAttribute("data-size", "sm");
    // A closed folder's rows are not drawn.
    expect(screen.queryByRole("row", { name: "util.ts" })).toBeNull();
  });

  it("draws a row's slots in the tree's own scope", () => {
    render(<Files />);
    const readme = row("README.md");
    for (const part of ["lead", "label", "trail"])
      expect(readme.querySelector(`[data-part="${part}"]`)).toHaveAttribute("data-scope", "tree");
  });

  it("draws a twist only on a row with rows under it, named for what it does, never a Tab stop", async () => {
    render(<Files />);
    const twist = within(row("lib")).getByRole("button", { name: /Expand/ });
    expect(twist).toHaveAttribute("data-part", "twist");
    expect(twist).toHaveAttribute("tabindex", "-1");
    expect(within(row("src")).getByRole("button", { name: /Collapse/ })).toBeInTheDocument();
    expect(within(row("README.md")).queryByRole("button")).toBeNull();
    await userEvent.click(twist);
    expect(screen.getByRole("status")).toHaveTextContent("src,lib");
    expect(row("util.ts")).toHaveAttribute("aria-level", "3");
  });

  it("walks as the WAI-ARIA tree: down, into an open row, back out to the parent, closed and open", async () => {
    render(<Files />);
    await userEvent.tab();
    expect(row("src")).toHaveFocus();
    // → on an open row moves to its first child, never onto its twist.
    await userEvent.keyboard("{ArrowRight}");
    expect(row("main.ts")).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(row("lib")).toHaveFocus();
    // → on a closed one opens it, and the next → moves into it.
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("status")).toHaveTextContent("src,lib");
    expect(row("lib")).toHaveFocus();
    await userEvent.keyboard("{ArrowRight}");
    expect(row("util.ts")).toHaveFocus();
    // ← on a row with nothing under it moves to its parent; on an open one closes it.
    await userEvent.keyboard("{ArrowLeft}");
    expect(row("lib")).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByRole("status")).toHaveTextContent(/^src$/);
    await userEvent.keyboard("{ArrowLeft}");
    expect(row("src")).toHaveFocus();
    await userEvent.keyboard("{End}");
    expect(row("README.md")).toHaveFocus();
    // ← at the top, on a row with nothing under it, goes nowhere: not into the row's marks.
    await userEvent.keyboard("{ArrowLeft}");
    expect(row("README.md")).toHaveFocus();
    await userEvent.keyboard("{Home}");
    expect(row("src")).toHaveFocus();
    // And the tree is one stop: Tab leaves it.
    await userEvent.tab();
    expect(screen.getByRole("treegrid")).not.toContainElement(
      document.activeElement as HTMLElement,
    );
  });

  it("finds a row by typing its first letters", async () => {
    render(<Files />);
    await userEvent.tab();
    await userEvent.keyboard("RE");
    expect(row("README.md")).toHaveFocus();
  });

  it("runs a row's action on Enter", async () => {
    const ran: string[] = [];
    render(<Files onAction={(key) => ran.push(key)} />);
    await userEvent.tab();
    await userEvent.keyboard("{End}{Enter}");
    expect(ran).toEqual(["readme"]);
  });

  it("opens a row's menu on a right-click and on Shift+F10", async () => {
    render(<Files />);
    fireEvent.contextMenu(row("src"));
    expect(await screen.findByRole("menu", { name: "src" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    act(() => row("src").focus());
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    expect(await screen.findByRole("menu", { name: "src" })).toBeInTheDocument();
  });

  it("draws its twists at the row's end where they trail, and keeps no step for one", () => {
    render(<Files twist="trail" />);
    expect(screen.getByRole("treegrid")).toHaveAttribute("data-twist", "trail");
    const cells = [...row("src").querySelectorAll("[data-part]")].map((one) =>
      one.getAttribute("data-part"),
    );
    expect(cells).toEqual(["label", "twist"]);
  });
});

/**
 * **A row with an action of its own runs only that** (#10885): React Aria would fold the row as
 * well, where the tree has no action and chooses nothing.
 */
describe("a row with rows under it and an action of its own", () => {
  /** A chat with a task under it, which opens, and a folder, which has no action of its own. */
  function Mixed({
    onRun,
    owned,
    open: first,
  }: {
    onRun: (key: string) => void;
    /** The owner says which rows are open; else the tree keeps its own folds. */
    owned: boolean;
    open: string[];
  }) {
    const [open, setOpen] = useState<Set<Key>>(new Set(first));
    const folds = owned
      ? { expandedKeys: open, onExpandedChange: setOpen }
      : { defaultExpandedKeys: first };
    return (
      <Tree aria-label="Mixed" {...folds}>
        <TreeRow
          id="chat"
          textValue="chat"
          onAction={() => onRun("chat")}
          content={<RowLabel>chat</RowLabel>}
        >
          <TreeRow
            id="task"
            textValue="task"
            onAction={() => onRun("task")}
            content={<RowLabel>task</RowLabel>}
          />
        </TreeRow>
        <TreeRow id="folder" textValue="folder" content={<RowLabel>folder</RowLabel>}>
          <TreeRow id="file" textValue="file" content={<RowLabel>file</RowLabel>} />
        </TreeRow>
      </Tree>
    );
  }

  const press = {
    pointer: (name: string) => userEvent.click(within(row(name)).getByText(name)),
    Enter: async (name: string) => {
      act(() => row(name).focus());
      await userEvent.keyboard("{Enter}");
    },
  };
  const ways = (["pointer", "Enter"] as const).flatMap((by) =>
    [true, false].flatMap((owned) => [true, false].map((open) => ({ by, owned, open }))),
  );

  it.each(ways)(
    "runs it and keeps its fold: by $by, folds its owner's $owned, open $open",
    async ({ by, owned, open }) => {
      const ran: string[] = [];
      render(<Mixed onRun={(key) => ran.push(key)} owned={owned} open={open ? ["chat"] : []} />);
      await press[by]("chat");
      expect(ran).toEqual(["chat"]);
      expect(row("chat")).toHaveAttribute("aria-expanded", String(open));
    },
  );

  it.each(ways)(
    "leaves a row with none folding on a press: by $by, folds its owner's $owned, open $open",
    async ({ by, owned, open }) => {
      render(<Mixed onRun={() => {}} owned={owned} open={open ? ["folder"] : []} />);
      await press[by]("folder");
      expect(row("folder")).toHaveAttribute("aria-expanded", String(!open));
    },
  );

  it.each([true, false])(
    "still folds by its twist and the arrows, right after it ran, folds its owner's %s",
    async (owned) => {
      const ran: string[] = [];
      render(<Mixed onRun={(key) => ran.push(key)} owned={owned} open={["chat"]} />);
      await press.pointer("chat");
      await userEvent.click(within(row("chat")).getByRole("button", { name: /Collapse/ }));
      expect(row("chat")).toHaveAttribute("aria-expanded", "false");
      await press.Enter("chat");
      await userEvent.keyboard("{ArrowRight}");
      expect(row("chat")).toHaveAttribute("aria-expanded", "true");
      await userEvent.keyboard("{ArrowLeft}");
      expect(row("chat")).toHaveAttribute("aria-expanded", "false");
      expect(ran).toEqual(["chat", "chat"]);
    },
  );
});

describe("a tree whose rows never fold", () => {
  it("draws every row open, with no twist and nothing to press", () => {
    render(<Files fixed />);
    expect(screen.getByRole("treegrid")).toHaveAttribute("data-twist", "none");
    expect(row("lib")).toHaveAttribute("aria-expanded", "true");
    expect(row("util.ts")).toBeInTheDocument();
    expect(screen.getByRole("treegrid").querySelectorAll("button")).toHaveLength(0);
  });

  it("moves from an open row to its parent on ←, and keeps every row open", async () => {
    render(<Files fixed />);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}{ArrowDown}");
    expect(row("lib")).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(row("src")).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}{Enter}");
    expect(row("src")).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("src,lib");
    expect(row("util.ts")).toBeInTheDocument();
  });
});

describe("a tree's lines and groups", () => {
  it("draws a line that is not a row to act on in its place, read by the keyboard", async () => {
    render(
      <Tree aria-label="Chats" expandedKeys={["web"]}>
        <TreeSection title="This workspace">
          <TreeRow id="web" textValue="web" content={<RowLabel>web</RowLabel>}>
            <TreeLine id="web-reading" textValue="Reading…">
              <RowLabel>Reading…</RowLabel>
            </TreeLine>
          </TreeRow>
        </TreeSection>
      </Tree>,
    );
    const line = row("Reading…");
    expect(line).toHaveAttribute("data-line");
    expect(line).toHaveAttribute("aria-level", "2");
    expect(screen.getByText("This workspace").closest('[data-part="header"]')).toHaveAttribute(
      "data-scope",
      "tree",
    );
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown}");
    expect(line).toHaveFocus();
  });
});

describe("a row's look as the cascade draws it", () => {
  const element = () => {
    const one = document.createElement("div");
    one.setAttribute("data-scope", "tree");
    one.setAttribute("data-part", "root");
    return one;
  };

  it("keeps a chosen row's wash under the pointer, and draws the pill on one not chosen", () => {
    const one = element();
    expect(drawnWith(one, "background-color", { hover: true })).toBe("var(--surface-hover)");
    one.setAttribute("data-selected", "true");
    expect(drawnWith(one, "background-color", { hover: true })).toBe("var(--list-selected)");
    expect(drawnWith(one, "color", { hover: true })).toBe("var(--text-primary)");
  });

  it("keeps a row as wide as its words where the tree fits its content, and a line takes no pill", () => {
    const body = document.createElement("div");
    body.setAttribute("data-fit", "content");
    const one = element();
    body.append(one);
    document.body.append(body);
    expect(drawnWith(one, "min-inline-size")).toBe("max-content");
    body.removeAttribute("data-fit");
    expect(drawnWith(one, "min-inline-size")).toBe("0");
    one.setAttribute("data-line", "");
    expect(drawnWith(one, "background-color", { hover: true })).toBe("transparent");
    body.remove();
  });

  it("rests in the secondary tier, and a line in the quiet one", () => {
    const one = element();
    expect(drawnWith(one, "color")).toBe("var(--text-secondary)");
    one.setAttribute("data-line", "");
    expect(drawnWith(one, "color")).toBe("var(--text-quiet)");
  });
});

describe("a tree whose owner reads, chooses and drags its rows", () => {
  /** A branch's top: `lib` not read yet, `a.txt` and `b.txt`, and `away` that will not open. */
  function Owned({ onRun }: { onRun: (key: string) => void }) {
    const [open, setOpen] = useState<Set<Key>>(new Set());
    const [chosen, setChosen] = useState<string[]>([]);
    const file = (id: string, extra: Partial<Parameters<typeof TreeRow>[0]> = {}) => (
      <TreeRow
        id={id}
        textValue={id}
        content={<RowLabel>{id}</RowLabel>}
        chosen={chosen.includes(id)}
        carries={{ "text/plain": id }}
        onAction={() => onRun(id)}
        {...extra}
      />
    );
    return (
      <Tree
        aria-label="Files of one"
        draggable
        choosesMany
        expandedKeys={open}
        onExpandedChange={setOpen}
        onRowKey={(event) => {
          // Esc lets every pick go, as the Explorer's picks do.
          if (event.key === "Escape" && chosen.length > 0) {
            setChosen([]);
            return true;
          }
          if (event.key !== "x") return false;
          const at = (event.target as HTMLElement).getAttribute("aria-label") ?? "";
          setChosen((was) => [...was, at]);
          return true;
        }}
      >
        <TreeRow
          id="lib"
          textValue="lib"
          content={<RowLabel>lib</RowLabel>}
          hasChildItems
          busy={open.has("lib")}
        >
          {open.has("lib") ? (
            <TreePending>
              <RowLabel>Reading…</RowLabel>
            </TreePending>
          ) : null}
        </TreeRow>
        {file("a.txt", {
          menu: () => (
            <Menu aria-label="a.txt">
              <MenuItem id="add" textValue="Add to a chat">
                <MenuWords said="Add to a chat" />
              </MenuItem>
            </Menu>
          ),
        })}
        {file("b.txt")}
        {file("away", { unavailable: true, carries: undefined, chosen: undefined })}
      </Tree>
    );
  }

  it("says a folder not read yet is closed, opens it on →, and stays on it while it is read", async () => {
    render(<Owned onRun={() => {}} />);
    expect(row("lib")).toHaveAttribute("aria-expanded", "false");
    // The row React Aria holds under it is never drawn while it is closed.
    expect(screen.getAllByRole("row")).toHaveLength(4);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}");
    expect(row("lib")).toHaveAttribute("aria-expanded", "true");
    expect(row("lib")).toHaveAttribute("aria-busy", "true");
    // "Reading…" is drawn in its place and said, and the keyboard passes it: it goes away.
    const reading = screen.getByText("Reading…").closest('[role="row"]');
    expect(reading).toHaveAttribute("data-part", "pending");
    expect(reading).toHaveAttribute("aria-level", "2");
    await userEvent.keyboard("{ArrowRight}");
    expect(row("lib")).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(row("a.txt")).toHaveFocus();
  });

  it("says a multiselectable tree's chosen rows, and a press on a chosen row still runs it", async () => {
    const ran: string[] = [];
    render(<Owned onRun={(key) => ran.push(key)} />);
    expect(screen.getByRole("treegrid")).toHaveAttribute("aria-multiselectable", "true");
    expect(row("a.txt")).toHaveAttribute("aria-selected", "false");
    act(() => row("a.txt").focus());
    // The owner's key, heard before the tree's.
    await userEvent.keyboard("x");
    expect(row("a.txt")).toHaveAttribute("aria-selected", "true");
    expect(row("a.txt")).toHaveAttribute("data-selected", "true");
    expect(row("away")).not.toHaveAttribute("aria-selected");
    await userEvent.click(row("a.txt"));
    expect(ran).toEqual(["a.txt"]);
  });

  it("keeps a row that cannot run on the keyboard, and says it cannot", async () => {
    const ran: string[] = [];
    render(<Owned onRun={(key) => ran.push(key)} />);
    expect(row("away")).toHaveAttribute("aria-disabled", "true");
    expect(row("away")).toHaveAttribute("data-unavailable");
    await userEvent.tab();
    await userEvent.keyboard("{End}");
    expect(row("away")).toHaveFocus();
  });

  it("keeps → on a row with nothing under it on the row: no drag button to land on", async () => {
    render(<Owned onRun={() => {}} />);
    expect(within(row("a.txt")).queryByRole("button")).toBeNull();
    act(() => row("a.txt").focus());
    await userEvent.keyboard("{ArrowRight}");
    expect(row("a.txt")).toHaveFocus();
  });

  it("leaves a row menu's keys to the menu: Esc closes it and keeps the picks", async () => {
    render(<Owned onRun={() => {}} />);
    act(() => row("b.txt").focus());
    await userEvent.keyboard("x");
    expect(row("b.txt")).toHaveAttribute("aria-selected", "true");
    fireEvent.contextMenu(row("a.txt"));
    await screen.findByRole("menu", { name: "a.txt" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(row("b.txt")).toHaveAttribute("aria-selected", "true");
  });

  it("drags a row out with what it carries, by the pointer", () => {
    render(<Owned onRun={() => {}} />);
    const set: Record<string, string> = {};
    const dataTransfer = {
      items: { add: (value: string, type: string) => (set[type] = value) },
      clearData: () => {},
      setDragImage: () => {},
      effectAllowed: "all",
    };
    fireEvent.dragStart(row("b.txt"), { dataTransfer });
    expect(set["text/plain"]).toBe("b.txt");
  });
});

describe("a tree that may drag, with its drag off (#3532)", () => {
  function Still({ draggable }: { draggable: boolean }) {
    return (
      <Tree aria-label="Files of main" mayDrag draggable={draggable}>
        <TreeRow
          id="a"
          textValue="a.txt"
          content={<RowLabel>a.txt</RowLabel>}
          carries={{ "text/plain": "a.txt" }}
        />
      </Tree>
    );
  }

  it("draws no drag on its rows, and warns of nothing, until its drag turns on", () => {
    const warned = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      const { rerender } = render(<Still draggable={false} />);
      const tree = screen.getByRole("treegrid");
      const a = within(tree).getByRole("row", { name: /^a\.txt/ });
      expect(a).not.toHaveAttribute("draggable");
      expect(a).not.toHaveAttribute("aria-describedby");
      expect(tree).not.toHaveAttribute("data-allows-dragging");

      // And the same tree and row drag once it is on.
      rerender(<Still draggable />);
      expect(screen.getByRole("treegrid")).toBe(tree);
      expect(within(tree).getByRole("row", { name: /^a\.txt/ })).toBe(a);
      expect(a).toHaveAttribute("draggable", "true");
      expect(warned).not.toHaveBeenCalled();
    } finally {
      warned.mockRestore();
    }
  });
});

describe("a row's words said from inside it", () => {
  /** A mark in a row that says `said` to a reader, or draws nothing for none. */
  function Mark({ said }: { said: string | undefined }) {
    const describes = useRowDescription<HTMLSpanElement>(said);
    return said === undefined ? null : <span ref={describes}>•</span>;
  }

  function Marked({ said }: { said: string | undefined }) {
    return (
      <Tree aria-label="Files of main">
        <TreeRow
          id="main.ts"
          textValue="main.ts"
          content={
            <>
              <RowLabel>main.ts</RowLabel>
              <Mark said={said} />
            </>
          }
        />
      </Tree>
    );
  }

  it("is the row's description while the mark stands, and its name stays its own", () => {
    const { rerender } = render(<Marked said={undefined} />);
    const row = screen.getByRole("row", { name: "main.ts" });
    expect(row).not.toHaveAttribute("aria-description");

    rerender(<Marked said="fix login is working here now" />);
    expect(row).toHaveAccessibleDescription("fix login is working here now");
    expect(row).toHaveAccessibleName("main.ts");

    rerender(<Marked said="fix login and docs are working here now" />);
    expect(row).toHaveAccessibleDescription("fix login and docs are working here now");

    rerender(<Marked said={undefined} />);
    expect(row).not.toHaveAttribute("aria-description");
  });
});

describe("→ on an open row with controls of its own (#3198)", () => {
  function Owned() {
    return (
      <Tree aria-label="Chats" defaultExpandedKeys={["one", "two"]}>
        <TreeRow
          id="one"
          textValue="one"
          content={
            <>
              <RowLabel>one</RowLabel>
              <RowTrail>
                <button type="button" tabIndex={-1}>
                  Go
                </button>
              </RowTrail>
            </>
          }
        >
          <TreeRow
            id="one-child"
            textValue="one's child"
            content={<RowLabel>one's child</RowLabel>}
          />
        </TreeRow>
        <TreeRow id="two" textValue="two" content={<RowLabel>two</RowLabel>}>
          <TreeRow
            id="two-child"
            textValue="two's child"
            content={<RowLabel>two's child</RowLabel>}
          />
        </TreeRow>
      </Tree>
    );
  }

  it("moves into the row's controls, as the APG treegrid's does, and ↓ goes on to its first child", async () => {
    render(<Owned />);
    act(() => screen.getByRole("row", { name: "one" }).focus());
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Go" }));
    act(() => screen.getByRole("row", { name: "one" }).focus());
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(screen.getByRole("row", { name: "one's child" }));
  });

  it("moves to the first child of an open row that holds no controls, as before", async () => {
    render(<Owned />);
    act(() => screen.getByRole("row", { name: "two" }).focus());
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(screen.getByRole("row", { name: "two's child" }));
  });
});

describe("a tree row's tooltip, as its description (#6123)", () => {
  function Tipped({ words, said }: { words: string; said?: string }) {
    return (
      <Tree aria-label="Files of main">
        <TreeRow
          id="a"
          textValue="a.txt"
          content={<RowLabel>{words}</RowLabel>}
          description={said}
          tip="Written 2026-10-10"
        />
      </Tree>
    );
  }

  it("keeps its tooltip in its description when a part changes while the tooltip is up", async () => {
    const { rerender } = render(<Tipped words="a.txt" />);
    const row = () => screen.getByRole("row", { name: /^a\.txt/ });
    await userEvent.tab();
    await waitFor(() => expect(row()).toHaveAccessibleDescription("Written 2026-10-10"));
    rerender(<Tipped words="a.txt (changed)" said="Changed" />);
    await waitFor(() => expect(row()).toHaveTextContent("a.txt (changed)"));
    // Once, though the row's ref was handed again for its new `aria-description`.
    expect(row()).toHaveAccessibleDescription("Written 2026-10-10");
    await userEvent.keyboard("{Escape}");
    expect(row()).not.toHaveAttribute("aria-describedby");
  });

  it("goes on a press on the row (#10927)", async () => {
    render(<Tipped words="a.txt" />);
    const row = screen.getByRole("row", { name: /^a\.txt/ });
    fireEvent.pointerEnter(row, { pointerType: "mouse" });
    await screen.findByRole("tooltip", {}, { timeout: 2000 });
    fireEvent.pointerDown(row, { pointerType: "mouse" });
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("stays on Enter and Space on a row that can't run, since it says why (#10826)", async () => {
    render(
      <Tree aria-label="Files">
        <TreeRow
          id="shared"
          textValue="shared"
          unavailable
          tip="A link, which purlis does not open"
          content={<RowLabel>shared</RowLabel>}
        />
      </Tree>,
    );
    await userEvent.tab();
    expect(screen.getByRole("row", { name: "shared" })).toHaveFocus();
    expect(screen.getByRole("tooltip")).toHaveTextContent("A link, which purlis does not open");
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("tooltip")).toHaveTextContent("A link, which purlis does not open");
    await userEvent.keyboard(" ");
    expect(screen.getByRole("tooltip")).toHaveTextContent("A link, which purlis does not open");
  });

  it("keeps what else describes the row as its tooltip comes and goes", async () => {
    // An id written by something outside the family, as React Aria might write its own.
    render(
      <>
        <span id="card">Waiting on you</span>
        <Tree aria-label="Files of main">
          <TreeRow
            id="a"
            textValue="a.txt"
            ref={(element) => element?.setAttribute("aria-describedby", "card")}
            content={<RowLabel>a.txt</RowLabel>}
            tip="Written 2026-10-10"
          />
        </Tree>
      </>,
    );
    const row = () => screen.getByRole("row", { name: /^a\.txt/ });
    await userEvent.tab();
    await waitFor(() =>
      expect(row()).toHaveAccessibleDescription("Waiting on you Written 2026-10-10"),
    );
    await userEvent.keyboard("{Escape}");
    expect(row()).toHaveAccessibleDescription("Waiting on you");
  });
});

describe("what a tree row's owner says describes it (#6147)", () => {
  function Carded({ card }: { card: boolean }) {
    return (
      <>
        {card && <span id="card">Waiting on you</span>}
        <Tree aria-label="Chats">
          <TreeRow
            id="a"
            textValue="steward"
            content={<RowLabel>steward</RowLabel>}
            describedBy={card ? "card" : undefined}
            tip="Started 2026-11-10"
          />
        </Tree>
      </>
    );
  }

  it("is heard beside its tooltip, and taken back alone as it goes", async () => {
    const { rerender } = render(<Carded card={false} />);
    const row = () => screen.getByRole("row", { name: /^steward/ });
    await userEvent.tab();
    await waitFor(() => expect(row()).toHaveAccessibleDescription("Started 2026-11-10"));
    rerender(<Carded card />);
    await waitFor(() =>
      expect(row()).toHaveAccessibleDescription("Started 2026-11-10 Waiting on you"),
    );
    rerender(<Carded card={false} />);
    await waitFor(() => expect(row()).toHaveAccessibleDescription("Started 2026-11-10"));
  });
});
