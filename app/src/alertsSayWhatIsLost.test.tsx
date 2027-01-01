// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **An alert is described by all that is lost** (#11105, WCAG 1.3.1): a screen reader that lands on
 * its safe answer hears what goes with the act, not only what stands first in it.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import type { Offer } from "./actions";
import type { WorktreeLoss } from "./bindings";
import { ClosingProject } from "./ClosingProject";
import { DeleteWorkspace } from "./DeleteWorkspace";
import { Loss } from "./DispatchesTab";
import {
  CLOSING_SAYS,
  EndingChat,
  FROM_A_LINK_SAYS,
  OWN_TABS_SAYS,
  WAITING_SAYS,
} from "./EndingChat";
import { layOut } from "./ui/dialog/dialog.testkit";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const none = () => undefined;
const described = (words: string) =>
  expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(
    expect.stringContaining(words) as unknown as string,
  );

describe("an alert's description", () => {
  it("says how much work a deleted workspace would discard, and names the first few", () => {
    const found = ["svc", "api", "web", "docs", "site"].map((what) => ({
      what,
      said: `${what}: 2 unpushed commits`,
    }));
    const said = "purlis would discard the work in 5 places: svc, api, web and 2 more.";
    const asked = (atRisk?: { what: string; said: string }[]) => (
      <DeleteWorkspace
        workspace="alpha"
        atRisk={atRisk}
        deleting={false}
        onDelete={none}
        onCancel={none}
      />
    );
    // Git answers after the question opened: a live line that was there already says it.
    const { rerender } = render(asked());
    const live = screen.getByRole("alertdialog").querySelector('[data-part="body"] [aria-live]');
    expect(live).toBeEmptyDOMElement();
    rerender(asked(found));
    expect(live).toHaveTextContent(said);
    described(said);
    expect(screen.getByRole("alertdialog")).not.toHaveAccessibleDescription(/docs/);
    expect(within(screen.getByTestId("at-risk")).getAllByRole("listitem")).toHaveLength(5);
    rerender(asked(found.slice(0, 1)));
    described("purlis would discard the work in svc.");
  });

  it("says what else closes with a chat", () => {
    render(
      <EndingChat
        offer={{ id: "pane.close", title: "Close chat" } as unknown as Offer}
        closing={["helper"]}
        waiting={2}
        ownTabs={1}
        fromALink
        onEnd={none}
        onSmartClose={none}
        onCancel={none}
      />,
    );
    described(
      [FROM_A_LINK_SAYS, OWN_TABS_SAYS(1), CLOSING_SAYS(["helper"]), WAITING_SAYS(2)].join(" "),
    );
  });

  it("says how many waiting tasks a closed project ends", () => {
    render(
      <ClosingProject name="alpha" heard chats={[]} waiting={2} onClose={none} onCancel={none} />,
    );
    described(WAITING_SAYS(2));
  });
});

describe("what a discarded folder loses", () => {
  it("is a list the keyboard can scroll, named by the sentence over it", () => {
    layOut((element) => element.localName === "pre");
    const loss = {
      changes: ["a.txt", "b.txt"],
      ignored: [],
      nested: [],
      lost: [],
      unmerged: 0,
    } as unknown as WorktreeLoss;
    render(<Loss loss={loss} />);
    const list = screen.getByRole("group", { name: "2 uncommitted files would be lost:" });
    expect(list).toHaveAttribute("tabindex", "0");
    expect(list).toHaveTextContent("a.txt b.txt");
  });
});
