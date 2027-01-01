// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The dialog family's wrapper** (#2910, spec #2897): what a person reads, presses and types in a
 * dialog, and the attributes a theme's parts are keyed on (ADR 0103). The look itself (the width,
 * the fixed top, the footer always in view) is held by the stories, in a real browser
 * (`Dialog.stories.tsx`).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { useRef, useState } from "react";
import { ProjectShownProvider } from "../../projectShown";
import { Button } from "../button/Button";
import { AlertDialog, Dialog, DialogAnswers, DialogSurface } from "./Dialog";
import { Reserved } from "./Reserved";
import { ScrollBox } from "./ScrollBox";
import { Menu, MenuItem, MenuTrigger, MenuWords, Submenu } from "../menu/Menu";
import { List, ListRow } from "../list/List";
import { RowLabel } from "../list/Row";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "../table/Table";
import { Select } from "../select/Select";
import { selectNamed } from "../select/select.testkit";
import { Radio, RadioGroup } from "../choice/Radio";
import { said } from "../../a11y.testkit";
import { isTheBody, layOut, pressTab } from "./dialog.testkit";

afterEach(cleanup);
afterEach(() => vi.restoreAllMocks());

/**
 * **React Aria's dialog's half-second wait, and every frame, held** (#3603): the dialog puts the
 * keyboard on itself 500 ms after it opens when the keyboard is on nothing then, and a frame
 * drawn late (a busy run) is what left it on nothing. The test says when each comes.
 */
function holdTheDialogsWait() {
  const held: (() => void)[] = [];
  const later = globalThis.setTimeout;
  vi.spyOn(globalThis, "setTimeout").mockImplementation(((
    run: () => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    // React Aria's dialog's own, by where it is asked from: a tooltip's close waits 500 ms too.
    if (ms === 500 && new Error().stack?.includes("useDialog")) {
      held.push(run);
      return 0;
    }
    return later(run, ms, ...rest);
  }) as typeof setTimeout);
  const frames = new Map<number, FrameRequestCallback>();
  let ids = 0;
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((frame) => {
    frames.set(++ids, frame);
    return ids;
  });
  vi.spyOn(window, "cancelAnimationFrame").mockImplementation((id) => void frames.delete(id));
  return {
    drawFrame: () =>
      act(() => {
        const due = [...frames.values()];
        frames.clear();
        for (const frame of due) frame(performance.now());
      }),
    /** The dialog's half second runs out. It asks for one wait: if it ever waits otherwise,
     *  this says so. */
    halfASecond: () => {
      expect(held).toHaveLength(1);
      act(() => {
        for (const run of held.splice(0)) run();
      });
    },
  };
}

/** A dialog a button opens, as a call site writes one. */
function Opened({ main, onClosed }: { main?: () => void; onClosed?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onPress={() => setOpen(true)}>Rename</Button>
      <Dialog
        isOpen={open}
        onClose={() => setOpen(false)}
        title="Rename workspace"
        main={{
          children: "Rename",
          onPress: () => {
            main?.();
            setOpen(false);
          },
        }}
        afterClose={onClosed}
      >
        <label>
          Name
          <input />
        </label>
      </Dialog>
    </>
  );
}

describe("a dialog", () => {
  it("is a dialog named by its title, with a header, a body and a footer", () => {
    render(
      <Dialog
        onClose={() => {}}
        title="New workspace"
        subtitle="in purlis"
        main={{ children: "Create" }}
      >
        <p>What it is for.</p>
      </Dialog>,
    );
    const dialog = screen.getByRole("dialog", { name: "New workspace" });
    expect(dialog).toHaveAttribute("data-scope", "dialog");
    expect(dialog).toHaveAttribute("data-part", "root");
    expect(dialog).toHaveAttribute("data-variant", "dialog");
    expect(dialog).toHaveAttribute("data-size", "standard");
    for (const part of ["header", "title", "subtitle", "body", "footer", "actions"])
      expect(
        dialog.querySelector(`[data-scope="dialog"][data-part="${part}"]`),
        part,
      ).not.toBeNull();
    // The footer is not inside the body that scrolls: it is always in view.
    const body = dialog.querySelector('[data-part="body"]');
    expect(body?.contains(dialog.querySelector('[data-part="footer"]'))).toBe(false);
    expect(body).toHaveTextContent("What it is for.");
    // The subtitle describes it.
    expect(dialog).toHaveAccessibleDescription("in purlis");
  });

  it("takes its width from its size and its height from what it is given, never its content", () => {
    render(
      <Dialog onClose={() => {}} title="Start a chat" size="wide" height={620}>
        <p>Two panes.</p>
      </Dialog>,
    );
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveAttribute("data-size", "wide");
    expect(dialog).toHaveAttribute("data-fixed-height");
    expect(dialog.style.getPropertyValue("--dialog-height")).toBe("620px");
  });

  it("puts Cancel first and the main action last, with at most one other between", () => {
    render(
      <Dialog
        onClose={() => {}}
        title="Save changes?"
        main={{ children: "Save" }}
        alternative={{ children: "Don't save" }}
      >
        <p>Two files changed.</p>
      </Dialog>,
    );
    const actions = screen
      .getByRole("dialog")
      .querySelector('[data-part="actions"]') as HTMLElement;
    expect([...actions.querySelectorAll("button")].map((one) => one.textContent)).toEqual([
      "Cancel",
      "Don't save",
      "Save",
    ]);
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute("data-variant", "primary");
    expect(screen.getByRole("button", { name: "Save" })).toHaveAttribute(
      "data-dialog-action",
      "main",
    );
  });

  it("starts on its first field, and Enter there is its main action", async () => {
    const renamed = vi.fn();
    render(<Opened main={renamed} />);
    await userEvent.click(screen.getByRole("button", { name: "Rename" }));
    const name = screen.getByRole("textbox", { name: "Name" });
    await waitFor(() => expect(name).toHaveFocus());
    await userEvent.type(name, "steward{Enter}");
    expect(renamed).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes on Escape, and hands the keyboard back to what opened it", async () => {
    const closed = vi.fn();
    render(<Opened onClosed={closed} />);
    const opener = screen.getByRole("button", { name: "Rename" });
    await userEvent.click(opener);
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(opener).toHaveFocus());
    await waitFor(() => expect(closed).toHaveBeenCalledTimes(1));
  });

  it("closes from Cancel", async () => {
    const closed = vi.fn();
    render(
      <Dialog onClose={closed} title="About">
        <p>purlis</p>
      </Dialog>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(closed).toHaveBeenCalledTimes(1);
  });

  it("never finds an act that cannot be taken back with Return", async () => {
    const deleted = vi.fn();
    render(
      <Dialog
        onClose={() => {}}
        title="Delete vault?"
        main={{ children: "Delete", variant: "danger", onPress: deleted }}
      >
        <label>
          Type its name
          <input />
        </label>
      </Dialog>,
    );
    const field = screen.getByRole("textbox");
    await waitFor(() => expect(field).toHaveFocus());
    await userEvent.type(field, "keys{Enter}");
    expect(deleted).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(deleted).toHaveBeenCalledTimes(1);
  });

  it("never finds an answer that grants with Return, from a field or a checkbox", async () => {
    const granted = vi.fn();
    render(
      <Dialog
        onClose={() => {}}
        title="Trust this extension?"
        main={{ children: "Trust it", variant: "grants", onPress: granted }}
      >
        <label>
          A note
          <input />
        </label>
        <label>
          <input type="checkbox" />
          Remember
        </label>
      </Dialog>,
    );
    const field = screen.getByRole("textbox");
    await waitFor(() => expect(field).toHaveFocus());
    await userEvent.type(field, "keys{Enter}");
    const remember = screen.getByRole("checkbox");
    act(() => remember.focus());
    await userEvent.keyboard("{Enter}");
    expect(granted).not.toHaveBeenCalled();
    const grant = screen.getByRole("button", { name: /Trust it/ });
    expect(grant).toHaveAttribute("type", "button");
    await userEvent.click(grant);
    expect(granted).toHaveBeenCalledTimes(1);
  });

  it("never starts on an answer that grants, even asked to (#2980)", async () => {
    render(
      <Dialog
        onClose={() => {}}
        title="Open project?"
        initialFocus="main"
        main={{ children: "Open project", variant: "grants" }}
      >
        <p>It runs its own hooks.</p>
      </Dialog>,
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus());
    // Reached and pressed on purpose, as any answer is.
    await userEvent.tab();
    expect(screen.getByRole("button", { name: /Open project/ })).toHaveFocus();
  });

  it("closes one layer with Escape: a menu open in it first, then the dialog", async () => {
    const closed = vi.fn();
    render(
      <Dialog onClose={closed} title="Workspace">
        <MenuTrigger>
          <Button>More</Button>
          <Menu aria-label="More">
            <MenuItem id="rename" textValue="Rename">
              <MenuWords said="Rename" />
            </MenuItem>
          </Menu>
        </MenuTrigger>
      </Dialog>,
    );
    const more = screen.getByRole("button", { name: "More" });
    await waitFor(() => expect(more).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(closed).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Workspace" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(closed).toHaveBeenCalledTimes(1);
  });

  // #3603: React Aria's dialog puts the keyboard on itself 500 ms after it opens when the keyboard
  // is on nothing then (a screen reader's workaround), and a menu's own hand-back waits a frame.
  // A frame drawn late, as in a busy run, let that take the keyboard the menu had just given up.
  it("gives the keyboard back to a menu's trigger as the menu goes, however late the next frame", async () => {
    const wait = holdTheDialogsWait();
    try {
      render(
        <Dialog onClose={() => {}} title="Workspace">
          <MenuTrigger>
            <Button>More</Button>
            <Menu aria-label="More">
              <MenuItem id="rename" textValue="Rename">
                <MenuWords said="Rename" />
              </MenuItem>
            </Menu>
          </MenuTrigger>
        </Dialog>,
      );
      const more = screen.getByRole("button", { name: "More" });
      await wait.drawFrame();
      expect(more).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      await wait.drawFrame();
      expect(screen.getByRole("menuitem", { name: "Rename" })).toHaveFocus();
      await userEvent.keyboard("{Escape}");
      expect(screen.queryByRole("menu")).toBeNull();
      // Half a second after the dialog opened, and still no frame drawn.
      wait.halfASecond();
      await wait.drawFrame();
      expect(more).toHaveFocus();
    } finally {
      vi.restoreAllMocks();
    }
  });

  // #3642: a submenu is drawn into its root menu's wrapper, beside the root's surface and not in
  // it, and a row picked in it takes the whole menu away in one commit.
  it("gives the keyboard back to a menu's trigger as a row picked in its submenu takes it away, however late the next frame", async () => {
    const wait = holdTheDialogsWait();
    const chose = vi.fn();
    try {
      render(
        <Dialog onClose={() => {}} title="Workspace">
          <MenuTrigger>
            <Button>More</Button>
            <Menu aria-label="More">
              <Submenu
                row={<MenuItem textValue="Open">Open</MenuItem>}
                aria-label="Open"
                onAction={(key) => chose(key)}
              >
                <MenuItem id="activity" textValue="Activity">
                  <MenuWords said="Activity" />
                </MenuItem>
              </Submenu>
            </Menu>
          </MenuTrigger>
        </Dialog>,
      );
      const more = screen.getByRole("button", { name: "More" });
      await wait.drawFrame();
      expect(more).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      await wait.drawFrame();
      expect(screen.getByRole("menuitem", { name: "Open" })).toHaveFocus();
      await userEvent.keyboard("{ArrowRight}");
      await wait.drawFrame();
      expect(screen.getByRole("menuitem", { name: "Activity" })).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      expect(chose).toHaveBeenCalledWith("activity");
      expect(screen.queryByRole("menu")).toBeNull();
      // At once, before the dialog's half second and before any frame.
      expect(more).toHaveFocus();
      wait.halfASecond();
      await wait.drawFrame();
      expect(more).toHaveFocus();
    } finally {
      vi.restoreAllMocks();
    }
  });

  // #3642: a list's row takes the hand-back itself (React Aria's collection stops the restore
  // event) and focuses the row on a render of its own, a task later.
  it("gives the keyboard back to a list's row the moment the menu opened on it goes, before the list draws again", async () => {
    const wait = holdTheDialogsWait();
    try {
      render(
        <Dialog onClose={() => {}} title="Workspace">
          <List aria-label="Memories">
            <ListRow
              id="a"
              textValue="Deploys freeze on Fridays"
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
          </List>
        </Dialog>,
      );
      await wait.drawFrame();
      const row = screen.getByRole("row", { name: "Deploys freeze on Fridays" });
      act(() => row.focus());
      await userEvent.keyboard("{ContextMenu}");
      await wait.drawFrame();
      await waitFor(() => expect(screen.getByRole("menuitem", { name: "Open" })).toHaveFocus());
      // Escape, and only the microtasks of the commit that takes the menu away: the moment it
      // goes, before the collection draws again, a task later.
      const key = { key: "Escape", code: "Escape", bubbles: true, cancelable: true };
      const on = document.activeElement as HTMLElement;
      on.dispatchEvent(new KeyboardEvent("keydown", key));
      for (let tick = 0; tick < 10; tick++) await Promise.resolve();
      expect(screen.queryByRole("menu")).toBeNull();
      expect(row).toHaveFocus();
      // The dialog's half second runs out there, and finds the keyboard placed.
      wait.halfASecond();
      await act(async () => {
        on.dispatchEvent(new KeyboardEvent("keyup", key));
      });
      await wait.drawFrame();
      expect(row).toHaveFocus();
    } finally {
      vi.restoreAllMocks();
    }
  });

  /** A table in a dialog whose one row has its ⋯ menu, open and holding the keyboard. */
  async function aRowsMenuOpenInATable(wait: ReturnType<typeof holdTheDialogsWait>) {
    render(
      <Dialog onClose={() => {}} title="Workspace">
        <Table aria-label="Personas" rowMenus>
          <TableHeader>
            <TableColumn id="persona" isRowHeader>
              Persona
            </TableColumn>
          </TableHeader>
          <TableBody>
            <TableRow
              id="steward"
              textValue="steward"
              menu={() => (
                <Menu aria-label="steward">
                  <MenuItem id="confirm" textValue="Confirm">
                    <MenuWords said="Confirm" />
                  </MenuItem>
                </Menu>
              )}
            >
              <TableCell>steward</TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </Dialog>,
    );
    await wait.drawFrame();
    const more = screen.getByRole("button", { name: "More for steward" });
    // Reached as a person reaches it: the row, then along it to its end.
    act(() => screen.getByRole("row", { name: (said) => said.startsWith("steward") }).focus());
    await userEvent.keyboard("{ArrowRight}{ArrowRight}");
    await waitFor(() => expect(more).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    await wait.drawFrame();
    await waitFor(() => expect(screen.getByRole("menuitem", { name: "Confirm" })).toHaveFocus());
    console.log(
      "DBG",
      more.getAttribute("aria-expanded"),
      more.closest("tr")?.hasAttribute("data-open"),
    );
    return more;
  }

  /** Escape on the menu, and only the microtasks of the commit that takes it away. */
  async function escapeToTheMomentItGoes() {
    const key = { key: "Escape", code: "Escape", bubbles: true, cancelable: true };
    const on = document.activeElement as HTMLElement;
    on.dispatchEvent(new KeyboardEvent("keydown", key));
    for (let tick = 0; tick < 10; tick++) await Promise.resolve();
    expect(screen.queryByRole("menu")).toBeNull();
    return () => act(async () => void on.dispatchEvent(new KeyboardEvent("keyup", key)));
  }

  // #3642: the ⋯ is in a cell of the row, and the table stops the restore event for it as it does
  // for the row; the ⋯ carries no key of its own, and stands in its row's.
  it("gives the keyboard back to a table row's ⋯ the moment its menu goes, before the table draws again", async () => {
    const wait = holdTheDialogsWait();
    try {
      const more = await aRowsMenuOpenInATable(wait);
      const release = await escapeToTheMomentItGoes();
      expect(more).toHaveFocus();
      wait.halfASecond();
      await release();
      await wait.drawFrame();
      expect(more).toHaveFocus();
    } finally {
      vi.restoreAllMocks();
    }
  });

  // A collection that draws another item into a row's element while its menu is up (a
  // virtualized one reuses it) is left to send the keyboard to the item it means.
  it("leaves the hand-back to the table when the ⋯'s row has since been drawn another item", async () => {
    const wait = holdTheDialogsWait();
    try {
      const more = await aRowsMenuOpenInATable(wait);
      more.closest("[data-key]")?.setAttribute("data-key", "reviewer");
      await escapeToTheMomentItGoes();
      expect(more).not.toHaveFocus();
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("closes one layer with Escape: a select's list open in it first, then the dialog", async () => {
    const closed = vi.fn();
    render(
      <Dialog onClose={closed} title="New workspace">
        <Select
          aria-label="Kind"
          value="code"
          options={[
            { value: "code", label: "Code" },
            { value: "notes", label: "Notes" },
          ]}
          onValueChange={() => {}}
        />
      </Dialog>,
    );
    const kind = selectNamed("Kind");
    await waitFor(() => expect(kind).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(closed).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(closed).toHaveBeenCalledTimes(1);
  });

  it("starts where it is told", async () => {
    function Told() {
      const there = useRef<HTMLButtonElement>(null);
      return (
        <Dialog
          onClose={() => {}}
          title="Close chat?"
          initialFocus={there}
          main={{ children: "Close", ref: there }}
        >
          <input aria-label="Not here" />
        </Dialog>
      );
    }
    render(<Told />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Close" })).toHaveFocus());
  });

  // **A radio group is one Tab stop** (#6093, `theRadiosStop` in `tabOrder.ts`). React Aria
  // takes a radio it does not hold out of the order (`tabindex="-1"`) once one is chosen, but
  // while none is it leaves every one at 0: the family's own rule is then all that makes the
  // group one stop, its first radio, from before it and from after it.
  it("stops once on a radio group with nothing chosen, on its first radio, by Tab and by Shift+Tab", async () => {
    render(
      <Dialog onClose={() => {}} title="Start a chat" main={{ children: "Start" }}>
        <label>
          Title
          <input />
        </label>
        <RadioGroup aria-label="Harness">
          <Radio value="claude">claude</Radio>
          <Radio value="codex">codex</Radio>
          <Radio value="gemini">gemini</Radio>
        </RadioGroup>
      </Dialog>,
    );
    const title = screen.getByRole("textbox", { name: "Title" });
    await waitFor(() => expect(title).toHaveFocus());
    const walked: string[] = [];
    for (let press = 0; press < 4; press += 1) {
      pressTab();
      walked.push(said(document.activeElement as Element));
    }
    expect(walked).toEqual([
      'radio "claude"',
      'button "Cancel"',
      'button "Start"',
      'input "Title"',
    ]);
    const back: string[] = [];
    for (let press = 0; press < 3; press += 1) {
      pressTab(true);
      back.push(said(document.activeElement as Element));
    }
    expect(back).toEqual(['button "Start"', 'button "Cancel"', 'radio "claude"']);
  });

  // **A native group with one chosen stops on that one** (#6093, `theRadiosStop`): React Aria's
  // radios never reach this, as they take the others out of the order themselves, so a group of
  // plain radios, which the engine alone would walk one by one, says what the family does.
  it("stops once on a group of native radios, on the one chosen, by Tab and by Shift+Tab", async () => {
    render(
      <Dialog onClose={() => {}} title="Start a chat" main={{ children: "Start" }}>
        <label>
          Title
          <input />
        </label>
        <fieldset>
          <legend>Harness</legend>
          <label>
            <input type="radio" name="harness" value="claude" />
            claude
          </label>
          <label>
            <input type="radio" name="harness" value="codex" defaultChecked />
            codex
          </label>
          <label>
            <input type="radio" name="harness" value="gemini" />
            gemini
          </label>
        </fieldset>
      </Dialog>,
    );
    const title = screen.getByRole("textbox", { name: "Title" });
    await waitFor(() => expect(title).toHaveFocus());
    const codex = screen.getByRole("radio", { name: "codex" });
    pressTab();
    expect(codex).toHaveFocus();
    pressTab();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    pressTab(true);
    expect(codex).toHaveFocus();
    pressTab(true);
    expect(title).toHaveFocus();
  });

  it("is drawn only while its project is in front", () => {
    render(
      <ProjectShownProvider value={false}>
        <Dialog onClose={() => {}} title="Delete persona steward?">
          <p>drawn by a project behind the one in front</p>
        </Dialog>
      </ProjectShownProvider>,
    );
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.body).not.toHaveTextContent("drawn by a project behind");
  });

  it("says so when it is opened over another dialog: no dialog opens another", () => {
    const said = vi.spyOn(console, "error").mockImplementation(() => {});
    render(
      <>
        <Dialog onClose={() => {}} title="Extensions">
          <p>One</p>
        </Dialog>
        <Dialog onClose={() => {}} title="Approve extension">
          <p>Two</p>
        </Dialog>
      </>,
    );
    expect(said).toHaveBeenCalledWith(expect.stringContaining("no dialog opens another"));
    said.mockRestore();
  });
});

/**
 * **A main action made unavailable by hand** (#9835): a busy answer is `aria-disabled`, never
 * disabled, so the keyboard stays on it for a refusal. The dialog presses it no more than the
 * button does: not from Return in a field, not from a submit that reaches the form however it
 * came, not from ⌘⏎.
 */
describe("a main action made unavailable by hand", () => {
  const formOf = (field: HTMLElement) => {
    const form = field.closest("form");
    if (form === null) throw new Error("the field is in no form");
    return form;
  };
  const chord = (on: Element) => {
    const mac = navigator.platform.startsWith("Mac");
    act(() => {
      fireEvent.keyDown(on, { key: "Enter", metaKey: mac, ctrlKey: !mac });
    });
  };

  it("is not pressed by Return in a field, nor by a submit of the dialog's form", async () => {
    const saved = vi.fn();
    render(
      <Dialog
        onClose={() => {}}
        title="Rename workspace"
        main={{ children: "Rename", "aria-disabled": true, "aria-busy": true, onPress: saved }}
      >
        <label>
          Name
          <input />
        </label>
      </Dialog>,
    );
    const field = screen.getByRole("textbox", { name: "Name" });
    await waitFor(() => expect(field).toHaveFocus());
    await userEvent.type(field, "steward{Enter}");
    fireEvent.submit(formOf(field));
    expect(saved).not.toHaveBeenCalled();
  });

  it("is not pressed by ⌘⏎, though it says ⌘⏎ presses it", async () => {
    const asked = vi.fn();
    render(
      <Dialog
        onClose={() => {}}
        title="Ask a persona"
        main={{
          children: "Ask",
          byReturn: false,
          byChord: true,
          "aria-disabled": true,
          "aria-busy": true,
          onPress: asked,
        }}
      >
        <label>
          Question
          <textarea />
        </label>
      </Dialog>,
    );
    const field = screen.getByRole("textbox", { name: "Question" });
    await waitFor(() => expect(field).toHaveFocus());
    chord(field);
    expect(asked).not.toHaveBeenCalled();
  });

  it("is not pressed from answers drawn inside the body, by Return or a submit", async () => {
    const sent = vi.fn();
    render(
      <Dialog onClose={() => {}} title="Sign in">
        <label>
          Code
          <input />
        </label>
        <DialogAnswers
          main={{ children: "Send", "aria-disabled": true, "aria-busy": true, onPress: sent }}
        />
      </Dialog>,
    );
    const field = screen.getByRole("textbox", { name: "Code" });
    await waitFor(() => expect(field).toHaveFocus());
    await userEvent.type(field, "1234{Enter}");
    fireEvent.submit(formOf(field));
    expect(sent).not.toHaveBeenCalled();
  });

  it("is pressed by each of them again once it is available", async () => {
    const asked = vi.fn();
    const { rerender } = render(
      <Dialog
        onClose={() => {}}
        title="Ask a persona"
        main={{ children: "Ask", byChord: true, "aria-disabled": true, onPress: asked }}
      >
        <label>
          Question
          <input />
        </label>
      </Dialog>,
    );
    rerender(
      <Dialog
        onClose={() => {}}
        title="Ask a persona"
        main={{ children: "Ask", byChord: true, "aria-disabled": undefined, onPress: asked }}
      >
        <label>
          Question
          <input />
        </label>
      </Dialog>,
    );
    const field = screen.getByRole("textbox", { name: "Question" });
    await waitFor(() => expect(field).toHaveFocus());
    fireEvent.submit(formOf(field));
    chord(field);
    expect(asked).toHaveBeenCalledTimes(2);
  });

  it("says what it is doing in a live line while it works, and nothing before (#9850)", async () => {
    function Opening() {
      const [busy, setBusy] = useState(false);
      return (
        <Dialog
          onClose={() => {}}
          title="Open a link to example.com?"
          main={{
            children: "Open",
            working: "Opening the link…",
            "aria-disabled": busy || undefined,
            "aria-busy": busy,
            onPress: () => setBusy(true),
          }}
        />
      );
    }
    render(<Opening />);
    const open = await screen.findByRole("button", { name: "Open" });
    const line = screen.getByRole("dialog").querySelector('[aria-live="polite"]');
    expect(line).not.toBeNull();
    expect(line).toHaveTextContent("");
    await userEvent.click(open);
    await waitFor(() => expect(line).toHaveTextContent("Opening the link…"));
    // Its words never reach the button itself: a prop of the dialog's, not of the button's.
    expect(open).not.toHaveAttribute("working");
    expect(open).toHaveAccessibleName("Open");
  });
});

describe("an alert dialog", () => {
  it("is an alert dialog that starts on the safe answer", async () => {
    render(
      <AlertDialog
        onClose={() => {}}
        title="Delete persona steward?"
        description="Its memory goes with it."
        main={{ children: "Delete", variant: "danger" }}
      />,
    );
    const alert = screen.getByRole("alertdialog", { name: "Delete persona steward?" });
    expect(alert).toHaveAttribute("data-variant", "alert");
    expect(alert).toHaveAccessibleDescription("Its memory goes with it.");
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus());
  });

  it("starts on itself, never on its main action, while its Cancel cannot be pressed", async () => {
    render(
      <AlertDialog
        onClose={() => {}}
        title="Delete persona steward?"
        description="Its memory goes with it."
        cancel={{ isDisabled: true }}
        main={{ children: "Delete", variant: "danger" }}
      />,
    );
    const alert = screen.getByRole("alertdialog", { name: "Delete persona steward?" });
    await waitFor(() => expect(alert).toHaveFocus());
    expect(screen.getByRole("button", { name: "Delete" })).not.toHaveFocus();
  });

  it("takes Enter on its safe answer as that answer", async () => {
    const closed = vi.fn();
    const deleted = vi.fn();
    render(
      <AlertDialog
        onClose={closed}
        title="Delete persona steward?"
        description="Its memory goes with it."
        main={{ children: "Delete", variant: "danger", onPress: deleted }}
      />,
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    expect(closed).toHaveBeenCalledTimes(1);
    expect(deleted).not.toHaveBeenCalled();
  });
});

describe("a dialog's surface", () => {
  it("is a dialog named by its label, with no header or footer of the family's", async () => {
    const closed = vi.fn();
    render(
      <DialogSurface onClose={closed} aria-label="Command palette" className="palette">
        <input aria-label="Run an action" />
      </DialogSurface>,
    );
    const surface = screen.getByRole("dialog", { name: "Command palette" });
    expect(surface).toHaveClass("palette");
    expect(surface.querySelector('[data-part="footer"]')).toBeNull();
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    expect(closed).toHaveBeenCalledTimes(1);
  });

  // **Not modal, as VS Code's palette is** (the operator's ruling of 2026-11-04, #4351): the
  // window behind it is never made inert, so taking that away as it closes restyles nothing.
  it("leaves the window behind it reachable: not inert, not hidden", async () => {
    render(
      <>
        <main data-testid="window">
          <button type="button">Behind</button>
        </main>
        <DialogSurface onClose={() => {}} aria-label="Command palette" className="palette">
          <input aria-label="Run an action" />
        </DialogSurface>
      </>,
    );
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
    const behind = screen.getByTestId("window");
    expect(behind.closest("[inert]")).toBeNull();
    expect(behind.closest('[aria-hidden="true"]')).toBeNull();
    expect(screen.getByRole("dialog")).not.toHaveAttribute("aria-modal", "true");
  });

  // **One focus scope holds it** (#6093): the one React Aria's `Overlay` draws, which contains
  // because the dialog in it asks it to (`useDialog`). Each press must be taken by a scope, round
  // from either end, and never left to the engine, which would go on to Behind.
  it("keeps the keyboard in itself on Tab and Shift+Tab, round from either end", async () => {
    render(
      <>
        <button type="button">Behind</button>
        <DialogSurface onClose={() => {}} aria-label="Command palette" className="palette">
          <input aria-label="Run an action" />
          <button type="button">Inside</button>
        </DialogSurface>
      </>,
    );
    const box = screen.getByRole("textbox");
    const inside = screen.getByRole("button", { name: "Inside" });
    await waitFor(() => expect(box).toHaveFocus());
    pressTab(false, "the focus scope");
    expect(inside).toHaveFocus();
    pressTab(false, "the focus scope");
    expect(box).toHaveFocus();
    pressTab(true, "the focus scope");
    expect(inside).toHaveFocus();
    pressTab(true, "the focus scope");
    expect(box).toHaveFocus();
    expect(document.querySelectorAll("[data-focus-scope-start]")).toHaveLength(1);
  });

  it("fades in as it opens, as the family's modals do", async () => {
    render(
      <DialogSurface onClose={() => {}} aria-label="Command palette" className="palette">
        <input aria-label="Run an action" />
      </DialogSurface>,
    );
    const surface = await screen.findByRole("dialog", { name: "Command palette" });
    expect(surface.closest('[data-part="scrim"]')).toHaveAttribute("data-entering");
  });

  it("closes on a press outside it", async () => {
    const closed = vi.fn();
    render(
      <>
        <button type="button">Behind</button>
        <DialogSurface onClose={closed} aria-label="Command palette" className="palette">
          <input aria-label="Run an action" />
        </DialogSurface>
      </>,
    );
    await waitFor(() => expect(screen.getByRole("textbox")).toHaveFocus());
    const scrim = screen.getByRole("dialog").closest('[data-part="scrim"]');
    await userEvent.click(scrim as Element);
    expect(closed).toHaveBeenCalledTimes(1);
  });
});

describe("text that changes with a choice", () => {
  it("reserves the room of every text it can show, and says only the one it shows", () => {
    render(
      <Button>
        <Reserved texts={["Create workspace", "Creating…"]}>Creating…</Reserved>
      </Button>,
    );
    const button = screen.getByRole("button");
    expect(button).toHaveAccessibleName("Creating…");
    // Both are laid out, so the button is as wide as the wider; only one is seen, heard and
    // found by its text.
    expect(button).toHaveTextContent(/^Creating…$/);
    const kept = button.querySelector('[data-scope="reserved"][data-part="kept"]');
    expect(kept).toHaveAttribute("data-text", "Create workspace");
    expect(kept).toHaveAttribute("aria-hidden", "true");
  });

  it("reserves its room in a block too", () => {
    const { container } = render(
      <Reserved
        as="div"
        texts={["Billed to Claude.", "Billed to whatever opencode is signed in with."]}
      >
        Billed to Claude.
      </Reserved>,
    );
    expect(container.querySelector("div[data-scope='reserved']")).not.toBeNull();
  });
});

describe("a dialog opened twice", () => {
  it("opens again after it closed, with nothing said about nesting", async () => {
    const said = vi.spyOn(console, "error").mockImplementation(() => {});
    render(<Opened />);
    await userEvent.click(screen.getByRole("button", { name: "Rename" }));
    await userEvent.keyboard("{Escape}");
    await act(async () => {});
    await userEvent.click(screen.getByRole("button", { name: "Rename" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(said).not.toHaveBeenCalledWith(expect.stringContaining("no dialog opens another"));
    said.mockRestore();
  });
});

describe("a dialog's close", () => {
  it("calls the afterClose it was last drawn with, not the one it opened with", async () => {
    const first = vi.fn();
    const last = vi.fn();
    const { rerender, unmount } = render(
      <Dialog onClose={() => {}} afterClose={first} title="Rename workspace" />,
    );
    rerender(<Dialog onClose={() => {}} afterClose={last} title="Rename workspace" />);
    unmount();
    await act(async () => {});
    expect(first).not.toHaveBeenCalled();
    expect(last).toHaveBeenCalledOnce();
  });
});

describe("a dialog closed as its window goes", () => {
  // The window's `document` can go before a close's last step runs: a test's environment taken
  // down, a webview torn down. What the close still does uses the document the dialog was drawn
  // in, never the global one.
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("lets React Aria's return go after it held it, with the global document gone", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { unmount } = render(
      <Dialog onClose={() => {}} returnFocus={() => false} title="Start a chat">
        <p>A chat.</p>
      </Dialog>,
    );
    unmount();
    // The close's microtask: the keyboard is not handed back, and React Aria's return is held.
    await act(async () => {});
    vi.stubGlobal("document", undefined);
    expect(() => vi.advanceTimersByTime(100)).not.toThrow();
  });

  it("hands the keyboard back and calls afterClose, with the global document gone", async () => {
    const closed = vi.fn();
    const { unmount } = render(
      <Dialog onClose={() => {}} afterClose={closed} title="Rename workspace">
        <p>A name.</p>
      </Dialog>,
    );
    unmount();
    // Gone before the close's microtask runs.
    vi.stubGlobal("document", undefined);
    vi.stubGlobal("HTMLElement", undefined);
    await Promise.resolve();
    await Promise.resolve();
    vi.unstubAllGlobals();
    expect(closed).toHaveBeenCalledOnce();
  });
});

/** What Tab stops at on its way once round the dialog, from what has the keyboard. */
function walk(): string[] {
  const from = document.activeElement;
  const stops: string[] = [];
  do {
    pressTab();
    stops.push(said(document.activeElement as Element));
  } while (document.activeElement !== from && stops.length < 12);
  return stops;
}

describe.each([
  ["a dialog", Dialog],
  ["an alert dialog", AlertDialog],
] as const)("%s whose body scrolls (#11105)", (_, Kind) => {
  const asked = (more = {}) => (
    <Kind
      onClose={() => {}}
      title="Delete workspace writing?"
      description="Every chat in it ends."
      main={{ children: "Delete" }}
      {...more}
    />
  );
  const cancel = () => screen.getByRole("button", { name: "Cancel" });

  it("has its body as a stop before the answers, named by its title, and opens as one that fits", async () => {
    layOut(isTheBody);
    render(asked());
    await waitFor(() => expect(cancel()).toHaveFocus());
    expect(walk()).toEqual([
      'button "Delete"',
      'group "Delete workspace writing?"',
      'button "Cancel"',
    ]);
  });

  it("has no such stop while its body fits", async () => {
    layOut(() => false);
    render(asked());
    await waitFor(() => expect(cancel()).toHaveFocus());
    expect(walk()).toEqual(['button "Delete"', 'button "Cancel"']);
  });

  it("answers nothing with Return on its body or a box in it, though Return in a field is its main action", async () => {
    layOut((element) => isTheBody(element) || element.dataset.testid === "box");
    const answered = vi.fn();
    render(
      asked({
        onClose: answered,
        main: { children: "Delete", onPress: answered },
        children: (
          <ScrollBox aria-label="What goes" data-testid="box">
            Many lines
          </ScrollBox>
        ),
      }),
    );
    await waitFor(() => expect(cancel()).toHaveFocus());
    pressTab(true);
    expect(said(document.activeElement as Element)).toBe('group "What goes"');
    await userEvent.keyboard("{Enter}");
    pressTab(true);
    expect(said(document.activeElement as Element)).toBe('group "Delete workspace writing?"');
    await userEvent.keyboard("{Enter}");
    expect(answered).not.toHaveBeenCalled();
  });

  it("keeps the keyboard, on itself, when its body comes to fit with the keyboard on it", async () => {
    layOut(isTheBody);
    const { rerender } = render(asked({ children: "A long list" }));
    await waitFor(() => expect(cancel()).toHaveFocus());
    pressTab(true);
    layOut(() => false);
    rerender(asked({ children: "A short list" }));
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-part", "root"));
    expect(walk().slice(0, 2)).toEqual(['button "Cancel"', 'button "Delete"']);
  });

  it("has a box in it that scrolls by itself as a stop too, and one that fits as none", async () => {
    layOut((element) => element.dataset.testid === "long");
    render(
      asked({
        children: (
          <>
            <ScrollBox aria-label="What goes" data-testid="long">
              Many lines
            </ScrollBox>
            <ScrollBox aria-label="What stays">One line</ScrollBox>
          </>
        ),
      }),
    );
    await waitFor(() => expect(cancel()).toHaveFocus());
    expect(walk()).toEqual(['button "Delete"', 'group "What goes"', 'button "Cancel"']);
    expect(screen.queryByRole("group", { name: "What stays" })).toBeNull();
  });

  it("goes on from something in its body that is no stop, and back from it to the body", async () => {
    layOut(isTheBody);
    render(
      asked({
        children: (
          <>
            <Button>Before</Button>
            <p tabIndex={-1}>Said now</p>
            <Button>After</Button>
          </>
        ),
      }),
    );
    screen.getByText("Said now").focus();
    pressTab();
    expect(said(document.activeElement as Element)).toBe('button "After"');
    screen.getByText("Said now").focus();
    pressTab(true);
    expect(said(document.activeElement as Element)).toBe('button "Before"');
    pressTab(true);
    expect(said(document.activeElement as Element)).toBe('group "Delete workspace writing?"');
  });

  it("is described by what in its body says what else is lost, after what describes it", () => {
    render(
      asked({
        alsoDescribedBy: ["lost", false],
        children: <p id="lost">Two unpushed commits go with it.</p>,
      }),
    );
    expect(
      document.querySelector('[data-scope="dialog"][data-part="root"]'),
    ).toHaveAccessibleDescription("Every chat in it ends. Two unpushed commits go with it.");
  });
});

describe("a dialog that starts on the first thing it holds", () => {
  it("starts on it, never on the body that scrolls it", async () => {
    layOut(isTheBody);
    render(
      <Dialog onClose={() => {}} title="Workspace">
        <Button>More</Button>
      </Dialog>,
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "More" })).toHaveFocus());
  });
});
