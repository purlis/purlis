// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import type { UndeclaredProgram } from "./bindings";
import { forgetUndeclaredDismissals, UndeclaredProgramNotice } from "./UndeclaredProgramNotice";

/** What the core last told of chat 4's undeclared run, which the test sets and the pane reads. */
const held = vi.hoisted(() => ({ undeclared: null as UndeclaredProgram | null }));
const listeners = vi.hoisted(() => new Set<() => void>());

vi.mock("./chatState", async (importOriginal) => {
  const { useSyncExternalStore } = await import("react");
  return {
    ...(await importOriginal<typeof import("./chatState")>()),
    useChatsHere: () => ({}),
    useChatsSelect: (_chats: unknown, select: (states: unknown) => unknown) =>
      useSyncExternalStore(
        (on) => {
          listeners.add(on);
          return () => listeners.delete(on);
        },
        () => select({ noticed: { 4: { undeclared: held.undeclared } } }),
      ),
  };
});

const showSettingsLink = vi.hoisted(() => vi.fn());
vi.mock("./settings/show", () => ({ showSettingsLink }));

const LINE = 'psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }';

const PSQL: UndeclaredProgram = {
  persona: "devops",
  program: "psql",
  line: LINE,
  table: "[sandbox.personas.devops.tools]",
  file: "purlis.toml",
  dropped: [],
  waits_for_the_allow: false,
  refused_here: false,
};

const tell = (undeclared: UndeclaredProgram | null) =>
  act(() => {
    held.undeclared = undeclared;
    for (const on of listeners) on();
  });

afterEach(() => {
  cleanup();
  held.undeclared = null;
  showSettingsLink.mockClear();
  forgetUndeclaredDismissals();
});

describe("UndeclaredProgramNotice (#9736)", () => {
  it("says nothing while its runner refused nothing", () => {
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("says why, shows the line and where it goes, and offers no Run grant", () => {
    held.undeclared = PSQL;
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    const said = document.body.textContent;
    expect(said).toContain("This chat's runner did not run psql");
    expect(said).toContain("devops declares no tool for it");
    expect(said).toContain("[sandbox.personas.devops.tools]");
    expect(said).toContain("purlis.toml");
    expect(screen.getByTestId("undeclared-line").textContent).toBe(LINE);
    expect(screen.queryByRole("button", { name: /Allow/ })).toBeNull();
  });

  it("copies exactly the line on Copy the line, and says so", async () => {
    // user-event's own clipboard, which it puts in the window's place.
    const user = userEvent.setup();
    held.undeclared = PSQL;
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    await user.click(screen.getByRole("button", { name: "Copy the line" }));
    expect(await screen.findByText(/The line is copied/)).toBeTruthy();
    expect(await navigator.clipboard.readText()).toBe(LINE);
  });

  it("opens Sandbox settings on Open Sandbox settings", async () => {
    held.undeclared = PSQL;
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Open Sandbox settings" }));
    expect(showSettingsLink).toHaveBeenCalledWith({ group: "project.sandbox" }, "/p", {
      plane: "/p",
      chat: 4,
    });
  });

  it("offers no Copy the line where the core built none, and says what it left out", () => {
    held.undeclared = {
      ...PSQL,
      program: null,
      line: null,
      dropped: [
        "The runner named a program that is not a plain program name, so there is no line to show.",
      ],
    };
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    expect(screen.queryByRole("button", { name: "Copy the line" })).toBeNull();
    expect(document.body.textContent).toContain("did not run a program");
    expect(document.body.textContent).toContain("not a plain program name");
    // Said once, in the core's sentence, not again in the Notice's own.
    expect(document.body.textContent).not.toContain("There is no line to show for it");
  });

  it("says only the Allow is left once the line is in place, with Sandbox settings and nothing to copy (#10050)", async () => {
    held.undeclared = { ...PSQL, waits_for_the_allow: true };
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    const said = document.body.textContent;
    expect(said).toContain("This chat's runner did not run psql.");
    expect(said).toContain(
      "Its line is in place under [sandbox.personas.devops.tools] in purlis.toml",
    );
    expect(said).toContain("only the Allow is left");
    expect(said).toContain("allow devops's hosts and tools in Sandbox settings");
    expect(said).not.toContain("declares no tool for it");
    expect(screen.queryByTestId("undeclared-line")).toBeNull();
    expect(screen.queryByRole("button", { name: "Copy the line" })).toBeNull();
    // The Notice grants nothing: its only ways are Sandbox settings and Dismiss.
    expect(screen.queryByRole("button", { name: /Allow/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Run/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Open Sandbox settings" }));
    expect(showSettingsLink).toHaveBeenCalledWith({ group: "project.sandbox" }, "/p", {
      plane: "/p",
      chat: 4,
    });
  });

  it("says you refused the line, never that it waits for the Allow (#10177)", () => {
    held.undeclared = { ...PSQL, refused_here: true };
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    const said = document.body.textContent;
    expect(said).toContain("you refused that line on this machine, so no chat gets it");
    expect(said).not.toContain("only the Allow is left");
    expect(said).not.toContain("declares no tool for it");
    expect(screen.queryByRole("button", { name: "Copy the line" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Allow/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Open Sandbox settings" })).toBeVisible();
  });

  it("goes once the Allow is given and the core tells no undeclared run (#10050)", async () => {
    held.undeclared = { ...PSQL, waits_for_the_allow: true };
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    expect(screen.getByText(/only the Allow is left/)).toBeTruthy();
    tell(null);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("stays put away when the dismissed report turns into the waiting one (#10050)", async () => {
    held.undeclared = PSQL;
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    tell({ ...PSQL, waits_for_the_allow: true });
    expect(screen.queryByText(/only the Allow is left/)).toBeNull();
  });

  it("is put away by Dismiss and brought back by another refused program", async () => {
    held.undeclared = PSQL;
    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/did not run psql/)).toBeNull();

    tell({ ...PSQL, program: "mysql", line: LINE.replace("psql", "mysql") });
    expect(await screen.findByText(/did not run mysql/)).toBeTruthy();
  });

  it("stays put away when its pane comes back, until another report comes", async () => {
    held.undeclared = PSQL;
    const first = render(<UndeclaredProgramNotice plane="/p" session={4} />);
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    first.unmount();

    render(<UndeclaredProgramNotice plane="/p" session={4} />);
    expect(screen.queryByText(/did not run psql/)).toBeNull();
    tell({ ...PSQL, program: "mysql", line: LINE.replace("psql", "mysql") });
    expect(await screen.findByText(/did not run mysql/)).toBeTruthy();
  });
});
