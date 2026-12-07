// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The narrowed head's name, cut** (N2.1 #8179, R-380): "Only <name>", the name cut at a word's
 * end by measured width, with L2's word cut and an injected measurer. jsdom lays nothing out, so
 * the head's room is a `ResizeObserver` this file fires, as `ui/list/CutWords.test.tsx` does.
 */
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ExplorerHead, type ExplorerHeadProps } from "./ExplorerHead";
import { SEVEN_A_CHARACTER } from "./ui/list/cutWords.testkit";
import { ELLIPSIS } from "./ui/list/wordCut";

/** The observers the page put up, each with what it watches. */
const watching: { callback: ResizeObserverCallback; targets: Element[] }[] = [];
const was = globalThis.ResizeObserver;

beforeEach(() => {
  watching.length = 0;
  globalThis.ResizeObserver = class {
    private readonly mine: (typeof watching)[number];
    constructor(callback: ResizeObserverCallback) {
      this.mine = { callback, targets: [] };
      watching.push(this.mine);
    }
    observe(target: Element) {
      this.mine.targets.push(target);
    }
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
afterEach(() => {
  cleanup();
  globalThis.ResizeObserver = was;
  vi.restoreAllMocks();
});

/** Tells the head's name room it is `width` px wide. */
function roomIs(width: number) {
  for (const one of watching)
    for (const target of one.targets)
      one.callback(
        [{ target, contentRect: { width } } as unknown as ResizeObserverEntry],
        undefined as unknown as ResizeObserver,
      );
}

const NAME = "fix the login page when the session expires";

function head(props: Partial<ExplorerHeadProps> = {}) {
  return (
    <ExplorerHead
      kind="branch"
      name={NAME}
      repo="svc"
      piece="one"
      branch="fix/login"
      facts={{}}
      offers={new Map()}
      onPress={() => {}}
      chats={[]}
      onCollapseAll={() => {}}
      onWholeWorkspace={() => {}}
      measure={SEVEN_A_CHARACTER}
      {...props}
    />
  );
}

/** The name's words as a sighted person reads them. */
const drawn = () =>
  document.querySelector('[data-part="cut-words"] [aria-hidden="true"]')?.textContent ?? "";

describe("the narrowed head's name", () => {
  it("the_head_name_is_cut_at_a_word_end_by_measured_width (R-380)", async () => {
    render(head());
    // 100 px at seven a character: "fix the login p" would break "page"; the cut ends on "login".
    roomIs(100);
    await waitFor(() => expect(drawn()).not.toBe(NAME));

    expect(drawn()).toBe(`fix the login${ELLIPSIS}`);
    const words = drawn().slice(0, -ELLIPSIS.length);
    // It ends on a whole word of the name: the name goes on with a space after it.
    expect(NAME.startsWith(`${words} `)).toBe(true);
    // The cut is L2's, measured: nothing falls back to a CSS ellipsis (C81, K7997 §5).
    for (const element of document.querySelectorAll('[data-scope="explorer-head"] *'))
      expect(getComputedStyle(element).textOverflow).not.toBe("ellipsis");
    // Heard whole, under its title's name.
    expect(screen.getByRole("heading", { name: `Explorer: only ${NAME}, svc` })).toBeTruthy();
  });

  it("draws no count with no chats, and keeps its room (R-439)", () => {
    render(head());
    const count = document.querySelector('[data-scope="explorer-head"][data-part="count"]');
    expect(count).toHaveAttribute("data-empty");
    expect(count?.childElementCount).toBe(0);
    expect(screen.queryByRole("button", { name: /chats? in this/ })).toBeNull();
  });

  it("brings a chat forward chosen from the count (R-380)", async () => {
    const onOpenChat = vi.fn();
    render(
      head({
        chats: [
          { session: 3, name: "steward 3" },
          { session: 4, name: "steward 4" },
        ],
        onOpenChat,
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "2 chats in this branch" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "steward 4" }));
    expect(onOpenChat).toHaveBeenCalledWith(4);
  });

  it("is drawn whole while it fits", async () => {
    render(head({ name: "fix/one" }));
    roomIs(100);
    await waitFor(() =>
      expect(document.querySelector('[data-part="cut-words"]')).toHaveAttribute("data-fitted"),
    );
    expect(drawn()).toBe("fix/one");
  });
});
