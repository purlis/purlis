// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { appendFileSync } from "node:fs";
import { useEffect, useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, nameOf, settled, type Answers } from "./projectSwitch.testkit";
import { drawnOverTheWindow } from "./projectShown";
import { forgetRailMode, RAIL_MODE } from "./railMode";
import { stripNamed } from "./test-strips";
import { selectNamed } from "./ui/select/select.testkit";

/**
 * **SPIKE #9994 (spec #9987, T0), throwaway.** Settings covers the window by telling every
 * project view it is not in front (`App.tsx`'s `covered`, the kept-behind path of
 * `projectShown.tsx`). This asks the real window, on the core the switch-cost tests use:
 *
 * - whether a running terminal keeps its output and its scroll through cover and uncover;
 * - whether a browser view is put away under the cover and comes back as it was;
 * - which roles the title bar's workspace popover, the project switcher (rail hidden) and a
 *   Settings select carry at runtime, and whether each trips the kept-view rule at entry.
 *
 * Entering is `spike-settings-asked`, a DOM event that runs the verb ⌘, runs
 * (`windowDoes.openSettingsTab`), so it can be pressed while a popover is open.
 */

/**
 * A terminal stand-in that writes as xterm does: straight into its element, not through React,
 * so what it writes while its project is behind lands in an element no document holds.
 */
const terminals = vi.hoisted(() => ({
  started: 0,
  stopped: 0,
  elements: new Map<number, HTMLElement>(),
  write(session: number, line: string) {
    const element = this.elements.get(session);
    if (element === undefined) throw new Error(`no terminal for ${session}`);
    const row = document.createElement("div");
    row.textContent = line;
    element.appendChild(row);
  },
}));

vi.mock("./SessionPane", () => ({
  SessionPane: function TerminalStandIn({ session }: { session: number }) {
    const screenOf = useRef<HTMLDivElement>(null);
    useEffect(() => {
      terminals.started += 1;
      if (screenOf.current !== null) terminals.elements.set(session, screenOf.current);
      return () => {
        terminals.stopped += 1;
        terminals.elements.delete(session);
      };
    }, [session]);
    return <div data-testid="pane" ref={screenOf} style={{ overflow: "auto" }} />;
  },
}));

afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
  Object.assign(terminals, { started: 0, stopped: 0 });
  terminals.elements.clear();
});

/** What the spike found, written where its report reads it (`SPIKE_OUT`). */
const note = (line: string) => {
  if (process.env.SPIKE_OUT) appendFileSync(process.env.SPIKE_OUT, `${line}\n`);
};

const SHAPE = { projects: 2, chats: 1, workspaces: 2 };

const cover = () => screen.queryByTestId("settings-cover");

/** ⌘,, as the app menu says it. */
async function pressSettings(asked: Parameters<typeof settled>[0]) {
  act(() => {
    window.dispatchEvent(new Event("spike-settings-asked"));
  });
  await settled(asked);
}

async function done(asked: Parameters<typeof settled>[0]) {
  const covering = cover();
  if (covering === null) throw new Error("Settings is not shown");
  fireEvent.click(within(covering).getByRole("button", { name: "Done" }));
  await settled(asked);
}

const settingsTabs = () =>
  within(stripNamed("Tabs"))
    .queryAllByRole("tab")
    .filter((tab) => /^Settings/.test(tab.textContent ?? ""));

/** What is drawn outside the window's own element, as a portal draws it: by role. */
function portalledRoles(): string[] {
  const root = document.querySelector(".project-views");
  let own: Element | null = root;
  while (own?.parentElement != null && own.parentElement !== document.body) own = own.parentElement;
  return [...document.body.children]
    .filter((child) => child !== own)
    .flatMap((child) => [child, ...child.querySelectorAll("[role]")])
    .map((one) => one.getAttribute("role"))
    .filter((role): role is string => role !== null);
}

const slot = () => {
  const found = document.querySelector(".project-views");
  if (found === null) throw new Error("no project slot");
  return found;
};

describe("a running terminal under the cover", () => {
  it("keeps its output, what it wrote while covered, and its scroll, and is never restarted", async () => {
    const { asked } = await aWindow(SHAPE);
    const pane = screen.getByTestId("pane");
    const session = [...terminals.elements.keys()][0];
    terminals.write(session, "before the cover");
    pane.scrollTop = 240;
    fireEvent.scroll(pane);

    await pressSettings(asked);
    expect(cover()).not.toBeNull();
    // Covered: the work is out of the document, and Settings added no tab.
    expect(pane.isConnected).toBe(false);
    expect(screen.queryByTestId("pane")).toBeNull();
    // Its program goes on writing into it while covered.
    terminals.write(session, "while covered");
    // An engine forgets the scroll of an element it took out; jsdom does not, so forget it here.
    pane.scrollTop = 0;

    await done(asked);
    expect(cover()).toBeNull();
    expect(screen.getByTestId("pane")).toBe(pane);
    expect(pane.textContent).toBe("before the coverwhile covered");
    expect(pane.scrollTop).toBe(240);
    expect([terminals.started, terminals.stopped]).toEqual([1, 0]);
    expect(settingsTabs()).toEqual([]);
  }, 60_000);

  it("is kept when entry is pressed from the palette, which the kept-view rule leaves out", async () => {
    const { asked } = await aWindow(SHAPE);
    const pane = screen.getByTestId("pane");
    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Settings…");
    await userEvent.keyboard("{Enter}");
    await settled(asked);
    expect(cover()).not.toBeNull();
    await done(asked);
    expect(screen.getByTestId("pane")).toBe(pane);
    expect(terminals.stopped).toBe(0);
  }, 60_000);
});

describe("a browser view under the cover", () => {
  const answers: Answers = {
    open_browser: () => "B1",
    watch_browser: () => ({ view: 4, width: 1280, height: 800, person_drives: false, pool: null }),
  };

  it("is unwatched while covered and watched again on Done, the same canvas, nothing ended", async () => {
    const { asked } = await aWindow(SHAPE, answers);
    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("New browser");
    await userEvent.keyboard("{Enter}");
    const page = await screen.findByLabelText("The browser's page");
    await waitFor(() => expect(asked.filter((one) => one.cmd === "watch_browser")).toHaveLength(1));
    await settled(asked);
    const count = (cmd: string) => asked.filter((one) => one.cmd === cmd).length;

    await pressSettings(asked);
    expect(page.isConnected).toBe(false);
    await waitFor(() => expect(count("unwatch_browser")).toBe(1));

    await done(asked);
    await waitFor(() => expect(count("watch_browser")).toBe(2));
    expect(screen.getByLabelText("The browser's page")).toBe(page);
    expect(count("close_browser")).toBe(0);
    expect(count("open_browser")).toBe(1);
  }, 60_000);
});

describe("what is portalled over the window at entry, and the kept-view rule", () => {
  it("the title bar's workspace popover: a dialog holding a listbox, which trips the rule", async () => {
    const { asked } = await aWindow(SHAPE);
    const pane = screen.getByTestId("pane");
    await userEvent.click(screen.getByRole("button", { name: "All workspaces" }));
    await screen.findByRole("dialog", { name: "Switch workspace" });
    const roles = portalledRoles();
    note(`SPIKE roles, workspace popover: ${JSON.stringify(roles)}`);
    expect(roles).toEqual(expect.arrayContaining(["dialog", "listbox"]));
    expect(drawnOverTheWindow(slot())).toBe(true);

    await pressSettings(asked);
    note(
      `SPIKE workspace popover at entry: popover still open ${screen.queryByRole("dialog", { name: "Switch workspace" }) !== null}, terminals stopped ${terminals.stopped}`,
    );
    await done(asked);
    // The kept view was dropped: coming back builds the project again, a new terminal.
    expect(screen.getByTestId("pane")).not.toBe(pane);
    expect(terminals.stopped).toBe(1);
  }, 60_000);

  it("the project switcher with the rail hidden: a dialog holding listboxes, which trips the rule", async () => {
    const { asked } = await aWindow(SHAPE);
    act(() => RAIL_MODE.keep("auto"));
    await settled(asked);
    const pane = screen.getByTestId("pane");
    await userEvent.click(within(screen.getByTestId("title-bar")).getByTestId("title-project"));
    await screen.findByRole("dialog", { name: "Switch project and workspace" });
    const roles = portalledRoles();
    note(`SPIKE roles, project switcher: ${JSON.stringify(roles)}`);
    expect(roles).toEqual(expect.arrayContaining(["dialog", "listbox"]));
    expect(drawnOverTheWindow(slot())).toBe(true);

    await pressSettings(asked);
    await done(asked);
    expect(screen.getByTestId("pane")).not.toBe(pane);
    expect(terminals.stopped).toBe(1);
  }, 60_000);

  it("a Settings select, opened under the cover: a listbox, which does not trip the rule then", async () => {
    const { asked } = await aWindow(SHAPE);
    const pane = screen.getByTestId("pane");
    await pressSettings(asked);
    const covering = cover();
    if (covering === null) throw new Error("Settings is not shown");
    // The stand-in of T2's Workspace select, in the cover's header: the select family.
    const trigger = selectNamed("Workspace", covering);
    await userEvent.click(trigger);
    await screen.findByRole("listbox");
    const roles = portalledRoles();
    note(`SPIKE roles, Settings select: ${JSON.stringify(roles)}`);
    expect(roles).toContain("listbox");
    expect(drawnOverTheWindow(slot())).toBe(true);

    // The select's list is modal: the rest of the window is hidden from the accessibility tree
    // while it is open, so a press on the rail closes it first. Closed, then a retarget there and
    // back: the project in front changes under the cover, but no view goes from in front to
    // behind, so the rule is not asked.
    note(
      `SPIKE Settings select open: rail reachable by role ${
        screen.queryByRole("tablist", { name: "Projects" }) !== null
      }`,
    );
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    fireEvent.click(
      within(stripNamed("Projects"))
        .getAllByRole("tab")
        .find((tab) => tab.getAttribute("aria-label") === nameOf(1))!,
    );
    await settled(asked);
    fireEvent.click(
      within(stripNamed("Projects"))
        .getAllByRole("tab")
        .find((tab) => tab.getAttribute("aria-label") === nameOf(0))!,
    );
    await settled(asked);
    await done(asked);
    expect(screen.getByTestId("pane")).toBe(pane);
    expect(terminals.stopped).toBe(0);
  }, 60_000);
});

describe("an artifact's native webview under the cover", () => {
  it("is put away while its project is behind and laid back at the same place, never closed or made again", async () => {
    const { mockIPC } = await import("@tauri-apps/api/mocks");
    const { render } = await import("@testing-library/react");
    const { createPortal } = await import("react-dom");
    const { useState } = await import("react");
    const { ArtifactFrame } = await import("./ArtifactTab");
    const { InTheWindow, ProjectShownProvider, useProjectHost } = await import("./projectShown");
    const placed: unknown[] = [];
    const closed: string[] = [];
    mockIPC((cmd, args) => {
      const given = (args ?? {}) as { label?: string; place?: unknown };
      if (cmd === "artifact_place") placed.push(given.place);
      if (cmd === "artifact_close") closed.push(given.label ?? "");
      return null;
    });
    // jsdom lays nothing out: an element in the document measures as a pane, one out of it as
    // nothing, as an engine measures them.
    const real = Element.prototype.getBoundingClientRect;
    Element.prototype.getBoundingClientRect = function (this: Element) {
      return this.isConnected ? new DOMRect(100, 50, 600, 400) : new DOMRect(0, 0, 0, 0);
    };
    let opened = 0;
    const open = async () => {
      opened += 1;
      return {
        status: "ok" as const,
        data: { label: "artifact-1", standing: "script-free", changed_by: null } as never,
      };
    };
    function Project({ shown }: { shown: boolean }) {
      const host = useProjectHost("/home/dev/project-0");
      const [slot, setSlot] = useState<HTMLElement | null>(null);
      return (
        <>
          <div ref={setSlot} />
          {createPortal(
            <ProjectShownProvider value={shown}>
              <InTheWindow host={host} slot={slot} shown={shown} onLeftCovered={() => {}} />
              <ArtifactFrame name="Chart" opens="chart" open={open} />
            </ProjectShownProvider>,
            host,
          )}
        </>
      );
    }
    try {
      const { rerender } = render(<Project shown />);
      await waitFor(() => expect(opened).toBe(1));
      const at = { x: 100, y: 50, width: 600, height: 400, ratio: window.devicePixelRatio || 1 };

      rerender(<Project shown={false} />);
      await waitFor(() => expect(placed.at(-1)).toBeNull());

      rerender(<Project shown />);
      await waitFor(() => expect(placed.at(-1)).toEqual(at));
      note(`SPIKE artifact places: ${JSON.stringify(placed)}`);
      expect(opened).toBe(1);
      expect(closed).toEqual([]);
    } finally {
      Element.prototype.getBoundingClientRect = real;
    }
  });
});
