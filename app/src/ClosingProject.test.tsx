// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { ClosingProject } from "./ClosingProject";
import type { Ending } from "./QuitWarning";

afterEach(cleanup);

/** **Closing a project says which of its tasks wait on their requests** (#10654). */
describe("the question before a project closes", () => {
  const chat = (key: string): Ending => ({
    key,
    name: `steward ${key}`,
    harness: "claude",
    cwd: null,
    state: "waiting",
  });
  const drawn = (chats: Ending[], waiting?: number) =>
    render(
      <ClosingProject
        name="smart-ide"
        heard
        chats={chats}
        waiting={waiting}
        onClose={() => undefined}
        onCancel={() => undefined}
      />,
    );

  it("says how many of its tasks wait on their requests, on a line of its own", () => {
    drawn([chat("1")], 2);
    expect(screen.getByText("2 tasks waiting on their requests close.")).toBeInTheDocument();
  });

  it("says nothing of it where none waits", () => {
    drawn([chat("1")]);
    expect(screen.getByRole("alertdialog")).not.toHaveTextContent("waiting on");
  });
});
