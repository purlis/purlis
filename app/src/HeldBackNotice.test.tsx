// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { HeldBack } from "./bindings";
import { HeldBackNotice } from "./HeldBackNotice";
import { heldBackMoved } from "./settings/heldBackMoved";
import { heldBackSaid, othersSaid } from "./settings/heldBackWords";

/** **That paired phones are shown less, and why** (#10619): said where one is paired, with the way to the
 *  press. */

const HELD: HeldBack = {
  read: "one",
  cause: "one",
  from_before: true,
  chats: [],
  projects: [],
  not_open: 0,
  every_project: false,
  older_host: false,
  another_app: false,
};

afterEach(() => {
  cleanup();
  clearMocks();
});

function aCore(held: HeldBack | null, phones: number) {
  mockIPC((cmd) => {
    if (cmd === "phones_held_back") return held;
    if (cmd === "phones_shown")
      return { phones: Array.from({ length: phones }, () => ({})), route: null, pairing: null };
    return null;
  });
}

describe("phones that are shown less", () => {
  it("says so, and opens the page with the press", async () => {
    aCore(HELD, 1);
    const open = vi.fn();
    render(<HeldBackNotice onOpenPhones={open} />);
    expect(await screen.findByText(/phones show nothing of any chat from before/)).toBeVisible();

    await userEvent.click(screen.getByRole("button", { name: "Open paired phones" }));

    expect(open).toHaveBeenCalledOnce();
  });

  it.each([
    { held: HELD, phones: 0 },
    { held: null, phones: 1 },
  ])("says nothing with $phones phones where that is all", async ({ held, phones }) => {
    aCore(held, phones);
    const { container } = render(<HeldBackNotice onOpenPhones={() => {}} />);
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
  });

  it("is the same Notice where one more chat is open, and goes as the person presses", async () => {
    aCore(HELD, 1);
    const { container } = render(<HeldBackNotice onOpenPhones={() => {}} />);
    await screen.findByText(/phones show nothing of any chat from before/);
    const cause = () => container.querySelector("[data-cause]")?.getAttribute("data-cause");
    const was = cause();
    expect(was).toBeTruthy();

    const chats = [{ name: "Docs", project: "website", asks_only: false }];
    aCore({ ...HELD, read: "two", chats }, 1);
    act(heldBackMoved);
    expect(await screen.findByText(/such as “Docs”/)).toBeVisible();
    expect(cause()).toBe(was);

    aCore(null, 1);
    act(heldBackMoved);
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });

  it("says that it is so of every project not open here, and that a yes is too", () => {
    const held = {
      ...HELD,
      from_before: false,
      projects: ["api"],
      not_open: 2,
      every_project: true,
    };
    expect(heldBackSaid(held)).toContain("the chats of api and every project not open here were");
    expect(othersSaid(held)).toBe(
      "Phones can then read what the chats of every project not open here ask too.",
    );
  });

  it("says how long it goes on where an older session host runs", () => {
    expect(heldBackSaid({ ...HELD, older_host: true })).toMatch(
      /from before\. .* goes on until that host restarts\.$/,
    );
  });

  it("names each project it is so of, and counts those that are not open", () => {
    const projects = ["api", "website"];
    const said = heldBackSaid({ ...HELD, from_before: false, projects, not_open: 2 });
    expect(said).toContain("the chats of api, website and 2 projects not open here were given");
    expect(said).not.toContain("from before");
    expect(heldBackSaid({ ...HELD, another_app: true })).toMatch(/Quit both, then start one\.$/);
  });

  it("names the chats, and counts them past the fourth", () => {
    const chat = (name: string, asks_only = false) => ({ name, project: "website", asks_only });
    const docs = heldBackSaid({
      ...HELD,
      projects: ["website"],
      chats: [chat("Docs"), chat("Footer", true)],
    });
    expect(docs).toMatch(/nothing of any chat from before, such as “Docs”\./);
    expect(docs).toMatch(/in place of what those chats ask: “Footer”\.$/);
    const many = ["a", "b", "c", "d", "e", "f"].map((name) => chat(name));
    expect(heldBackSaid({ ...HELD, chats: many })).toContain("“a”, “b”, “c”, “d” and 2 more.");
  });
});
