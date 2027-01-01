// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, rootOf, settled, type Answers } from "./projectSwitch.testkit";
import { forgetRailMode } from "./railMode";
import { forgetEntering } from "./settings/entering";
import { forgetGroups } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import { stripNamed } from "./test-strips";

/**
 * **A project, a dialog, Settings and a Settings page each hold their own drawing error**
 * (#11011), against the whole window. Panes and splits are `PaneDrawingError.window.test.tsx`'s,
 * and side views `edges.guard.test.tsx`'s.
 */

/** What throws as it is drawn, until a test clears it. */
const faults = vi.hoisted(() => ({
  project: undefined as string | undefined,
  dialog: false,
  settings: false,
  page: false,
  /** The palette, once it is open. */
  palette: false,
}));
/** What the window was last told of the palette: open or not. */
const paletteSaid = vi.hoisted(() => ({ open: undefined as boolean | undefined }));

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => <div data-testid="pane">chat {session}</div>,
}));

vi.mock("./Palette", async (original) => {
  const { useCallback, useState } = await import("react");
  const real = await original<typeof import("./Palette")>();
  function Palette({ onOpened, ...props }: Parameters<typeof real.Palette>[0]) {
    const [open, setOpen] = useState(false);
    const told = useCallback(
      (is: boolean) => {
        setOpen(is);
        paletteSaid.open = is;
        onOpened?.(is);
      },
      [onOpened],
    );
    if (open && faults.palette) throw new Error("the palette broke");
    return <real.Palette {...props} onOpened={told} />;
  }
  return { ...real, Palette };
});

vi.mock("./PlaneView", async (original) => {
  const real = await original<typeof import("./PlaneView")>();
  function PlaneView(props: Parameters<typeof real.PlaneView>[0]) {
    if (faults.project === props.plane) throw new Error("the project broke");
    return <real.PlaneView {...props} />;
  }
  return { ...real, PlaneView };
});

vi.mock("./NewWorkspace", async (original) => {
  const real = await original<typeof import("./NewWorkspace")>();
  function NewWorkspace(props: Parameters<typeof real.NewWorkspace>[0]) {
    if (faults.dialog) throw new Error("the dialog broke");
    return <real.NewWorkspace {...props} />;
  }
  return { ...real, NewWorkspace };
});

vi.mock("./settings/SettingsTab", async (original) => {
  const real = await original<typeof import("./settings/SettingsTab")>();
  function SettingsTab(props: Parameters<typeof real.SettingsTab>[0]) {
    if (faults.settings) throw new Error("Settings broke");
    return <real.SettingsTab {...props} />;
  }
  return { ...real, SettingsTab };
});

vi.mock("./settings/components", async (original) => {
  const real = await original<typeof import("./settings/components")>();
  /** What every group on a page is drawn with. */
  function SettingGroup(props: Parameters<typeof real.SettingGroup>[0]) {
    if (faults.page) throw new Error("the page broke");
    return <real.SettingGroup {...props} />;
  }
  return { ...real, SettingGroup };
});

const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});
const ANSWERS: Answers = {
  plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
  project_settings: () => ({ shared: FILE("shared"), local: FILE("local") }),
};
const SHAPE = { projects: 2, chats: 1, workspaces: 1 };

beforeEach(() => {
  forgetEntering();
  forgetGroups();
  Object.assign(faults, {
    project: undefined,
    dialog: false,
    settings: false,
    page: false,
    palette: false,
  });
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});
afterEach(() => {
  Object.assign(faults, {
    project: undefined,
    dialog: false,
    settings: false,
    page: false,
    palette: false,
  });
  cleanup();
  clearMocks();
  forgetRailMode();
  vi.restoreAllMocks();
});

const projectTab = (n: number) =>
  within(stripNamed("Projects"))
    .getAllByRole("tab")
    .find((one) => one.getAttribute("aria-label") === nameOf(n)) as HTMLElement;
const settings = () => screen.getByRole("region", { name: "Settings" });

describe("a project that cannot be drawn", () => {
  it("leaves the title bar, the rail and the other project", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    faults.project = rootOf(1);
    fireEvent.click(projectTab(1));
    await settled(asked);

    expect(await screen.findByText("This project hit an error")).toBeInTheDocument();
    expect(screen.getByTestId("title-bar")).toBeInTheDocument();

    fireEvent.click(projectTab(0));
    await settled(asked);
    await waitFor(() => expect(screen.getByTestId("pane")).toBeInTheDocument());
    // One behind the front says nothing.
    expect(screen.queryByText("This project hit an error")).toBeNull();
  }, 60_000);
});

describe("a project's dialog that cannot be drawn", () => {
  it("says so in its place, and closes back to the window as it was", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    faults.dialog = true;
    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("New workspace…{Enter}");
    await settled(asked);

    const broke = await screen.findByRole("dialog", { name: "This dialog hit an error" });
    expect(screen.queryByText("This project hit an error")).toBeNull();
    await userEvent.click(within(broke).getByRole("button", { name: "Close" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByTestId("pane")).toBeInTheDocument();
  }, 60_000);
});

describe("the palette", () => {
  it("opens again on its key after it could not be drawn and was closed", async () => {
    await aWindow(SHAPE, ANSWERS);
    faults.palette = true;
    for (const time of [1, 2]) {
      await userEvent.keyboard("{F2}");
      const broke = await screen.findByRole("dialog", { name: "This dialog hit an error" });
      // The window is not left thinking it is open, which would hide what a row answered.
      expect(paletteSaid.open, `time ${time}`).toBe(false);
      await userEvent.click(within(broke).getByRole("button", { name: "Close" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    }
    faults.palette = false;
    await userEvent.keyboard("{F2}");

    expect(await screen.findByRole("dialog", { name: "Command palette" })).toBeInTheDocument();
  }, 60_000);
});

describe("Settings", () => {
  it("leaves its list of pages when a page cannot be drawn", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    faults.page = true;
    act(() => showSettingsLink({ group: "you.text" }));
    await settled(asked);

    expect(await within(settings()).findByText("This page hit an error")).toBeInTheDocument();
    expect(within(settings()).getByRole("navigation", { name: "Groups" })).toBeInTheDocument();
  }, 60_000);

  it("leaves its Done, and the work under it, when it cannot be drawn itself", async () => {
    const { asked } = await aWindow(SHAPE, ANSWERS);
    faults.settings = true;
    act(() => showSettingsLink({ group: "you.text" }));
    await settled(asked);
    expect(await within(settings()).findByText("Settings hit an error")).toBeInTheDocument();

    fireEvent.click(within(settings()).getByRole("button", { name: "Done" }));
    await settled(asked);

    expect(screen.queryByText("Settings hit an error")).toBeNull();
    expect(screen.getByTestId("pane")).toBeInTheDocument();
  }, 60_000);
});
