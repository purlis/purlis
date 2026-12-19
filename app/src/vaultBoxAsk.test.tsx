// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render } from "@testing-library/react";
import { askVaultBox, boxReached, useAskedBox, useShowAskedVault } from "./vaultBoxAsk";

const PLANE = "/home/dev/plane";

afterEach(() => {
  act(() => boxReached());
  cleanup();
});

/** A project's view, which is handed a new way to show a tab at each of its own changes. */
function View({ show }: { show: (vault: string) => void }) {
  useShowAskedVault(PLANE, show);
  return <output>{String(useAskedBox(PLANE, "ops"))}</output>;
}

describe("a vault's tab asked for from the Doctor (#1528, #9770)", () => {
  it("is shown once for one ask, though the view's way to show it changes while the ask stands", () => {
    const first = vi.fn();
    const later = vi.fn();
    const view = render(<View show={first} />);

    act(() => askVaultBox(PLANE, "ops"));
    view.rerender(<View show={later} />);

    expect(first.mock.calls).toEqual([["ops"]]);
    expect(later).not.toHaveBeenCalled();
    // The tab still has its own part of the ask to take: the keyboard.
    expect(view.container).toHaveTextContent("true");
  });

  it("is shown again when it is asked for again", () => {
    const show = vi.fn();
    render(<View show={show} />);

    act(() => askVaultBox(PLANE, "ops"));
    act(() => askVaultBox(PLANE, "ops"));

    expect(show.mock.calls).toEqual([["ops"], ["ops"]]);
  });

  it("is not shown by another project's view", () => {
    const show = vi.fn();
    render(<View show={show} />);

    act(() => askVaultBox("/home/dev/other", "ops"));

    expect(show).not.toHaveBeenCalled();
  });
});
