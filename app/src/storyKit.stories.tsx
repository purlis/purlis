// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The story kit's pinned now and its text at 200%** (#8114, R-607, R-464's stand-in): a story
 * that draws an age pins the time the window's clock reads (`pinnedNow`), so its picture says the
 * same age on any day the run happens, and a play may move that time on (`advance`). A story
 * after it on the page reads the real time again. `atTwiceTheText` doubles the root's text, as
 * a person's 200% does, and its assertion says nothing scrolls sideways and no rows overlap.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { agoSaid, daySaid } from "./ages";
import { useNow } from "./rowClock";
import {
  advance,
  atTwiceTheText,
  expectReadableAtTwiceTheText,
  pinnedNow,
} from "./stories.testkit";

/** A part that draws an age as the window does: `ages.ts`'s long age of `at`, from the row
 *  clock, and the day that clock says it is. */
function AgeLine({ at }: { at: string }) {
  const nowMs = useNow();
  const now = new Date(nowMs);
  const seconds = Math.floor((nowMs - Date.parse(at)) / 1000);
  return (
    <p>
      Checked <time dateTime={at}>{agoSaid(seconds, now)}</time>. Today is{" "}
      <time data-now dateTime={now.toISOString()}>
        {daySaid(now)}
      </time>
      .
    </p>
  );
}

const meta = {
  component: AgeLine,
  args: { at: "2026-11-28T10:00:00Z" },
} satisfies Meta<typeof AgeLine>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Pinned at noon on 28 Nov 2026, an age stamped at 10:00 is two hours old on any day. */
export const PinnedAge: Story = {
  decorators: [pinnedNow("2026-11-28T12:00:00Z")],
  play: async ({ canvasElement }) => {
    const story = within(canvasElement);
    // a_pinned_story_says_the_same_age_on_any_day
    await expect(story.getByText("2 hours ago")).toBeVisible();
    await expect(story.getByText("28 Nov 2026")).toBeVisible();
    advance(3_600_000);
    await waitFor(() => expect(story.getByText("3 hours ago")).toBeVisible());
  },
};

/** After a pinned story on the same page, a story with no pin reads the real clock. Its picture
 *  would change from one day to the next, so none is taken. */
export const UnpinnedAge: Story = {
  parameters: { screenshot: false },
  render: () => <AgeLine at={new Date(Date.now()).toISOString()} />,
  play: async ({ canvasElement }) => {
    // an_unpinned_story_after_a_pinned_one_reads_the_real_time
    const story = within(canvasElement);
    await expect(story.getByText("just now")).toBeVisible();
    await expect(story.queryByText("2 hours ago")).toBeNull();
    const read = Date.parse(
      canvasElement.querySelector("[data-now]")?.getAttribute("dateTime") ?? "",
    );
    await expect(Math.abs(Date.now() - read)).toBeLessThan(60_000);
  },
};

const ROWS = [
  "Checked 2 hours ago, three skills installed",
  "Checked yesterday, one update waiting",
  "Never checked",
];

/** A short list of rows at twice the text: the root at 28 px, and the rows still apart. */
export const AtTwiceTheText: Story = {
  decorators: [pinnedNow("2026-11-28T12:00:00Z"), atTwiceTheText],
  render: () => (
    <ul aria-label="Sources">
      {ROWS.map((row) => (
        <li key={row}>{row}</li>
      ))}
    </ul>
  ),
  play: async ({ canvasElement }) => {
    // at_twice_the_text_doubles_the_root_and_keeps_rows_apart
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    expectReadableAtTwiceTheText(within(canvasElement).getAllByRole("listitem"));
  },
};
