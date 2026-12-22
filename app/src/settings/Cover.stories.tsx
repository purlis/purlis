// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings, covering the window** (#10011, spec #9987): the region the window draws over
 * everything but the title bar and the project rail, with its heading and Done, here with no
 * project open: the same Settings, at You, with Project and Workspace offered out of reach and
 * saying why (story 79). Drawn, held to axe, walked by the keyboard and pictured in every
 * pictured theme cell (`docs/component-stories.md`).
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { atText, expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { MOST_TEXT } from "../textSize";
import type { PlaneId, SettingsFile } from "../bindings";
import { SettingsCover } from "./Cover";
import type { Level } from "./groups";
import { forgetGroups } from "./links";
import { NO_PROJECT } from "./SettingsTab";

/** Settings with no project open, whose level switcher changes its level as the window's does. */
function NoProject({ onDone, height = 680 }: { onDone: () => void; height?: number }) {
  const [level, setLevel] = useState<Level>("you");
  return (
    <div data-testid="window-work" style={{ blockSize: height, inlineSize: 1040, display: "flex" }}>
      <SettingsCover level={level} onLevelChange={setLevel} onDone={onDone} />
    </div>
  );
}

const PLANE = "/home/dev/plane" as PlaneId;

/** A project's file with nothing set in it. */
const emptyFile = (which: "shared" | "local", file: string): SettingsFile => ({
  which,
  file,
  exists: true,
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

/** Settings over a project, at the Project level, in a window `width` wide. */
function OverAProject({ width }: { width: number }) {
  const [level, setLevel] = useState<Level>("project");
  return (
    <div data-testid="window-work" style={{ blockSize: 720, inlineSize: width, display: "flex" }}>
      <SettingsCover
        plane={PLANE}
        projectName="customer-billing-platform"
        workspace="smart-ide-experiments"
        workspaces={["smart-ide-experiments"]}
        level={level}
        onLevelChange={setLevel}
        onDone={() => undefined}
      />
    </div>
  );
}

/** What the core answers for {@link OverAProject}: two empty files, and nothing else. */
const overAProject = () => {
  forgetGroups();
  mockIPC((cmd) =>
    cmd === "project_settings"
      ? {
          shared: emptyFile("shared", "purlis.toml"),
          local: emptyFile("local", "purlis.local.toml"),
        }
      : null,
  );
  return () => clearMocks();
};

/**
 * **The side column and the page keep to their widths** (#10161): every level's word is whole,
 * nothing in the side column passes its edge, and the page's header is as wide as the page,
 * inside the window. The keyboard goes from the search to the Set here filter.
 */
async function keepsToItsWidths(canvasElement: HTMLElement) {
  const canvas = within(canvasElement);
  const region = await canvas.findByRole("region", { name: "Settings" });
  await waitFor(() =>
    expect(within(region).getByRole("region", { name: "General" })).toBeVisible(),
  );
  const levels = within(region).getByRole("radiogroup", { name: "Level" });
  await expect(
    within(levels).getByRole("radio", { name: "Project customer-billing-platform" }),
  ).toBeChecked();
  const words = [...levels.querySelectorAll<HTMLElement>('[data-part="label"]')];
  await expect(words.map((one) => one.textContent)).toEqual(["You", "Project", "Workspace"]);
  for (const word of words) await expect(word.scrollWidth).toBeLessThanOrEqual(word.clientWidth);

  const drawn = (selector: string) => {
    const found = region.querySelector<HTMLElement>(selector);
    if (found === null) throw new Error(`no ${selector}`);
    return found;
  };
  const side = drawn(".ui-settings-side");
  await expect(side.scrollWidth).toBeLessThanOrEqual(side.clientWidth);
  const page = drawn(".ui-settings-page").getBoundingClientRect();
  await expect(page.right).toBeLessThanOrEqual(region.getBoundingClientRect().right);
  await expect(Math.round(drawn(".ui-setting-blurb").getBoundingClientRect().right)).toBe(
    Math.round(page.right),
  );

  within(region).getByRole("searchbox", { name: "Search settings" }).focus();
  await userEvent.tab();
  await untilFocused(
    () => within(region).getByRole("button", { name: "Set here" }),
    "Tab to Set here",
  );
  expectFocusInSight();
}

const meta = {
  component: NoProject,
  args: { onDone: fn() },
  beforeEach: () => {
    forgetGroups();
    mockIPC(() => null);
    return () => clearMocks();
  },
} satisfies Meta<typeof NoProject>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **With no project open**: You is the level, Project and Workspace are drawn out of reach with
 * the reason under them, and the keyboard goes from the level to Done, which leaves.
 */
export const WithNoProjectOpen: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const region = await canvas.findByRole("region", { name: "Settings" });
    const levels = within(region).getByRole("radiogroup", { name: "Level" });
    await waitFor(() => expect(within(levels).getByRole("radio", { name: "You" })).toBeChecked());
    await expect(within(levels).getByRole("radio", { name: "Project" })).toBeDisabled();
    await expect(within(levels).getByRole("radio", { name: "Workspace" })).toBeDisabled();
    await expect(
      within(levels).getByRole("radio", { name: "Project" }),
    ).toHaveAccessibleDescription(NO_PROJECT);

    const done = within(region).getByRole("button", { name: "Done" });
    done.focus();
    await untilFocused(() => done, "on Done");
    expectFocusInSight();
    await pictureNow();

    await userEvent.keyboard("{Enter}");
    await expect(args.onDone).toHaveBeenCalledTimes(1);
  },
};

/**
 * **A page taller than the window scrolls in its column** (#10160): at a short window the page's
 * rows scroll under its header while the cover's head (Done) and the nav stay put, the last
 * control can be reached, and the nav and the page column reach the cover's bottom edge.
 */
export const ALongPageAtAShortWindow: Story = {
  args: { height: 280 },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const work = canvas.getByTestId("window-work");
    const region = await canvas.findByRole("region", { name: "Settings" });
    const done = within(region).getByRole("button", { name: "Done" });
    const rows = await waitFor(() => {
      const found = region.querySelector(".ui-setting-rows");
      if (!(found instanceof HTMLElement)) throw new Error("no page rows yet");
      return found;
    });
    const bottom = work.getBoundingClientRect().bottom;
    // The cover is the window's height, never its content's, and its two columns reach its edge.
    await expect(Math.round(region.getBoundingClientRect().bottom)).toBe(Math.round(bottom));
    for (const column of [".ui-settings-side", ".ui-settings-body"]) {
      const drawn = region.querySelector(column);
      if (!(drawn instanceof HTMLElement)) throw new Error(`no ${column}`);
      await expect(Math.round(drawn.getBoundingClientRect().bottom)).toBe(Math.round(bottom));
    }
    // The page's rows are the scroller, and they scroll.
    await expect(rows.scrollHeight).toBeGreaterThan(rows.clientHeight);
    const doneAt = done.getBoundingClientRect().top;
    rows.scrollTop = rows.scrollHeight;
    await expect(rows.scrollTop).toBeGreaterThan(0);
    await expect(done.getBoundingClientRect().top).toBe(doneAt);
    // The last control on the page is reached once the rows are scrolled to their end: its end is
    // in sight (at this height a tall control is taller than the rows' room).
    const controls = rows.querySelectorAll<HTMLElement>(
      "button, input, select, textarea, a[href], [role='switch'], [role='checkbox'], [role='combobox']",
    );
    const last = controls[controls.length - 1];
    if (last === undefined) throw new Error("no control on the page");
    const seen = rows.getBoundingClientRect();
    await expect(last.getBoundingClientRect().bottom).toBeLessThanOrEqual(seen.bottom + 1);
    await expect(last.getBoundingClientRect().bottom).toBeGreaterThan(seen.top);
    // The nav, taller than the window here, scrolls on its own, and the head stays put.
    const side = region.querySelector(".ui-settings-side");
    if (!(side instanceof HTMLElement)) throw new Error("no nav column");
    await expect(side.scrollHeight).toBeGreaterThan(side.clientHeight);
    side.scrollTop = side.scrollHeight;
    await expect(side.scrollTop).toBeGreaterThan(0);
    await expect(done.getBoundingClientRect().top).toBe(doneAt);
  },
};

/** **Over a project, at a laptop's width** (#10161): 1160 px, where the page has its full 860 px
 *  beside the side column, and the widest the stories' browser draws whole. */
export const AtALaptopsWidth: Story = {
  beforeEach: overAProject,
  render: () => <OverAProject width={1160} />,
  play: ({ canvasElement }) => keepsToItsWidths(canvasElement),
};

/** **Over a project, at the largest text** (#10008): the side column grows with its words, so
 *  every level's is whole at the most a person can set (`textSize.ts`). */
export const AtTheLargestText: Story = {
  beforeEach: overAProject,
  decorators: [atText(MOST_TEXT)],
  render: () => <OverAProject width={1160} />,
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe(`${MOST_TEXT}px`);
    await keepsToItsWidths(canvasElement);
  },
};

/** **Over a project, at the narrowest window** (#10161; ADR 0054): 1024 px. */
export const AtTheNarrowestWindow: Story = {
  beforeEach: overAProject,
  render: () => <OverAProject width={1024} />,
  play: ({ canvasElement }) => keepsToItsWidths(canvasElement),
};
