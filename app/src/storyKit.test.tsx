// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The story kit's pinned now and its text at 200% (#8114, R-607): a decorator's pin and its root
// size last as long as its story, and with nothing pinned the window reads the real clock.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { createElement, createRef, type ReactElement } from "react";
import { userEvent } from "storybook/test";
import { clockNow, useNow, useNowDate } from "./rowClock";
import { freshness } from "./artifacts";
import { HostsTable } from "./settings/HostsTable";
import { Button } from "./ui/button/Button";
import {
  WINDOW_GLOBAL,
  advance,
  atTwiceTheText,
  picturedWhole,
  pinnedNow,
  unpinAfterAStory,
} from "./stories.testkit";

afterEach(cleanup);

/** A decorator drawn as Storybook draws one: around its story, with no context it reads. */
const decorated = (decorator: unknown, story: () => ReactElement) =>
  render((decorator as (s: () => ReactElement, c: unknown) => ReactElement)(story, {}));

function Now() {
  return <span>{new Date(useNow()).toISOString()}</span>;
}

describe("the story kit's pinned now", () => {
  it("reads the real clock with nothing pinned", () => {
    const before = Date.now();
    const read = clockNow();
    expect(read).toBeGreaterThanOrEqual(before);
    expect(read).toBeLessThanOrEqual(Date.now());
  });

  it("pins the clock for its story, moves it on with advance, and clears the pin when the story goes", () => {
    const { unmount } = decorated(pinnedNow("2026-11-28T12:00:00Z"), () => createElement(Now));
    expect(clockNow()).toBe(Date.parse("2026-11-28T12:00:00Z"));
    expect(screen.getByText("2026-11-28T12:00:00.000Z")).toBeTruthy();
    act(() => advance(3_600_000));
    expect(screen.getByText("2026-11-28T13:00:00.000Z")).toBeTruthy();
    unmount();
    expect(Math.abs(clockNow() - Date.now())).toBeLessThan(1000);
  });

  it("refuses to advance a clock no story has pinned, so no pin outlives its story", () => {
    expect(() => advance(60_000)).toThrow("advance: no pinnedNow holds this story");
    expect(Math.abs(clockNow() - Date.now())).toBeLessThan(1000);
  });
});

describe("a story's picture", () => {
  /** What the window was resized to, with a frame that ends `foot` px down the page. */
  const resizedFor = async (foot: number) => {
    const sizes: number[][] = [];
    const own = window.innerHeight;
    const page = globalThis as Record<string, unknown>;
    page[WINDOW_GLOBAL] = (width: number, height: number) => {
      sizes.push([width, height]);
      window.innerHeight = height;
      return Promise.resolve();
    };
    const { container } = render(<div data-story-frame="" />);
    const frame = container.firstElementChild as HTMLElement;
    frame.getBoundingClientRect = () => new DOMRect(0, 0, 940, foot);
    try {
      await picturedWhole();
    } finally {
      page[WINDOW_GLOBAL] = undefined;
      window.innerHeight = own;
    }
    return sizes;
  };

  it("is taken in a window as tall as the story, and in its own where the story fits", async () => {
    const taller = window.innerHeight + 650.4;
    expect(await resizedFor(taller)).toEqual([[window.innerWidth, Math.ceil(taller)]]);
    expect(await resizedFor(window.innerHeight)).toEqual([]);
  });

  it("has no pointer left on what its play clicked", async () => {
    render(<Button>Options</Button>);
    const button = screen.getByRole("button", { name: "Options" });
    await userEvent.click(button);
    expect(button).toHaveAttribute("data-hovered");
    await picturedWhole();
    expect(button).not.toHaveAttribute("data-hovered");
    expect(button).toHaveFocus();
  });
});

describe("a story whose first render throws", () => {
  it("leaves no pin and no doubled root behind once its test ends", () => {
    function Throws(): ReactElement {
      throw new Error("a story that cannot draw");
    }
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    const root = document.documentElement;
    root.style.fontSize = "";
    expect(() =>
      decorated(pinnedNow("2026-11-28T12:00:00Z"), () =>
        (atTwiceTheText as unknown as (s: () => ReactElement) => ReactElement)(() => <Throws />),
      ),
    ).toThrow("a story that cannot draw");
    quiet.mockRestore();
    // What every story test runs after its story (`.storybook/cell.setup.ts`).
    unpinAfterAStory();
    expect(Math.abs(clockNow() - Date.now())).toBeLessThan(1000);
    expect(root.style.fontSize).toBe("");
  });
});

describe("the window's ages read the pinned now", () => {
  const PIN = "2026-11-28T12:00:00Z";
  const twoHoursBefore = Date.parse(PIN) / 1000 - 2 * 3600;

  it("Your hosts tells a host's age from the window's clock, not its own", () => {
    decorated(pinnedNow(PIN), () => (
      <HostsTable
        label="Your hosts"
        entries={[
          {
            id: "host:0:docs.github.com",
            label: "docs.github.com",
            host: "docs.github.com",
            settings: [],
            confirm: false,
            status: "confirmed",
            added: { at: twoHoursBefore, by: "you" },
          },
        ]}
        busy={false}
        addRef={createRef()}
        onConfirm={() => {}}
        onRemove={() => {}}
        onConfirmAll={() => {}}
        onRemoveAll={() => {}}
        onAdd={() => {}}
      />
    ));
    expect(screen.getByText("2 hours ago · you")).toBeTruthy();
  });

  it("an artifact's freshness says its age from the window's clock", () => {
    function Fresh() {
      const said = freshness({ at: twoHoursBefore * 1000, stale_at: null, source: "declared" });
      return <span>{said?.said}</span>;
    }
    decorated(pinnedNow(PIN), () => <Fresh />);
    expect(screen.getByText("Updated 2 hours ago")).toBeTruthy();
  });

  it("a skill source's checked age takes its minute from the window's clock", () => {
    function Minute() {
      return <span>{useNowDate().toISOString()}</span>;
    }
    decorated(pinnedNow(PIN), () => <Minute />);
    expect(screen.getByText("2026-11-28T12:00:00.000Z")).toBeTruthy();
  });
});

describe("the story kit's text at twice its size", () => {
  it("sets the root to 28 px for its story and puts it back after", () => {
    const root = document.documentElement;
    root.style.fontSize = "";
    const { unmount } = decorated(atTwiceTheText, () => <p>Rows</p>);
    expect(root.style.fontSize).toBe("28px");
    unmount();
    expect(root.style.fontSize).toBe("");
  });
});
