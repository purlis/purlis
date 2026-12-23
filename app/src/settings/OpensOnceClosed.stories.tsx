// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings waiting for what is open over the window** (#10250, spec #9987 story 68): a dialog is
 * up as a tab window asks for Settings here, and the line at the window's foot says Settings opens
 * once it closes. Drawn, held to axe, walked by the keyboard and pictured in every pictured theme
 * cell (`docs/component-stories.md`).
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, screen, userEvent, waitFor } from "storybook/test";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { AlertDialog } from "../ui/dialog/Dialog";
import { OpensOnceClosed } from "./OpensOnceClosed";

/** A question over the window, and the line for as long as it is up. */
function UnderAQuestion() {
  const [asked, setAsked] = useState(true);
  return (
    <div style={{ blockSize: 480 }}>
      {asked && (
        <AlertDialog
          onClose={() => setAsked(false)}
          title="Delete persona steward?"
          description={<p>Its definition, its memory and its reference files go with it.</p>}
          main={{ children: "Delete persona", variant: "danger", onPress: () => setAsked(false) }}
        />
      )}
      {asked && <OpensOnceClosed />}
    </div>
  );
}

const meta = {
  component: UnderAQuestion,
  // The dialog and the line are drawn over the page, outside the story's frame.
  parameters: { screenshot: "page" },
} satisfies Meta<typeof UnderAQuestion>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Over a dialog**: the line is read though the dialog keeps a reader from the rest of the
 * window, the keyboard stays in the dialog, and Esc closes the dialog, with which the line goes.
 */
export const OverADialog: Story = {
  play: async () => {
    const line = await screen.findByRole("status");
    // Put in the document empty, so a reader announces the line as it arrives (#10262).
    await waitFor(() => expect(line).toHaveTextContent("Settings opens once this closes."));
    await waitFor(() => expect(line).toBeVisible());
    const cancel = screen.getByRole("button", { name: "Cancel" });
    await untilFocused(() => cancel, "on Cancel");
    expectFocusInSight();
    await pictureNow();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  },
};
