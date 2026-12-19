// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { RestartWithoutSandbox } from "./RestartWithoutSandbox";

/** **The one question before a chat restarts without the sandbox** (#7612). */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";
const CHAT = { session: 11, name: "steward 4" };

function asked(answer: () => unknown = () => CHAT) {
  const sent: Record<string, unknown>[] = [];
  mockIPC((cmd, args) => {
    if (cmd !== "restart_chat_without_sandbox") return null;
    sent.push(args as Record<string, unknown>);
    return answer();
  });
  const onRestarted = vi.fn();
  const onCancel = vi.fn();
  render(
    <RestartWithoutSandbox
      plane={PLANE}
      session={4}
      name="steward 4"
      onRestarted={onRestarted}
      onCancel={onCancel}
    />,
  );
  return { sent, onRestarted, onCancel };
}

const cancel = () => screen.getByRole("button", { name: "Cancel" });
const restart = () => screen.getByRole("button", { name: "Restart without the sandbox" });

describe("Restart without the sandbox?", () => {
  it("says what ends, what the chat may then do and until when, and starts on Cancel", async () => {
    const { sent } = asked();

    const dialog = screen.getByRole("alertdialog", {
      name: "Restart steward 4 without the sandbox?",
    });
    expect(dialog).toHaveTextContent("The turn it is on and the commands it is running end.");
    expect(dialog).toHaveTextContent("that it has not yet taken is dropped.");
    // Not on every harness: Codex runs none of purlis's guards until the person trusts them.
    expect(dialog).toHaveTextContent(
      "purlis's guards still check each command where the harness runs them: Codex does only once you trust them there. They are not a sandbox.",
    );
    expect(dialog).toHaveTextContent("Until this chat is restarted, hibernated or closed.");
    expect(dialog).toHaveTextContent("Tasks it already started keep their sandbox.");
    await waitFor(() => expect(cancel()).toHaveFocus());
    expect(restart()).toHaveAttribute("data-variant", "grants");
    expect(sent).toEqual([]);
  });

  it("does nothing on Return in the Why box", async () => {
    const { sent } = asked();
    await waitFor(() => expect(cancel()).toHaveFocus());

    await userEvent.click(screen.getByLabelText("Why (optional)"));
    await userEvent.keyboard("the simulator{Enter}");

    expect(sent).toEqual([]);
    expect(screen.getByLabelText("Why (optional)")).toHaveValue("the simulator");
    expect(screen.getByLabelText("Why (optional)")).toHaveAttribute("maxlength", "400");
  });

  it("restarts the chat with the reason typed, and none where the box is empty", async () => {
    const { sent, onRestarted } = asked();
    await userEvent.type(screen.getByLabelText("Why (optional)"), "  the simulator ");
    await userEvent.click(restart());

    await waitFor(() => expect(onRestarted).toHaveBeenCalledWith(CHAT));
    expect(sent).toEqual([
      { plane: PLANE, session: 4, reason: "the simulator", columns: 80, rows: 24 },
    ]);

    cleanup();
    const again = asked();
    await userEvent.click(restart());
    await waitFor(() => expect(again.onRestarted).toHaveBeenCalled());
    expect(again.sent[0]).toMatchObject({ reason: null });
  });

  it("keeps the keyboard on the answer while the core works, and asks once", async () => {
    let refuse: (why: string) => void = () => {};
    const { sent } = asked(
      () =>
        new Promise((_, reject) => {
          refuse = reject;
        }),
    );
    await waitFor(() => expect(cancel()).toHaveFocus());
    restart().focus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(restart()).toHaveAttribute("aria-disabled", "true"));
    expect(restart()).not.toHaveAttribute("disabled");
    expect(restart()).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(sent).toHaveLength(1);

    refuse("Policy forbids starting a chat without the sandbox.");
    expect(await screen.findByRole("alert")).toHaveTextContent("Policy forbids");
    await waitFor(() => expect(restart()).not.toHaveAttribute("aria-disabled"));
    expect(restart()).toHaveFocus();
  });

  it("keeps the question open with the core's reason where the chat did not restart", async () => {
    const { onRestarted, onCancel } = asked(() => {
      throw "Policy forbids starting a chat without the sandbox.";
    });
    await userEvent.type(screen.getByLabelText("Why (optional)"), "the simulator");
    await userEvent.click(restart());

    expect(await screen.findByRole("alert")).toHaveTextContent("Policy forbids");
    expect(screen.getByLabelText("Why (optional)")).toHaveValue("the simulator");
    expect(onRestarted).not.toHaveBeenCalled();
    await userEvent.click(cancel());
    expect(onCancel).toHaveBeenCalled();
  });
});

describe("Restart without the sandbox?, once its chat is gone (#9813)", () => {
  it("says the chat restarted or closed, and a press restarts nothing", async () => {
    const sent: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "restart_chat_without_sandbox") sent.push(args);
      return CHAT;
    });
    render(
      <RestartWithoutSandbox
        plane={PLANE}
        session={4}
        name="steward 4"
        gone
        onRestarted={vi.fn()}
        onCancel={vi.fn()}
      />,
    );

    expect(screen.getByRole("alert")).toHaveTextContent(
      "steward 4 restarted or closed since this was opened, so there is nothing to restart here.",
    );
    await userEvent.click(restart());
    expect(restart()).toHaveAttribute("aria-disabled", "true");
    expect(sent).toEqual([]);
  });
});
