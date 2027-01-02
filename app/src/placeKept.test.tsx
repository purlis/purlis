// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A view shown again is where it was** (#11109, `placeKept.ts`). jsdom lays nothing out and hides
 * nothing, so the view's height and what the browser tells of it are given here: the story
 * `FiveHundredChatsShownAgain` hides and shows a real one in two browsers.
 */
import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { usePlaceKept } from "./placeKept";

let height = 400;
let sized: () => void = () => {};

beforeEach(() => {
  height = 400;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(told: () => void) {
        sized = told;
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function View() {
  const view = useRef<HTMLDivElement>(null);
  usePlaceKept(view);
  return (
    <div ref={view} data-testid="view">
      <button>a row</button>
    </div>
  );
}

/** The view scrolled to 700, hidden, and shown again with its scroller at `at`. */
function shownAgainAt(at: number, asShown: (view: HTMLElement) => void = () => {}) {
  render(<View />);
  const view = screen.getByTestId("view");
  const scroll = (top: number) => {
    view.scrollTop = top;
    view.dispatchEvent(new Event("scroll"));
  };
  scroll(700);
  height = 0;
  sized();
  height = 400;
  scroll(at);
  asShown(view);
  sized();
  return view;
}

it("puts a view the browser brought back at its top where it was, and says so to its rows", () => {
  const heard = vi.fn();
  const view = shownAgainAt(0, (shown) => shown.addEventListener("scroll", heard));
  expect(view.scrollTop).toBe(700);
  expect(heard).toHaveBeenCalledOnce();
});

it("leaves a view that was taken somewhere as it was shown", () => {
  expect(shownAgainAt(300).scrollTop).toBe(300);
});

it("leaves a view at its top where the keyboard was brought to a row there", () => {
  expect(shownAgainAt(0, () => screen.getByRole("button").focus()).scrollTop).toBe(0);
});
