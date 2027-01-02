// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { PrivacyNotice, PrivacyNoticeDialog } from "./PrivacyNotice";
import { isTheBody, layOut } from "./ui/dialog/dialog.testkit";

/**
 * **The privacy notice, in the app** (#10707): the repository's one text file, `PRIVACY.md`, drawn
 * from the build itself, so it is read offline and is the text that build was made for.
 */

const FILE = readFileSync("../PRIVACY.md", "utf8");

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

describe("the privacy notice", () => {
  it("draws every heading and paragraph of the repository's file, asking nothing of the core", () => {
    const asked = vi.fn();
    mockIPC(asked);
    const { container } = render(<PrivacyNotice />);

    const headings = [...FILE.matchAll(/^## (.+)$/gm)].map((found) => found[1]);
    expect(headings.length).toBeGreaterThan(5);
    for (const name of headings) screen.getByRole("heading", { name });
    const words = (text: string) => text.replace(/[^\p{L}\p{N}]+/gu, " ").trim();
    expect(words(container.textContent)).toBe(
      words(FILE.replace(/<!--[\s\S]*?-->/g, "").replace(/^# .+$/m, "")),
    );
    expect(asked).not.toHaveBeenCalled();
  });

  it("says it is a draft, names who receives the data, and never calls it anonymous", () => {
    render(<PrivacyNotice />);

    expect(screen.getByText(/This is a draft/)).toBeInTheDocument();
    // No ticket number is said to a person (`docs/ui-copy.md`).
    expect(screen.queryByText(/#\d/)).not.toBeInTheDocument();
    expect(FILE).toContain("PostHog");
    expect(FILE).toContain("EasyDMARC, Inc.");
    expect(FILE).toContain("pseudonymous");
    expect(FILE).not.toMatch(/\banonymous/i);
  });

  // Its lines are wrapped, so a sentence is looked for with one space between its words.
  const SAID = FILE.replace(/\s+/g, " ");

  it("says why each kind is collected, on what basis, and how to turn each off", () => {
    expect(SAID).toContain("The only basis is your yes");
    expect(SAID).toContain("You can take it back at any time");
    expect(SAID).toContain("Settings › You › Usage data");
    expect(SAID).toContain("Settings › You › Reports");
    expect(SAID).toContain("complain to your data protection authority");
    expect(SAID).toContain("up to 14 months");
  });

  it("covers all three choices, and where an agent's draft can go", () => {
    expect(SAID).toContain("covers Usage data, Crash reports and agent drafts");
    expect(SAID).toContain("## What an agent draft is");
    expect(SAID).toContain("public issue");
    expect(SAID).toContain("Send without asking");
    expect(SAID).toContain("Don't allow under Agent drafts");
  });

  it("offers deleted IDs for as long as the app does", () => {
    expect(SAID).toContain(
      "until you close that offer or the window (on an iPhone, the app), whichever comes first",
    );
  });

  it("leaves a gap for each fact that is not in the repository", () => {
    const gaps = [...SAID.matchAll(/To be completed: ([^.]+)\./g)].map((found) => found[1]);
    expect(gaps).toEqual([
      "how to reach the company",
      "whether Sentry stores your IP address",
      "how long Crash reports are kept",
      "how long an agent draft sent to Sentry is kept",
      "whether and how a Crash report that was sent can be deleted",
      "whether and how an agent draft that was sent can be deleted",
      "the address to write to",
    ]);
  });

  it("opens over a page as a dialog of its own, and closes", async () => {
    const onClose = vi.fn();
    layOut(isTheBody);
    render(<PrivacyNoticeDialog onClose={onClose} />);

    const dialog = screen.getByRole("dialog", { name: "Privacy notice" });
    expect(within(dialog).getByText(/This is a draft/)).toBeInTheDocument();
    // It is longer than a dialog may be: a stop of the keyboard's, so the arrows scroll it.
    await userEvent.tab();
    // One stop, and one group of that name: the text, in the body's place.
    expect(within(dialog).getByRole("group", { name: "Privacy notice" })).toHaveFocus();
    expect(document.activeElement).toHaveClass("reading-pane");
    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
  });
});
