// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a part of the window says once it could not be drawn** (#10944): in a pane's place, with
 * Try again and Close pane; as a dialog; and as the window's last page.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useRef, type ReactNode } from "react";
import { expect, fn } from "storybook/test";
import { DialogEdges, LastPage, PartEdge } from "./PartEdge";
import { expectFocusInSight, untilFocused } from "./stories.testkit";
import { Button } from "./ui/button/Button";

/** Fails as it is first drawn, until `mended`. */
function Fails({ mended = false, children }: { mended?: boolean; children?: ReactNode }) {
  if (!mended) throw new Error("the list of files has no first row");
  return children;
}

const close = fn();
const reload = fn();

/** A pane that fails until its first Try again. */
function Pane() {
  const mended = useRef(false);
  return (
    <div
      style={{ width: 480 }}
      // As the press begins, so the cause has gone by the time the part is drawn again.
      onKeyDownCapture={() => {
        mended.current = document.activeElement?.textContent === "Try again";
      }}
    >
      <PartEdge
        what="this pane"
        cause="pane:1"
        more="Nothing in it was stopped: Try again brings it back with what it printed."
        way={{ label: "Close pane", onPress: close }}
      >
        <Late mended={mended} />
      </PartEdge>
    </div>
  );
}

function Late({ mended }: { mended: { current: boolean } }) {
  return (
    <Fails mended={mended.current}>
      <Button>What the pane shows</Button>
    </Fails>
  );
}

const meta = { component: Pane } satisfies Meta<typeof Pane>;

export default meta;

/** Tab reaches Try again, then Close pane. */
export const InAPane: StoryObj<typeof meta> = {
  play: async ({ canvas, userEvent }) => {
    close.mockClear();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Try again" }), "Tab, once");
    expectFocusInSight();
    await userEvent.tab();
    const out = canvas.getByRole("button", { name: "Close pane" });
    await untilFocused(() => out, "Tab, twice");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(close).toHaveBeenCalledOnce();
  },
};

/** Try again, from the keyboard, brings the pane back and leaves the keyboard in it. */
export const TriedAgain: StoryObj<typeof meta> = {
  parameters: { screenshot: false }, // What it ends on is a plain button: nothing of its own.
  play: async ({ canvas, userEvent }) => {
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Try again" }), "Tab, once");
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.queryByRole("button", { name: "What the pane shows" }),
      "Try again puts the keyboard in the pane",
    );
    expectFocusInSight();
  },
};

/** A dialog that could not be drawn is one that says so, on its Close. */
export const ADialog: StoryObj<typeof meta> = {
  parameters: { screenshot: "page" },
  render: () => (
    <DialogEdges>
      <Fails />
    </DialogEdges>
  ),
  play: async () => {
    await untilFocused(
      () => document.querySelector('[data-dialog-action="cancel"]'),
      "the dialog opens on Close",
    );
    expectFocusInSight();
  },
};

/** Nothing else of the window is left: the page says so, and reloads it. */
export const TheLastPage: StoryObj<typeof meta> = {
  parameters: { layout: "fullscreen", screenshot: "page" },
  render: () => (
    <LastPage reload={reload}>
      <Fails />
    </LastPage>
  ),
  play: async ({ canvas, userEvent }) => {
    reload.mockClear();
    await untilFocused(() => canvas.getByRole("group"), "the page takes the keyboard");
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Reload window" }), "Tab, once");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(reload).toHaveBeenCalledOnce();
  },
};
