// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The dialog family** (#2910): a form, a question, a dialog whose body is longer than the
 * window, a list beside its details, and text that changes with a choice. Each is drawn, held to
 * axe, walked by the keyboard, and compared with its baseline in Chromium and WebKit
 * (`docs/component-stories.md`). Every picture is of the page, a dialog being drawn over it, and of
 * the dialog open: a story that answers it takes its picture first (`pictureNow`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type ReactNode } from "react";
import { expect, waitFor, within } from "storybook/test";
import {
  SHORT_WINDOW,
  SHORTEST_WINDOW,
  expectAnchored,
  expectFocusInSight,
  inAWindow,
  keysOnTheEnginesKeyboard,
  pictureNow,
  untilFocused,
} from "../../stories.testkit";
import { Menu, MenuItem, MenuTrigger, MenuWords } from "../menu/Menu";
import { Button } from "../button/Button";
import { TextField } from "../field/Field";
import { AlertDialog, Dialog, type DialogSize } from "./Dialog";
import { ListFilter, noMatchSaid, useListFilter } from "../list/ListFilter";
import { Reserved } from "./Reserved";
import { ScrollBox } from "./ScrollBox";

/** What a person reads after answering: which answer was taken, in words. */
function Said({ said }: { said: string }) {
  return (
    <p role="status" style={{ margin: 0 }}>
      {said}
    </p>
  );
}

/** A dialog that opens from a button and says, once it is gone, how it was answered. */
function Opened({
  label,
  children,
}: {
  label: string;
  children: (close: (said: string) => void) => ReactNode;
}) {
  const [open, setOpen] = useState(true);
  const [said, setSaid] = useState("Not answered yet");
  const close = (how: string) => {
    setSaid(how);
    setOpen(false);
  };
  return (
    <div style={{ display: "grid", gap: "var(--space-3)", justifyItems: "start" }}>
      <Button onPress={() => setOpen(true)}>{label}</Button>
      <Said said={said} />
      {open && children(close)}
    </div>
  );
}

/** A box labelled for what it holds. */
function Box({ label }: { label: string }) {
  const [value, setValue] = useState("");
  return (
    <div style={{ marginBlockEnd: "var(--space-5)" }}>
      <TextField label={label} value={value} onChange={setValue} />
    </div>
  );
}

function Form({ size = "standard" }: { size?: DialogSize }) {
  return (
    <Opened label="New workspace">
      {(close) => (
        <Dialog
          size={size}
          onClose={() => close("Cancelled")}
          title="New workspace"
          subtitle="in smart-ide"
          main={{ children: "Create workspace", onPress: () => close("Created") }}
        >
          <Box label="Name" />
        </Dialog>
      )}
    </Opened>
  );
}

const meta = {
  component: Form,
  parameters: { screenshot: "page" },
} satisfies Meta<typeof Form>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The answers, in their places: Cancel first, the main action last. */
async function answersInPlace(dialog: HTMLElement, names: string[]) {
  const row = dialog.querySelector('[data-scope="dialog"][data-part="actions"]');
  const buttons = [...(row?.querySelectorAll("button") ?? [])];
  for (const [at, name] of names.entries()) await expect(buttons[at]).toHaveAccessibleName(name);
  await expect(buttons).toHaveLength(names.length);
}

/**
 * **A form**: it starts on its field, ⏎ there is its main action, Tab goes round its answers and
 * back, and the focus is always in sight.
 */
export const AForm: Story = {
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "New workspace" });
    await answersInPlace(dialog, ["Cancel", "Create workspace"]);
    const name = page.getByRole("textbox", { name: "Name" });
    await untilFocused(() => name, "New workspace: the keyboard starts in Name");
    expectFocusInSight();
    await pictureNow();
    await userEvent.tab();
    await expect(page.getByRole("button", { name: "Cancel" })).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(page.getByRole("button", { name: "Create workspace" })).toHaveFocus();
    expectFocusInSight();
    // The keyboard stays in the dialog: past its last answer is its first field.
    await userEvent.tab();
    await expect(name).toHaveFocus();
    await userEvent.type(name, "docs{Enter}");
    await waitFor(() =>
      expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Created"),
    );
    await expect(page.queryByRole("dialog")).toBeNull();
  },
};

/** **Esc closes it**, and the keyboard goes back to what had it. */
export const EscapeCloses: Story = {
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    await page.findByRole("dialog", { name: "New workspace" });
    await untilFocused(
      () => page.getByRole("textbox", { name: "Name" }),
      "New workspace: the keyboard starts in Name",
    );
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Cancelled"),
    );
    await expect(page.queryByRole("dialog")).toBeNull();
  },
};

/** A reply to an ask, as the phone asks for one: a sheet from the bottom of the screen. */
function AReply() {
  return (
    <Opened label="Reply instead">
      {(close) => (
        <Dialog
          size="sheet"
          onClose={() => close("Cancelled")}
          title="Reply to Order page"
          main={{ children: "Send reply", onPress: () => close("Sent") }}
        >
          <Box label="Reply" />
        </Dialog>
      )}
    </Opened>
  );
}

/**
 * **A sheet** (#10100), the phone's: it stands on the bottom edge across the whole width, its
 * answers a finger's (at least 44 px) sharing the width, Cancel first. It starts on its field;
 * Tab goes round its answers and back; Esc closes it.
 */
export const ASheet: Story = {
  render: () => <AReply />,
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    const sheet = await page.findByRole("dialog", { name: "Reply to Order page" });
    await expect(sheet).toHaveAttribute("data-size", "sheet");
    await answersInPlace(sheet, ["Cancel", "Send reply"]);
    const reply = page.getByRole("textbox", { name: "Reply" });
    await untilFocused(() => reply, "A sheet: the keyboard starts in Reply");
    // On the bottom edge, across the whole width, once it has risen; its field in sight then.
    await waitFor(() => {
      const box = sheet.getBoundingClientRect();
      expect(Math.abs(box.bottom - window.innerHeight)).toBeLessThan(1);
      expect(Math.abs(box.width - document.documentElement.clientWidth)).toBeLessThan(1);
    });
    expectFocusInSight();
    const cancel = page.getByRole("button", { name: "Cancel" });
    const send = page.getByRole("button", { name: "Send reply" });
    for (const answer of [cancel, send])
      await expect(answer.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    await expect(
      Math.abs(cancel.getBoundingClientRect().width - send.getBoundingClientRect().width),
    ).toBeLessThan(1);
    // Sharing the width: each takes nearly half of it.
    for (const answer of [cancel, send])
      await expect(answer.getBoundingClientRect().width).toBeGreaterThan(
        sheet.getBoundingClientRect().width / 3,
      );
    await pictureNow();
    await userEvent.tab();
    await expect(cancel).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(send).toHaveFocus();
    expectFocusInSight();
    await userEvent.tab();
    await expect(reply).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Cancelled"),
    );
    await expect(page.queryByRole("dialog")).toBeNull();
  },
};

function WithAMenu() {
  return (
    <Opened label="Workspace">
      {(close) => (
        <Dialog
          onClose={() => close("Cancelled")}
          title="Workspace"
          main={{ children: "Save", onPress: () => close("Saved") }}
        >
          <MenuTrigger>
            <Button>More</Button>
            <Menu aria-label="More">
              <MenuItem id="rename" textValue="Rename">
                <MenuWords said="Rename" />
              </MenuItem>
            </Menu>
          </MenuTrigger>
        </Dialog>
      )}
    </Opened>
  );
}

/** **Esc closes one layer**: a menu open in the dialog first, then the dialog. */
export const EscapeClosesOneLayer: Story = {
  render: () => <WithAMenu />,
  play: async ({ userEvent }) => {
    const page = within(document.body);
    await page.findByRole("dialog", { name: "Workspace" });
    const more = page.getByRole("button", { name: "More" });
    await untilFocused(() => more, "Workspace: the keyboard starts on More");
    await pictureNow();
    await userEvent.keyboard("{Enter}");
    const menu = await page.findByRole("menu");
    // React Aria puts the keyboard on the menu's first row on the next frame, which WebKit may
    // draw late: the Esc is the menu's once the keyboard is in it.
    await untilFocused(
      () => within(menu).getByRole("menuitem", { name: "Rename" }),
      "The menu: the keyboard lands on Rename",
    );
    await userEvent.keyboard("{Escape}");
    // A menu may take a moment to go: WebKit draws the next frame late in a busy run (as the menu
    // family's own stories allow).
    await waitFor(() => expect(page.queryByRole("menu")).toBeNull(), { timeout: 3_000 });
    // The keyboard comes back to More after the menu has gone, as late as the menu goes.
    await untilFocused(() => more, "Dialog: Escape gives the keyboard back to More");
    await expect(page.getByRole("dialog", { name: "Workspace" })).toBeVisible();
    await expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Not answered yet");
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Cancelled"),
    );
  },
};

function Question() {
  return (
    <Opened label="Delete persona">
      {(close) => (
        <AlertDialog
          onClose={() => close("Kept")}
          title="Delete persona steward?"
          description={<p>Its definition, its memory and its reference files go with it.</p>}
          main={{ children: "Delete persona", variant: "danger", onPress: () => close("Deleted") }}
        />
      )}
    </Opened>
  );
}

/**
 * **A question that cannot be taken back**: it starts on its safe answer, so ⏎ keeps everything,
 * and its act is pressed, never found.
 */
export const AQuestion: Story = {
  render: () => <Question />,
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    const alert = await page.findByRole("alertdialog", { name: "Delete persona steward?" });
    await answersInPlace(alert, ["Cancel", "Delete persona"]);
    await untilFocused(
      () => page.getByRole("button", { name: "Cancel" }),
      "Delete persona: the keyboard starts on Cancel",
    );
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(page.getByRole("status", { hidden: true })).toHaveTextContent("Kept"),
    );
  },
};

function Long() {
  const fields = Array.from({ length: 14 }, (_, at) => `Field ${at + 1}`);
  return (
    <Opened label="Ask a persona">
      {(close) => (
        <Dialog
          onClose={() => close("Cancelled")}
          title="Ask steward"
          subtitle="From docs 1"
          main={{ children: "Ask steward", onPress: () => close("Asked") }}
        >
          {fields.map((label) => (
            <Box key={label} label={label} />
          ))}
        </Dialog>
      )}
    </Opened>
  );
}

/** Whether `inner` is drawn wholly inside `outer`'s box. */
const inside = (inner: DOMRect, outer: DOMRect) =>
  inner.top >= outer.top - 0.5 && inner.bottom <= outer.bottom + 0.5;

/**
 * **A body longer than the window**: the dialog's top is at 6vh, never closer than 24 px, its
 * bottom 24 px above the window's (R2), the body scrolls, the header and the footer stay in view,
 * and every field the keyboard reaches is in sight, never under the footer (WCAG 2.4.11).
 */
export const LongerThanTheWindow: Story = {
  render: () => <Long />,
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "Ask steward" });
    const body = dialog.querySelector('[data-part="body"]') as HTMLElement;
    const footer = dialog.querySelector('[data-part="footer"]') as HTMLElement;
    await untilFocused(
      () => page.getByRole("textbox", { name: "Field 1" }),
      "Ask steward: the keyboard starts in Field 1",
    );
    expectAnchored(dialog);
    for (let at = 1; at <= 14; at += 1) {
      const field = page.getByRole("textbox", { name: `Field ${at}` });
      await expect(field).toHaveFocus();
      expectFocusInSight();
      await expect(inside(field.getBoundingClientRect(), body.getBoundingClientRect())).toBe(true);
      const box = field.getBoundingClientRect();
      const under = footer.getBoundingClientRect();
      await expect(box.bottom <= under.top + 0.5 || box.top >= under.bottom - 0.5).toBe(true);
      await userEvent.tab();
    }
    // The answers, in view all along.
    await expect(page.getByRole("button", { name: "Cancel" })).toHaveFocus();
    expectFocusInSight();
    await expect(inside(footer.getBoundingClientRect(), dialog.getBoundingClientRect())).toBe(true);
  },
};

/**
 * **A body longer than a short window** (#3389, #3510): at 500 px, where 6vh is 30 px, the
 * dialog still keeps its top and the 24 px under it, and its footer, with every answer, is
 * inside the window: nothing scrolls the answers away. No picture: the window is resized for
 * this story alone, and the picture of the dialog is `LongerThanTheWindow`'s.
 */
export const InAShortWindow: Story = {
  render: () => <Long />,
  parameters: { screenshot: false },
  play: async () => {
    await answersInAWindow(SHORT_WINDOW);
  },
};

/**
 * **The shortest window** (#3510): at 360 px 6vh is under 24 px, so the dialog's top is held by
 * its floor, 24 px down, and the answers are still inside the dialog and the window.
 */
export const InTheShortestWindow: Story = {
  render: () => <Long />,
  parameters: { screenshot: false },
  play: async () => {
    await answersInAWindow(SHORTEST_WINDOW);
  },
};

/** `Long`'s dialog in a window `size` tall: anchored, its footer and answers inside it and in
 *  the window, never clipped by the dialog's edge. */
async function answersInAWindow(size: { width: number; height: number }) {
  const page = within(document.body);
  const dialog = await page.findByRole("dialog", { name: "Ask steward" });
  await untilFocused(
    () => page.getByRole("textbox", { name: "Field 1" }),
    "Ask steward: the keyboard starts in Field 1",
  );
  // In a story test the window must have been resized: else this is the tall check again.
  if (await inAWindow(size.width, size.height)) await expect(window.innerHeight).toBe(size.height);
  expectAnchored(dialog);
  const footer = dialog.querySelector('[data-part="footer"]') as HTMLElement;
  const box = dialog.getBoundingClientRect();
  // The window's own box, top to bottom.
  const shown = { top: 0, bottom: window.innerHeight } as DOMRect;
  await expect(inside(footer.getBoundingClientRect(), shown)).toBe(true);
  await expect(inside(footer.getBoundingClientRect(), box)).toBe(true);
  for (const name of ["Cancel", "Ask steward"]) {
    const answer = page.getByRole("button", { name }).getBoundingClientRect();
    await expect(inside(answer, shown)).toBe(true);
    await expect(inside(answer, box)).toBe(true);
    await expect(inside(answer, footer.getBoundingClientRect())).toBe(true);
  }
}

/** Thirty lines of text and nothing in them to press: more than a short window holds. */
const LINES = Array.from({ length: 30 }, (_, at) => `Chat ${at + 1} ends`);

/** A dialog, or an alert, that holds only text to read. */
function OnlyText({ alert = false }: { alert?: boolean }) {
  const Kind = alert ? AlertDialog : Dialog;
  return (
    <Opened label="Delete workspace">
      {(close) => (
        <Kind
          onClose={() => close("Kept")}
          title="Delete workspace writing?"
          description={<p>Every chat in it ends.</p>}
          // No danger in the plain dialog, so Return in a field there would find it.
          main={{
            children: "Delete",
            onPress: () => close("Deleted"),
            ...(alert && { variant: "danger" }),
          }}
        >
          <ul>
            {LINES.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        </Kind>
      )}
    </Opened>
  );
}

/** Opens on Cancel, then reaches `OnlyText`'s last line with the engine's own keys, and comes back
 *  to the answers with nothing answered. */
async function readToTheEnd(role: "dialog" | "alertdialog") {
  const page = within(document.body);
  const dialog = await page.findByRole(role, { name: "Delete workspace writing?" });
  if (!(await inAWindow(SHORT_WINDOW.width, SHORT_WINDOW.height))) return;
  const cancel = () => page.getByRole("button", { name: "Cancel" });
  await untilFocused(cancel, "the keyboard starts on Cancel, as in a dialog that does not scroll");
  const body = dialog.querySelector('[data-part="body"]') as HTMLElement;
  const last = page.getByText(LINES[LINES.length - 1]);
  const seen = () => inside(last.getBoundingClientRect(), body.getBoundingClientRect());
  await expect(seen()).toBe(false);
  await keysOnTheEnginesKeyboard("{Shift>}{Tab}{/Shift}");
  await untilFocused(
    () => within(dialog).getByRole("group", { name: "Delete workspace writing?" }),
    "the text is the stop before the answers",
  );
  expectFocusInSight();
  await expect(getComputedStyle(body).outlineStyle).toBe("solid");
  await keysOnTheEnginesKeyboard("{End}");
  await waitFor(() => expect(seen()).toBe(true));
  // Return on the text answers nothing.
  await keysOnTheEnginesKeyboard("{Enter}");
  await expect(dialog).toBeVisible();
  await keysOnTheEnginesKeyboard("{Tab}");
  await untilFocused(cancel, "Tab goes on to the answers");
}

/** **Text longer than the window is read to its last line by the keyboard alone** (#11105, WCAG
 *  2.1.1). No picture: the window is resized for this story. */
export const ReadToTheEndByTheKeyboard: Story = {
  render: () => <OnlyText />,
  parameters: { screenshot: false },
  play: () => readToTheEnd("dialog"),
};

/** **And so is an alert's**, which opens on its safe answer still. No picture: the window is
 *  resized for this story. */
export const AnAlertReadToTheEndByTheKeyboard: Story = {
  render: () => <OnlyText alert />,
  parameters: { screenshot: false },
  play: () => readToTheEnd("alertdialog"),
};

/**
 * **The window grows until all of the text is in sight, with the keyboard on it**: it is no stop any
 * more, and the keyboard stays in the dialog, not on the page behind. No picture: the window is
 * resized for this story.
 */
export const KeepsTheKeyboardAsItComesToFit: Story = {
  render: () => <OnlyText />,
  parameters: { screenshot: false },
  play: async () => {
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "Delete workspace writing?" });
    if (!(await inAWindow(SHORT_WINDOW.width, SHORT_WINDOW.height))) return;
    const cancel = () => page.getByRole("button", { name: "Cancel" });
    const text = () => page.getByRole("group", { name: "Delete workspace writing?" });
    await untilFocused(cancel, "the keyboard starts on Cancel");
    await waitFor(() => expect(text()).toHaveAttribute("tabindex", "0"));
    await keysOnTheEnginesKeyboard("{Shift>}{Tab}{/Shift}");
    await untilFocused(text, "the keyboard is on the text");
    await inAWindow(SHORT_WINDOW.width, 1600);
    await waitFor(() =>
      expect(page.queryByRole("group", { name: "Delete workspace writing?" })).toBeNull(),
    );
    await untilFocused(() => dialog, "the keyboard is on the dialog itself");
    await keysOnTheEnginesKeyboard("{Tab}");
    await untilFocused(cancel, "Tab goes on to the answers");
  },
};

/** **A box in it that scrolls by itself is read to its end the same way**, though the dialog fits.
 *  No picture: it ends scrolled, and draws nothing the family's other pictures do not. */
export const ABoxInItReadToTheEndByTheKeyboard: Story = {
  render: () => (
    <Opened label="Updates">
      {(close) => (
        <Dialog onClose={() => close("Closed")} title="Updates" cancel={{ children: "Close" }}>
          <ScrollBox aria-label="What 2.1 brings" className="max-h-48 overflow-y-auto">
            {LINES.map((line) => (
              <p key={line}>{line}</p>
            ))}
          </ScrollBox>
        </Dialog>
      )}
    </Opened>
  ),
  parameters: { screenshot: false },
  play: async () => {
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "Updates" });
    const close = () => page.getByRole("button", { name: "Close" });
    await untilFocused(close, "the keyboard starts on Close, not on the box");
    const box = within(dialog).getByRole("group", { name: "What 2.1 brings" });
    await expect(within(dialog).queryByRole("group", { name: "Updates" })).toBeNull();
    if (!(await keysOnTheEnginesKeyboard("{Tab}"))) return;
    await untilFocused(() => box, "the box is a stop, and the body, which fits, is none");
    expectFocusInSight();
    await keysOnTheEnginesKeyboard("{End}");
    const last = page.getByText(LINES[LINES.length - 1]);
    await waitFor(() =>
      expect(inside(last.getBoundingClientRect(), box.getBoundingClientRect())).toBe(true),
    );
  },
};

const PERSONAS = [
  "steward",
  "designer",
  "reviewer",
  "release-captain",
  "security",
  "docs-writer",
  "triager",
  "tester",
  "researcher",
  "ops",
];

const NOUN = { one: "persona", many: "personas" };

function Picker() {
  const { query, setQuery, shown } = useListFilter(PERSONAS, (one) => one);
  const [picked, setPicked] = useState("steward");
  const harness = picked === "steward" ? "Claude Code" : "opencode";
  return (
    <Opened label="Start a chat">
      {(close) => (
        <Dialog
          size="wide"
          height={620}
          onClose={() => close("Cancelled")}
          title="Start a chat"
          subtitle="In smart-ide · purlis's built-in profiles"
          summary={`${picked} on ${harness}`}
          main={{ children: "Start chat", onPress: () => close(`Started ${picked}`) }}
        >
          <div style={{ display: "grid", gridTemplateColumns: "15rem 1fr", gap: "var(--space-6)" }}>
            <div>
              <ListFilter
                noun={NOUN}
                total={PERSONAS.length}
                query={query}
                onQuery={setQuery}
                controls="story-personas"
              />
              <div id="story-personas">
                {shown.length === 0 ? (
                  <p role="status">{noMatchSaid(NOUN, query)}</p>
                ) : (
                  <div role="radiogroup" aria-label="Persona">
                    {shown.map((one) => (
                      <label key={one} style={{ display: "flex", gap: "var(--space-3)" }}>
                        <input
                          type="radio"
                          name="persona"
                          checked={picked === one}
                          onChange={() => setPicked(one)}
                        />
                        {one}
                      </label>
                    ))}
                  </div>
                )}
              </div>
            </div>
            <div>
              <h3 className="ui-text-body ui-text-strong" style={{ marginTop: 0 }}>
                {picked}
              </h3>
              <Reserved as="div" texts={["Billed to Claude Code.", "Billed to opencode."]}>
                {`Billed to ${harness}.`}
              </Reserved>
            </div>
          </div>
        </Dialog>
      )}
    </Opened>
  );
}

/**
 * **A list beside its details**: the wide size, a fixed height, a list over seven items under
 * its filter (which keeps its focus and caret as the list narrows), and text that changes with
 * the choice keeping its room, so choosing moves and resizes nothing.
 */
export const AListBesideItsDetails: Story = {
  render: () => <Picker />,
  play: async ({ userEvent }) => {
    // A dialog is drawn over the page, outside the story's page.
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "Start a chat" });
    await expect(dialog).toHaveAttribute("data-size", "wide");
    const filter = page.getByRole("searchbox", { name: "Filter personas" });
    await expect(filter).toHaveAttribute("placeholder", "Filter 10 personas");
    await untilFocused(() => filter, "Start a chat: the keyboard starts in the filter");
    const before = dialog.getBoundingClientRect();
    await userEvent.type(filter, "re");
    await expect(filter).toHaveFocus();
    await expect(filter).toHaveValue("re");
    await expect(page.getAllByRole("radio")).toHaveLength(3);
    await userEvent.click(page.getByRole("radio", { name: "reviewer" }));
    const after = dialog.getBoundingClientRect();
    await expect([after.width, after.height, after.top]).toEqual([
      before.width,
      before.height,
      before.top,
    ]);
    await userEvent.clear(filter);
    await userEvent.type(filter, "zz");
    // The line is said once the list has narrowed to nothing, in the list's place.
    await waitFor(() => expect(page.getByText("No persona is called “zz”.")).toBeVisible());
    expectFocusInSight();
  },
};
