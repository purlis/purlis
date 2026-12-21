// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Your theme over the window while Settings shows** (#10007, spec #9987 § Theme, story 27):
 * the project in front picked a theme of its own, and the window, title bar and project rail
 * included, is still drawn in the person's own: the theme of the cell the story runs in. Drawn,
 * held to axe, walked by the keyboard and pictured in every pictured theme cell
 * (`docs/component-stories.md`).
 *
 * A story's page has no core, so what the core would draw for the project (`theme_in_force` asked
 * with the project's place) is a built-in theme other than the cell's, and what it would draw
 * for the person alone is "keep what is drawn". Were the project's theme drawn, the cell's would
 * be gone, and the play says so before the picture is taken.
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { Plus } from "lucide-react";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { forgetExtensionThemes } from "../Extensions";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { TitleBarSwitch } from "../TitleBarSwitch";
import { BUILT_IN, CLASSIC, drawIn, inForce, sameTheme, type Theme } from "../theme/theme";
import { AsStripTab, useTabStrip } from "../ui/tabs/TabStrip";
import { Rail, RailAction, RailList, RailProject } from "../ui/rail/Rail";
import { useWindowTheme } from "../windowTheme";
import { SettingsCover } from "./Cover";
import type { Level } from "./groups";
import { forgetGroups } from "./links";

const PLANE = "/p/charter";
const NAME = "charter";

/** The window's title bar, project rail and Settings, with a project in front that picked
 *  Purlis Classic. */
function UnderAProjectsTheme({ onDone }: { onDone: () => void }) {
  const [level, setLevel] = useState<Level>("project");
  useWindowTheme({
    inFront: PLANE,
    workspace: undefined,
    on: NONE_ON,
    unread: undefined,
    pick: CLASSIC,
    restoring: false,
    settingsShows: true,
  });
  const strip = useTabStrip({ keys: [NAME], selected: NAME });
  return (
    <div
      style={{ display: "grid", gridTemplateRows: "auto 1fr", blockSize: 680, inlineSize: 1100 }}
    >
      <header className="title-bar" style={{ ["--window-controls" as string]: "78px" }}>
        <span className="title-bar-leading">
          <TitleBarSwitch
            projects={[
              {
                plane: PLANE,
                name: NAME,
                waiting: 0,
                workspaces: { names: ["smart-ide"], pins: ["smart-ide"], waiting: {} },
              },
            ]}
            inFront={PLANE}
            railShown
            does={{
              go: () => undefined,
              choose: () => undefined,
              pin: () => undefined,
              create: () => undefined,
            }}
          />
        </span>
      </header>
      <div style={{ display: "flex", minBlockSize: 0 }}>
        <div
          style={{ position: "relative", inlineSize: "52px", background: "var(--surface-deep)" }}
        >
          <Rail name="Projects" strip={strip} tabs={[`rail-${NAME}`]} peek={false}>
            <RailList>
              <AsStripTab strip={strip} tabKey={NAME} selected>
                {(tab) => (
                  <RailProject
                    {...tab}
                    id={`rail-${NAME}`}
                    name={NAME}
                    current
                    waiting={0}
                    onClick={() => undefined}
                  />
                )}
              </AsStripTab>
              <RailAction
                aria-label="Open a project…"
                icon={<Plus aria-hidden="true" />}
                onClick={() => undefined}
              />
            </RailList>
          </Rail>
        </div>
        <SettingsCover
          plane={PLANE}
          projectName={NAME}
          level={level}
          onLevelChange={setLevel}
          onDone={onDone}
        />
      </div>
    </div>
  );
}

/** What the project has on: none, which doesn't matter while Settings shows. */
const NONE_ON: ReadonlySet<string> = new Set();

/** One of the project's two settings files, read and saying nothing: what its page is drawn from. */
const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

/** The cell's theme, as the story found it drawn. */
let cell: Theme | null = null;
/** How many times the core was asked what to draw, and how many of them for the project. */
const asked = { all: 0, forTheProject: 0 };

/** A handed built-in that is not the cell's theme: what the project's pick would draw. */
function notTheCells(): Theme {
  const classic = BUILT_IN[CLASSIC];
  return cell !== null && sameTheme(cell, classic) ? BUILT_IN["purlis-dark"] : classic;
}

const meta = {
  component: UnderAProjectsTheme,
  args: { onDone: fn() },
  beforeEach: () => {
    forgetGroups();
    cell = inForce();
    asked.all = 0;
    asked.forTheProject = 0;
    mockIPC((cmd, args) => {
      if (cmd === "project_settings") return { shared: FILE("shared"), local: FILE("local") };
      if (cmd === "plane_readiness") return { state: "notChecked", why: "No forge." };
      if (cmd !== "theme_in_force") return null;
      asked.all += 1;
      const at = (args as { at?: unknown } | undefined)?.at ?? null;
      if (at === null) return null;
      asked.forTheProject += 1;
      return { theme: notTheCells(), complaints: [], follows_system: false };
    });
    return () => {
      clearMocks();
      forgetExtensionThemes();
      // The next story is drawn in its cell's theme whatever this one left drawn.
      const now = inForce();
      if (cell !== null && (now === null || !sameTheme(now, cell))) drawIn(cell);
    };
  },
} satisfies Meta<typeof UnderAProjectsTheme>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Under a project's theme**: the core is asked what to draw for the person alone, never for the
 * project, and the cell's theme is still the one drawn; the keyboard goes from the level to Done.
 */
export const UnderAProjectsOwnTheme: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const region = await canvas.findByRole("region", { name: "Settings" });
    await waitFor(() => expect(asked.all).toBeGreaterThan(0));
    await expect(asked.forTheProject).toBe(0);
    const now = inForce();
    await expect(now !== null && cell !== null && sameTheme(now, cell)).toBe(true);

    const done = within(region).getByRole("button", { name: "Done" });
    done.focus();
    await untilFocused(() => done, "on Done");
    expectFocusInSight();
    await pictureNow();

    await userEvent.keyboard("{Enter}");
    await expect(args.onDone).toHaveBeenCalledTimes(1);
  },
};
