// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The list family's wrapper** (#2911): what a person walks, chooses and runs, and the
 * attributes a theme's parts are keyed on (ADR 0103). The look itself is held by the stories, in
 * a real browser (`List.stories.tsx`).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useState } from "react";
import { Button } from "../button/Button";
import { Menu, MenuItem, MenuWords } from "../menu/Menu";
import { TOOLTIP_CLOSE_DELAY, TOOLTIP_DELAY } from "../tooltip/Tooltip";
import { drawnWith } from "../../cascade.testkit";
import {
  List,
  ListBox,
  ListOption,
  ListRow,
  ListRowSection,
  ListSection,
  type Selection,
} from "./List";
import { RowBelow, RowDescription, RowLabel, RowLead, RowTrail } from "./Row";
import { rowName } from "../../menus.testkit";
import { FILTERED_FROM, ListFilter, noMatchSaid, useListFilter } from "./ListFilter";
import { AimedList, AimedOption } from "./AimedList";

afterEach(cleanup);

const PERSONAS = ["steward", "web-dev", "reviewer"];

function Personas({ onAction }: { onAction?: (key: string) => void }) {
  const [chosen, setChosen] = useState<Selection>(new Set(["steward"]));
  return (
    <>
      <ListBox
        aria-label="Personas"
        size="lg"
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={chosen}
        onSelectionChange={setChosen}
        onAction={onAction === undefined ? undefined : (key) => onAction(String(key))}
      >
        {PERSONAS.map((name) => (
          <ListOption key={name} id={name} textValue={name}>
            <RowLead>{name.slice(0, 2)}</RowLead>
            <RowLabel>{name}</RowLabel>
            <RowDescription>4 chats</RowDescription>
          </ListOption>
        ))}
      </ListBox>
      <p role="status">{[...(chosen as Set<string>)].join(",")}</p>
    </>
  );
}

describe("a list to choose from", () => {
  it("draws its rows as the family's parts, at the list's size", () => {
    render(<Personas />);
    const list = screen.getByRole("listbox", { name: "Personas" });
    expect(list).toHaveAttribute("data-scope", "list");
    expect(list).toHaveAttribute("data-part", "body");
    const rows = within(list).getAllByRole("option");
    expect(rows).toHaveLength(3);
    for (const row of rows) {
      expect(row).toHaveAttribute("data-scope", "list");
      expect(row).toHaveAttribute("data-part", "root");
      expect(row).toHaveAttribute("data-size", "lg");
    }
    expect(rows[0]).toHaveAttribute("aria-selected", "true");
    expect(rows[0]).toHaveAttribute("data-selected", "true");
    const label = within(rows[0]).getByText("steward");
    expect(label).toHaveAttribute("data-scope", "list");
    expect(label).toHaveAttribute("data-part", "label");
    expect(within(rows[0]).getByText("4 chats")).toHaveAttribute("data-part", "description");
    expect(within(rows[0]).getByText("st")).toHaveAttribute("data-part", "lead");
    // Named by its words alone, its mark left out, and described by its one line (#2911).
    expect(screen.getByRole("option", { name: "steward" })).toHaveAccessibleDescription("4 chats");
  });

  // **Its only words a reader is not kept from are its name** (WCAG 2.5.3, #6043): axe's
  // `label-content-name-mismatch` takes all of an option's visible words, `aria-hidden` or not,
  // as its label once it is named by `aria-labelledby`, so an option is named by its content
  // instead, with its mark, its line and its end kept out of it.
  it("is named by its content, which is its label alone, its other parts kept from a reader", () => {
    render(
      <ListBox aria-label="Themes">
        <ListOption id="purlis" textValue="purlis">
          <RowLead>pu</RowLead>
          <RowLabel>purlis</RowLabel>
          <RowDescription>Built in</RowDescription>
          <RowTrail>3</RowTrail>
        </ListOption>
      </ListBox>,
    );
    const option = screen.getByRole("option", { name: "purlis" });
    expect(option).not.toHaveAttribute("aria-labelledby");
    expect(option).not.toHaveAttribute("aria-label");
    expect(option).toHaveAccessibleDescription("Built in");
    expect(rowName(option)).toBe("purlis");
  });

  // **Every line it draws about it is heard, after its name** (#6075): its line under its words
  // and a mark that says something join its one line in its description, in that order, while
  // its name stays its label alone.
  it("is described by its one line, then its line under its words, then a mark that says something", () => {
    render(
      <ListBox aria-label="Skills">
        <ListOption id="review" textValue="review">
          <RowLead said="Line 42">42</RowLead>
          <RowLabel>review</RowLabel>
          <RowDescription>Built in</RowDescription>
          <RowBelow>Reads a pull request</RowBelow>
          <RowTrail>3</RowTrail>
        </ListOption>
      </ListBox>,
    );
    const option = screen.getByRole("option", { name: "review" });
    expect(option).toHaveAccessibleDescription("Built in Reads a pull request Line 42");
    expect(rowName(option)).toBe("review");
    // Still kept from a reader as content: heard once, as description.
    expect(screen.getByText("Reads a pull request")).toHaveAttribute("aria-hidden", "true");
  });

  it("is described by its line under its words where it has no one line", () => {
    render(
      <ListBox aria-label="Memories">
        <ListOption id="m" textValue="m">
          <RowLead>•</RowLead>
          <RowLabel>A memory</RowLabel>
          <RowBelow>
            the <mark>match</mark> in it
          </RowBelow>
        </ListOption>
      </ListBox>,
    );
    expect(screen.getByRole("option", { name: "A memory" })).toHaveAccessibleDescription(
      "the match in it",
    );
  });

  it("stops being described by a line under its words once the line goes", () => {
    function Toggled({ below }: { below: boolean }) {
      return (
        <ListBox aria-label="Skills">
          <ListOption id="review" textValue="review">
            <RowLabel>review</RowLabel>
            <RowDescription>Built in</RowDescription>
            {below && <RowBelow>Reads a pull request</RowBelow>}
          </ListOption>
        </ListBox>
      );
    }
    const { rerender } = render(<Toggled below />);
    const option = () => screen.getByRole("option", { name: "review" });
    expect(option()).toHaveAccessibleDescription("Built in Reads a pull request");
    rerender(<Toggled below={false} />);
    expect(option()).toHaveAccessibleDescription("Built in");
  });

  // **Its tooltip is heard with its lines, built in one place** (#6101): a part that comes while
  // the tooltip is up draws the option again, and the tooltip is still in its description.
  it("keeps its tooltip in its description when a part comes while the tooltip is up", async () => {
    function Tipped({ below }: { below: boolean }) {
      return (
        <ListBox aria-label="Skills">
          <ListOption id="review" textValue="review" tip="Written 2026-10-10">
            <RowLabel>review</RowLabel>
            <RowDescription>Built in</RowDescription>
            {below && <RowBelow>Reads a pull request</RowBelow>}
          </ListOption>
        </ListBox>
      );
    }
    const { rerender } = render(<Tipped below={false} />);
    const option = () => screen.getByRole("option", { name: "review" });
    await userEvent.tab();
    await waitFor(() =>
      expect(option()).toHaveAccessibleDescription("Built in Written 2026-10-10"),
    );
    rerender(<Tipped below />);
    await waitFor(() =>
      expect(option()).toHaveAccessibleDescription(
        "Built in Reads a pull request Written 2026-10-10",
      ),
    );
    await userEvent.keyboard("{Escape}");
    expect(option()).toHaveAccessibleDescription("Built in Reads a pull request");
  });

  it("keeps one Tab stop, and the arrows choose and stop at the ends", async () => {
    render(<Personas />);
    await userEvent.tab();
    const rows = screen.getAllByRole("option");
    expect(rows[0]).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(rows[1]).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("web-dev");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(rows[2]).toHaveFocus();
    await userEvent.keyboard("{Home}");
    expect(rows[0]).toHaveFocus();
    await userEvent.keyboard("{End}");
    expect(rows[2]).toHaveFocus();
    // Typing finds a row by its words.
    await userEvent.keyboard("w");
    expect(rows[1]).toHaveFocus();
    await userEvent.tab();
    expect(document.body).toHaveFocus();
  });

  it("runs what is picked from a list that opens it", async () => {
    const ran = vi.fn();
    render(<Personas onAction={ran} />);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(ran).toHaveBeenCalledWith("web-dev");
  });

  it("groups its options under a name, the section's header", () => {
    render(
      <ListBox aria-label="Hits">
        <ListSection title="a.rs" aria-label="a.rs, src">
          <ListOption id="1" textValue="1">
            <RowLabel>one</RowLabel>
          </ListOption>
        </ListSection>
      </ListBox>,
    );
    const group = screen.getByRole("group");
    expect(within(group).getByText("a.rs")).toHaveAttribute("data-part", "header");
    expect(within(group).getByRole("option")).toHaveTextContent("one");
  });

  it("says what it has none of in its empty line", () => {
    render(<ListBox aria-label="Nothing" items={[]} empty="No theme yet." children={() => null} />);
    expect(screen.getByRole("listbox", { name: "Nothing" })).toHaveTextContent("No theme yet.");
  });
});

function Todos({ ran }: { ran: (key: string) => void }) {
  return (
    <List aria-label="Todos" size="sm" onAction={(key) => ran(String(key))}>
      <ListRowSection title="Today">
        <ListRow id="write" textValue="Write the spec">
          <RowLabel>Write the spec</RowLabel>
          <RowTrail>
            <Button size="sm" onPress={() => ran("done:write")}>
              Done
            </Button>
          </RowTrail>
        </ListRow>
        <ListRow id="ship" textValue="Ship it">
          <RowLabel>Ship it</RowLabel>
        </ListRow>
      </ListRowSection>
    </List>
  );
}

describe("a list of rows that act", () => {
  it("runs a row by Enter, and reaches the row's own button with →", async () => {
    const ran = vi.fn();
    render(<Todos ran={ran} />);
    const list = screen.getByRole("grid", { name: "Todos" });
    expect(list).toHaveAttribute("data-scope", "list");
    // A group's name is a row of its own, which the arrows pass over.
    const rows = within(list)
      .getAllByRole("row")
      .filter((row) => row.getAttribute("data-part") === "root");
    expect(within(list).getByText("Today").closest('[data-part="header"]')).not.toBeNull();
    expect(rows[0]).toHaveAttribute("data-size", "sm");
    await userEvent.tab();
    expect(rows[0]).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(ran).toHaveBeenLastCalledWith("write");
    await userEvent.keyboard("{ArrowRight}");
    expect(within(rows[0]).getByRole("button", { name: "Done" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(ran).toHaveBeenLastCalledWith("done:write");
    await userEvent.keyboard("{ArrowDown}");
    expect(rows[1]).toHaveFocus();
  });

  it("a_rows_mark_given_words_is_heard_after_its_name", async () => {
    // A row is named by its `textValue` alone (React Aria's `aria-label`), so a mark that says a
    // state is heard as the row's description (UI.2: the mark is named by the state's word).
    render(
      <List aria-label="Folders">
        <ListRow id="one" textValue="fix-1">
          <RowLead said="Finished">
            <svg aria-hidden="true" />
          </RowLead>
          <RowLabel>fix-1</RowLabel>
        </ListRow>
        <ListRow id="two" textValue="fix-2">
          <RowLabel>fix-2</RowLabel>
        </ListRow>
      </List>,
    );
    await waitFor(() =>
      expect(screen.getByRole("row", { name: "fix-1" })).toHaveAccessibleDescription("Finished"),
    );
    expect(screen.getByRole("row", { name: "fix-2" })).not.toHaveAttribute("aria-describedby");
  });

  it("a_list_whose_rows_are_still_read_is_busy_until_they_are", () => {
    // React Aria's grid drops `aria-busy`, so the family writes it (R-341, R-408).
    const folders = (busy: boolean) => (
      <List aria-label="Folders" busy={busy}>
        <ListRow id="one" textValue="one">
          <RowLabel>one</RowLabel>
        </ListRow>
      </List>
    );
    const { rerender } = render(folders(true));
    const list = screen.getByRole("grid", { name: "Folders" });
    expect(list).toHaveAttribute("aria-busy", "true");
    rerender(folders(false));
    expect(screen.getByRole("grid", { name: "Folders" })).not.toHaveAttribute("aria-busy");
  });
});

describe("a long list's filter (R164)", () => {
  function Filtered({ names }: { names: string[] }) {
    const { query, setQuery, shown, filtered } = useListFilter(names, (name) => name);
    return (
      <>
        {filtered && (
          <ListFilter
            noun={{ one: "host", many: "hosts" }}
            total={names.length}
            query={query}
            onQuery={setQuery}
          />
        )}
        <p>
          {shown.length === 0
            ? noMatchSaid({ one: "host", many: "hosts" }, query)
            : shown.join(",")}
        </p>
      </>
    );
  }

  it("is drawn from about seven items, with the total in its placeholder", async () => {
    const few = Array.from({ length: FILTERED_FROM - 1 }, (_, n) => `host-${n}.dev`);
    const { unmount } = render(<Filtered names={few} />);
    expect(screen.queryByRole("searchbox")).toBeNull();
    unmount();
    const many = Array.from({ length: 19 }, (_, n) => `host-${n}.dev`);
    render(<Filtered names={many} />);
    const box = screen.getByRole("searchbox", { name: "Filter hosts" });
    expect(box).toHaveAttribute("placeholder", "Filter 19 hosts");
    await userEvent.type(box, "HOST-1");
    expect(screen.getByText(/host-1\.dev/)).toBeInTheDocument();
    await userEvent.clear(box);
    await userEvent.type(box, "zz");
    expect(screen.getByText("No host is called “zz”.")).toBeInTheDocument();
  });
});

describe("a list a field aims at", () => {
  it("is named, says the aimed row, and runs a row on a press", async () => {
    const ran = vi.fn();
    render(
      <AimedList
        id="rows"
        aria-label="Actions"
        count={2}
        aimed={0}
        option={(at) =>
          at === 0 ? (
            <AimedOption id="a" aimed onPress={() => ran("a")}>
              <RowLabel>Open a chat</RowLabel>
            </AimedOption>
          ) : (
            <AimedOption id="b" aimed={false} unavailable onPress={() => ran("b")}>
              <RowLabel>End it</RowLabel>
            </AimedOption>
          )
        }
      />,
    );
    const list = screen.getByRole("listbox", { name: "Actions" });
    expect(list).toHaveAttribute("data-scope", "list");
    const [a, b] = within(list).getAllByRole("option");
    expect(a).toHaveAttribute("aria-selected", "true");
    expect(a).toHaveAttribute("data-aimed");
    expect(b).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(a);
    expect(ran).toHaveBeenCalledWith("a");
  });
});

describe("a row's own tooltip, menu and keys (ADR 0104, 2026-10-24)", () => {
  function Tipped() {
    return (
      <>
        <List aria-label="Memories" aria-keyshortcuts="Shift+Enter">
          <ListRow
            id="a"
            textValue="Deploys freeze on Fridays"
            tip="2026-10-10 09:12"
            menu={() => (
              <Menu aria-label="Deploys freeze on Fridays">
                <MenuItem id="open" textValue="Open">
                  <MenuWords said="Open" />
                </MenuItem>
              </Menu>
            )}
          >
            <RowLabel>Deploys freeze on Fridays</RowLabel>
          </ListRow>
          <ListRow id="b" textValue="Read the audit">
            <RowLabel>Read the audit</RowLabel>
          </ListRow>
        </List>
        <button type="button">After</button>
      </>
    );
  }
  const row = () => screen.getByRole("row", { name: "Deploys freeze on Fridays" });

  it("says the keys the list answers to", () => {
    render(<Tipped />);
    expect(screen.getByRole("grid", { name: "Memories" })).toHaveAttribute(
      "aria-keyshortcuts",
      "Shift+Enter",
    );
  });

  it("shows its tooltip at once from the keyboard, as its description, and Esc takes it down", async () => {
    render(<Tipped />);
    await userEvent.tab();
    expect(row()).toHaveFocus();
    expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
    expect(row()).toHaveAccessibleDescription("2026-10-10 09:12");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("tooltip")).toBeNull();
    // Esc was the tooltip's alone: the keyboard stays on the row.
    expect(row()).toHaveFocus();
    expect(row()).not.toHaveAttribute("aria-describedby");
  });

  it("shows its tooltip under the pointer only after the window's delay", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.hover(row());
      expect(screen.queryByRole("tooltip")).toBeNull();
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
      // It stays a moment after the pointer leaves, for the pointer to cross onto it, then goes.
      await user.unhover(row());
      expect(screen.queryByRole("tooltip")).not.toBeNull();
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_CLOSE_DELAY + 10);
      });
      expect(screen.queryByRole("tooltip")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("can be hovered: the pointer crossing onto it keeps it, and leaving it takes it down (WCAG 1.4.13, #5038)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      const tip = screen.getByRole("tooltip");
      await user.unhover(row());
      await user.hover(tip);
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_CLOSE_DELAY * 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
      // Back onto its row and off again: it stays while the pointer is on either.
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_CLOSE_DELAY * 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
      await user.hover(screen.getByRole("tooltip"));
      await user.unhover(screen.getByRole("tooltip"));
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_CLOSE_DELAY + 10);
      });
      expect(screen.queryByRole("tooltip")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("is no part of its row to a press: a click or a right-click on it does nothing of the row's (#5038)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      const tip = screen.getByRole("tooltip");
      await user.pointer({ keys: "[MouseRight]", target: tip });
      await user.click(tip);
      expect(screen.queryByRole("menu")).toBeNull();
      expect(row()).not.toHaveFocus();
    } finally {
      vi.useRealTimers();
    }
  });

  it("takes the pointer's tooltip down with Esc for good, though the pointer was on the tooltip as it went (#5038)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      await user.hover(screen.getByRole("tooltip"));
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("tooltip")).toBeNull();
      // The keyboard comes to the row and goes on to the next: no tooltip of the pointer's stays.
      await user.hover(screen.getByRole("button", { name: "After" }));
      await user.tab();
      await user.tab();
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_CLOSE_DELAY * 10);
      });
      expect(screen.getByRole("button", { name: "After" })).toHaveFocus();
      expect(screen.queryByRole("tooltip")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("comes back on the keyboard's next visit after Esc (#5038)", async () => {
    render(<Tipped />);
    await userEvent.tab();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("tooltip")).toBeNull();
    await userEvent.keyboard("{ArrowDown}");
    await userEvent.keyboard("{ArrowUp}");
    expect(row()).toHaveFocus();
    expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
  });

  it("comes back on the pointer's next rest after Esc, wherever Esc took it down (#5038)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      // The keyboard's tooltip taken down, then the pointer rests on the row.
      await user.tab();
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("tooltip")).toBeNull();
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
      // The pointer's taken down, then the pointer leaves and rests on it again.
      await user.keyboard("{Escape}");
      expect(screen.queryByRole("tooltip")).toBeNull();
      await user.unhover(row());
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps its first anchor and its element when the pointer rests on a row the keyboard opened it on (#3364)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.tab();
      const first = screen.getByRole("tooltip");
      await user.hover(row());
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      // The same element: a screen reader is not handed the tooltip a second time.
      expect(screen.getByRole("tooltip")).toBe(first);
      expect(row()).toHaveAccessibleDescription("2026-10-10 09:12");
    } finally {
      vi.useRealTimers();
    }
  });

  it("stands by the pointer, not the whole row, so a row across the window leaves it room (#3328)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      render(<Tipped />);
      // A row from the rail to the window's edge: the left panel closed.
      vi.spyOn(row(), "getBoundingClientRect").mockReturnValue(
        DOMRect.fromRect({ x: 110, y: 400, width: 914, height: 24 }),
      );
      fireEvent.pointerEnter(row(), { clientX: 200, pointerType: "mouse" });
      fireEvent.pointerMove(row(), { clientX: 300, pointerType: "mouse" });
      await act(async () => {
        vi.advanceTimersByTime(TOOLTIP_DELAY + 10);
      });
      expect(screen.getByRole("tooltip")).toHaveTextContent("2026-10-10 09:12");
      const anchor = row().querySelector<HTMLElement>('[data-part="tip-anchor"]');
      // Where the pointer rested as the delay ran out, a line with no width.
      expect(anchor?.style.left).toBe("190px");
      expect(anchor?.style.width).toBe("0px");
    } finally {
      vi.useRealTimers();
    }
  });

  it("opens its menu on a right-click, and on the menu key on its first row", async () => {
    render(<Tipped />);
    fireEvent.contextMenu(row());
    expect(
      await screen.findByRole("menu", { name: "Deploys freeze on Fridays" }),
    ).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    act(() => row().focus());
    await userEvent.keyboard("{ContextMenu}");
    const menu = await screen.findByRole("menu", { name: "Deploys freeze on Fridays" });
    await waitFor(() => expect(within(menu).getByRole("menuitem", { name: /Open/ })).toHaveFocus());
  });

  it("finds a row by typing its first letters", async () => {
    render(<Tipped />);
    await userEvent.tab();
    await userEvent.keyboard("{Escape}r");
    expect(screen.getByRole("row", { name: "Read the audit" })).toHaveFocus();
  });
});

describe("a row's look as the cascade draws it", () => {
  it("keeps a chosen row's wash under the pointer, and draws the pill on one not chosen", () => {
    const row = document.createElement("div");
    row.setAttribute("data-scope", "list");
    row.setAttribute("data-part", "root");
    expect(drawnWith(row, "background-color", { hover: true })).toBe("var(--surface-hover)");
    row.setAttribute("data-selected", "true");
    expect(drawnWith(row, "background-color", { hover: true })).toBe("var(--list-selected)");
    expect(drawnWith(row, "color", { hover: true })).toBe("var(--text-primary)");
  });

  it("draws a chosen row's edge on its start in a right-to-left window too", () => {
    const css = readFileSync(join(process.cwd(), "src/ui/list/list.css"), "utf8");
    expect(css).toMatch(
      /\[data-scope="list"\]\[data-part="root"\]\[data-selected\]:dir\(rtl\) \{\s*box-shadow: inset calc\(-1 \* var\(--focus-ring-width\)\) 0 0 var\(--list-selected-edge\);/,
    );
  });
});

/**
 * **A list that chooses by toggle** (UI.4, D13.4, D4.18): the choosing every such list gets from
 * the family. Here as units, and as plays in a real browser in `List.stories.tsx`.
 */
describe("a list that chooses by toggle (UI.4)", () => {
  /** Eight rows, the fourth never chosen (`isDisabled` under the list's selection behaviour). */
  function Chooses({
    onAction,
    onChoice,
  }: {
    onAction: (key: string) => void;
    onChoice?: (keys: Selection) => void;
  }) {
    const [chosen, setChosen] = useState<Selection>(new Set());
    return (
      <>
        <List
          aria-label="Branch folders"
          selectionMode="multiple"
          selectionBehavior="toggle"
          selectedKeys={chosen}
          onSelectionChange={(keys) => {
            onChoice?.(keys);
            setChosen(keys);
          }}
          onAction={(key) => onAction(String(key))}
        >
          {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => (
            <ListRow key={n} id={`row-${n}`} textValue={`Row ${n}`} isDisabled={n === 4}>
              {`Row ${n}`}
            </ListRow>
          ))}
        </List>
        <p role="status">{chosen === "all" ? "all" : [...chosen].join(",")}</p>
      </>
    );
  }

  const row = (n: number) => screen.getByRole("row", { name: `Row ${n}` });
  const chosenNow = () => screen.getByRole("status").textContent;
  /** ⌘ on a Mac, Ctrl elsewhere: the key that toggles a row. */
  const COMMAND = "Control";

  it("selection_change_passes_react_aria_s_value_with_its_anchor", async () => {
    const onAction = vi.fn();
    const onChoice = vi.fn();
    const user = userEvent.setup();
    render(<Chooses onAction={onAction} onChoice={onChoice} />);
    await user.keyboard(`{${COMMAND}>}`);
    await user.click(row(2));
    await user.keyboard(`{/${COMMAND}}{Shift>}`);
    await user.click(row(6));
    await user.keyboard("{/Shift}");
    const last = onChoice.mock.calls.at(-1)?.[0] as Set<string>;
    // Rows 2 to 6, the never-chosen fourth skipped: the range React Aria built from its anchor.
    expect([...last]).toEqual(["row-2", "row-3", "row-5", "row-6"]);
    // The anchor stands at row 2: a ⇧-click on row 3 takes the range back to 2 and 3.
    await user.keyboard("{Shift>}");
    await user.click(row(3));
    await user.keyboard("{/Shift}");
    expect([...(onChoice.mock.calls.at(-1)?.[0] as Set<string>)]).toEqual(["row-2", "row-3"]);
    expect(onAction).not.toHaveBeenCalled();
  });

  it("a_command_or_shift_click_with_nothing_chosen_chooses_and_does_not_act", async () => {
    const onAction = vi.fn();
    const user = userEvent.setup();
    render(<Chooses onAction={onAction} />);
    await user.keyboard(`{${COMMAND}>}`);
    await user.click(row(3));
    await user.keyboard(`{/${COMMAND}}`);
    expect(chosenNow()).toBe("row-3");
    expect(onAction).not.toHaveBeenCalled();
    // With a choice, ⌘-click toggles a second row in.
    await user.keyboard(`{${COMMAND}>}`);
    await user.click(row(7));
    await user.keyboard(`{/${COMMAND}}`);
    expect(chosenNow()).toBe("row-3,row-7");
    // Chosen none again, ⇧-click chooses exactly its row.
    await user.keyboard("{Escape}");
    expect(chosenNow()).toBe("");
    await user.keyboard("{Shift>}");
    await user.click(row(5));
    await user.keyboard("{/Shift}");
    expect(chosenNow()).toBe("row-5");
    expect(onAction).not.toHaveBeenCalled();
    // A plain click with nothing chosen still runs the row.
    await user.keyboard("{Escape}");
    await user.click(row(1));
    expect(onAction).toHaveBeenCalledWith("row-1");
  });

  it("enter_runs_the_row_s_action_while_rows_are_chosen", async () => {
    const onAction = vi.fn();
    const user = userEvent.setup();
    render(<Chooses onAction={onAction} />);
    await user.tab();
    await user.keyboard(" {ArrowDown} ");
    expect(chosenNow()).toBe("row-1,row-2");
    await user.keyboard("{ArrowDown}{Enter}");
    expect(onAction.mock.calls).toEqual([["row-3"]]);
    expect(chosenNow()).toBe("row-1,row-2");
  });

  it("a_range_skips_a_row_never_chosen_and_its_action_still_runs", async () => {
    const onAction = vi.fn();
    const user = userEvent.setup();
    render(<Chooses onAction={onAction} />);
    await user.click(row(2));
    onAction.mockClear();
    await user.keyboard(`{${COMMAND}>}`);
    await user.click(row(3));
    await user.keyboard(`{/${COMMAND}}{Shift>}`);
    await user.click(row(5));
    await user.keyboard("{/Shift}");
    expect(chosenNow()).toBe("row-3,row-5");
    // The never-chosen row says nothing of being chosen, and Enter on it runs it.
    expect(row(4)).not.toHaveAttribute("aria-selected");
    act(() => row(4).focus());
    await user.keyboard("{Enter}");
    expect(onAction.mock.calls).toEqual([["row-4"]]);
    expect(chosenNow()).toBe("row-3,row-5");
  });

  it("esc_with_rows_chosen_chooses_none_at_one_press", async () => {
    const user = userEvent.setup();
    render(<Chooses onAction={vi.fn()} />);
    await user.tab();
    await user.keyboard(" {ArrowDown} {ArrowDown} ");
    expect(chosenNow()).toBe("row-1,row-2,row-3");
    await user.keyboard("{Escape}");
    expect(chosenNow()).toBe("");
  });
});
