// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** A locked home on a phone (part of #10610): the words of each answer, and which buttons go with
 *  it. Its look, keyboard and axe are its stories'. */
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LockedHome, type LockedAt, type NotUnlocked } from "./LockedHome";

afterEach(cleanup);

const ELSEWHERE =
  "Unlock it in purlis on your computer, or run purlis home unlock on the server and type your recovery code.";

function locked(at: LockedAt, mayUnlock = true) {
  const screenOf = (now: LockedAt) => (
    <LockedHome
      home="Studio server"
      at={now}
      unlockName="Touch ID"
      onUnlock={mayUnlock ? vi.fn() : undefined}
      onCheck={vi.fn()}
    />
  );
  const { rerender } = render(screenOf(at));
  return { becomes: (now: LockedAt) => rerender(screenOf(now)) };
}

const buttons = () => screen.getAllByRole("button").map((one) => one.textContent);

describe("a locked home on a phone", () => {
  it("offers no Unlock where this phone may not, and says what can", () => {
    locked({ is: "locked" }, false);
    expect(screen.getByRole("status")).toHaveTextContent(
      `Its chats start again once it is unlocked. This phone cannot unlock it. ${ELSEWHERE}`,
    );
    expect(buttons()).toEqual(["Check Studio server again"]);
  });

  it("does not say that it cannot where it may", () => {
    locked({ is: "locked" });
    expect(screen.getByRole("status")).not.toHaveTextContent("cannot unlock");
    expect(screen.getByRole("button", { name: "Unlock Studio server" })).toBeInTheDocument();
  });

  it("names the phone's own unlock while it asks for it", () => {
    locked({ is: "asking" });
    expect(screen.getByRole("status")).toHaveTextContent("Use Touch ID to unlock Studio server.");
  });

  it.each<[NotUnlocked, string]>([
    ["not_allowed", `Studio server is still locked: this phone may not unlock it. ${ELSEWHERE}`],
    [
      "wrong_key",
      "This phone's key does not open Studio server. Unlock it in purlis on your computer, then pair this phone again.",
    ],
    [
      "not_this_home",
      "purlis did not unlock Studio server: it could not confirm that this is the home this phone paired with. Check that it is the right server.",
    ],
    [
      "older",
      `Studio server went back to an older state after this phone last opened it, as after a restore. ${ELSEWHERE}`,
    ],
    [
      "not_this_server",
      "purlis did not unlock Studio server: it could not confirm that this is the same server. Check that it is the right one.",
    ],
    [
      "cannot_be_read",
      "purlis could not unlock Studio server: some of what it keeps cannot be read. Open purlis on your computer to see what.",
    ],
  ])("says why it is still locked, and offers only Check again: %s", (why, words) => {
    locked({ is: "refused", why });
    expect(screen.getByRole("status")).toHaveTextContent(words);
    expect(buttons()).toEqual(["Check Studio server again"]);
  });

  it("moves the keyboard to Check again where the Unlock it was on goes", () => {
    const { becomes } = locked({ is: "unlocking" });
    screen.getByRole("button", { name: /^Unlock/ }).focus();
    becomes({ is: "refused", why: "not_allowed" });
    expect(screen.getByRole("button", { name: "Check Studio server again" })).toHaveFocus();
  });

  it("does not say locked where the home did not answer", () => {
    locked({ is: "no_answer" });
    expect(screen.getByRole("status")).toHaveTextContent("Studio server didn't answer");
    expect(screen.queryByText("Studio server is locked")).toBeNull();
  });
});
