// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A folder purlis set aside, on the Explorer's notice line** (A4.3, #8160; R-641): two lines,
 * each its sentence with its path, the next step, **Reveal in {Finder}** and **Dismiss**, in the
 * Explorer's width. At twice the text nothing scrolls sideways and no line lies over another.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, waitFor, within } from "storybook/test";
import type { SetAsideNotice } from "./bindings";
import { SET_ASIDE_NEXT_STEP, SetAsideLines } from "./SetAsideLines";
import {
  atTwiceTheText,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
} from "./stories.testkit";

const STATE = "/Users/dev/Library/Application Support/purlis/state/7f3a";

const aNotice = (mark: string, sentence: string, piece: string): SetAsideNotice => {
  const path = `${STATE}/trash/${mark}/${piece}`;
  return { mark, ws: "smart-ide", sentence: `${sentence} It is at \`${path}\`.`, path };
};

const NOTICES = [
  aNotice(
    "01KBQ0Z8M2Y3V4W5X6Y7Z8A9B0",
    "purlis moved this folder aside and could not finish: something has files open in it.",
    "fix-login-redirect-loop",
  ),
  aNotice(
    "01KBQ0Z8M2Y3V4W5X6Y7Z8A9B1",
    "purlis kept this folder aside: files changed while it was being removed.",
    "spike",
  ),
];

/** A reveal that answers `said` (`undefined`: it showed the folder). */
const reveals =
  (said: string | undefined) =>
  async (notice: SetAsideNotice): Promise<string | undefined> => {
    void notice;
    return said;
  };

const meta = {
  component: SetAsideLines,
  args: {
    notices: NOTICES,
    viewIsMounted: false,
    workspace: "smart-ide",
    dismissed: new Set<string>(),
    onReveal: fn(reveals(undefined)),
    onDismiss: fn(),
  },
  decorators: [
    (Story) => (
      <div className="explorer ui-text-body" style={{ width: 276 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof SetAsideLines>;

export default meta;
type Story = StoryObj<typeof meta>;

const linesIn = (canvasElement: HTMLElement) =>
  within(canvasElement)
    .getAllByTestId("set-aside-line")
    .map((line) => line.closest("[data-cause]") as HTMLElement);

/** Two set-aside folders, each its line. */
export const TwoSetAside: Story = {
  play: async ({ canvasElement }) => {
    const lines = linesIn(canvasElement);
    await expect(lines).toHaveLength(2);
    await expect(lines[0]).toHaveTextContent(SET_ASIDE_NEXT_STEP);
  },
};

/** **At twice the text** (R-641's 200% story): the page does not scroll sideways, no line lies
 *  over another, and each keeps its two ways out. */
export const AtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    const lines = linesIn(canvasElement);
    await expect(lines).toHaveLength(2);
    expectReadableAtTwiceTheText(lines);
    for (const line of lines) {
      await expect(within(line).getByRole("button", { name: /^Reveal in / })).toBeVisible();
      await expect(within(line).getByRole("button", { name: /Dismiss/ })).toBeVisible();
    }
  },
};

/** **A Reveal the system refused** draws its reason on the line, in the same Notice. */
export const RevealRefused: Story = {
  args: {
    onReveal: fn(reveals("The system did not show the folder: no file manager is running.")),
  },
  play: async ({ canvasElement, userEvent }) => {
    const [line] = linesIn(canvasElement);
    await userEvent.click(within(line).getByRole("button", { name: /^Reveal in / }));
    await waitFor(() =>
      expect(within(line).getByText(/The system did not show the folder/)).toBeVisible(),
    );
    // The other line is as it was.
    await expect(linesIn(canvasElement)[1]).not.toHaveTextContent(/did not show/);
  },
};

/** **Walked with the keyboard**: Tab goes to Reveal, then Dismiss, of each line in turn, and
 *  the focus stays in sight at each stop. Enter on Dismiss hands the notice to the page. */
export const KeyboardWalk: Story = {
  play: async ({ canvasElement, args, userEvent }) => {
    (document.activeElement as HTMLElement | null)?.blur();
    for (const name of [/^Reveal in /, /Dismiss/, /^Reveal in /, /Dismiss/]) {
      await userEvent.tab();
      await expect(document.activeElement).toHaveAccessibleName(name);
      expectFocusInSight();
    }
    await userEvent.keyboard("{Enter}");
    await expect(args.onDismiss).toHaveBeenCalledWith(NOTICES[1]);
    await expect(linesIn(canvasElement)).toHaveLength(2);
  },
};
