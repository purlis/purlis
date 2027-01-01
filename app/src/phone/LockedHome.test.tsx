// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** A locked home on a phone (part of #10610): the words of each answer, and which buttons go with
 *  it. Its look, keyboard and axe are its stories'. */
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ComponentProps } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LockedHome, type LockedAt, type NotUnlocked } from "./LockedHome";

afterEach(cleanup);

const ELSEWHERE =
  "Unlock it in purlis on your computer, or run purlis home unlock on the server and type your recovery code.";

function locked(
  at: LockedAt,
  mayUnlock = true,
  given: Partial<ComponentProps<typeof LockedHome>> = {},
) {
  const onUnlock = vi.fn();
  const onCheck = vi.fn<() => void | Promise<void>>();
  const screenOf = (now: LockedAt) => (
    <LockedHome
      home="Studio server"
      at={now}
      unlockName="Touch ID"
      onUnlock={mayUnlock ? onUnlock : undefined}
      onCheck={onCheck}
      {...given}
    />
  );
  const { rerender } = render(screenOf(at));
  return {
    becomes: (now: LockedAt) => rerender(screenOf(now)),
    onUnlock,
    onCheck,
    user: userEvent.setup(),
  };
}

const buttons = () => screen.getAllByRole("button").map((one) => one.textContent);
const unlock = () => screen.getByRole("button", { name: /^Unlock/ });
const check = () => screen.getByRole("button", { name: "Check Studio server again" });
/** What the screen says: the headline and body, with the buttons. */
const said = () => screen.getAllByRole("status")[0];

describe("a locked home on a phone", () => {
  it("offers no Unlock where this phone may not, and says what can", () => {
    locked({ is: "locked" }, false);
    expect(said()).toHaveTextContent(
      `Its chats start again once it is unlocked. This phone cannot unlock it. ${ELSEWHERE}`,
    );
    expect(buttons()).toEqual(["Check Studio server again"]);
    expect(screen.queryByText(/You can also unlock it/)).toBeNull();
  });

  it("names this phone first where it may, and the other ways away from its button", () => {
    locked({ is: "locked" });
    expect(said()).toHaveTextContent("Unlock it from this phone with Unlock Studio server.");
    expect(said()).not.toHaveTextContent("purlis home unlock");
    expect(screen.getByText(/You can also unlock it/)).toHaveTextContent(
      "You can also unlock it in purlis on your computer, or run purlis home unlock on the server and type your recovery code.",
    );
  });

  it("calls onUnlock and onCheck as their buttons are pressed", async () => {
    const { onUnlock, onCheck, user } = locked({ is: "locked" });
    await user.click(unlock());
    await user.click(check());
    expect(onUnlock).toHaveBeenCalledOnce();
    expect(onCheck).toHaveBeenCalledOnce();
  });

  it("names the phone's own unlock while it asks for it, with nothing said to be under way", async () => {
    const { onUnlock, onCheck, user } = locked({ is: "asking" });
    expect(said()).toHaveTextContent("Use Touch ID to unlock Studio server.");
    expect(unlock()).not.toHaveAttribute("data-pending");
    expect(unlock()).toHaveAttribute("aria-disabled", "true");
    await user.click(unlock());
    await user.click(check());
    expect(onUnlock).not.toHaveBeenCalled();
    expect(onCheck).not.toHaveBeenCalled();
  });

  it("takes no Check while it unlocks", async () => {
    const { onCheck, user } = locked({ is: "unlocking" });
    expect(check()).toHaveAttribute("aria-disabled", "true");
    await user.click(check());
    expect(onCheck).not.toHaveBeenCalled();
  });

  it("takes no Unlock while a Check is under way", async () => {
    const { onUnlock, onCheck, user } = locked({ is: "locked" });
    let answered = () => {};
    onCheck.mockReturnValue(new Promise<void>((done) => (answered = done)));
    await user.click(check());
    expect(unlock()).toHaveAttribute("aria-disabled", "true");
    await user.click(unlock());
    expect(onUnlock).not.toHaveBeenCalled();
    answered();
    await waitFor(() => expect(unlock()).not.toHaveAttribute("aria-disabled", "true"));
  });

  it("says that a Check has just answered", () => {
    locked({ is: "locked" }, true, { checked: true });
    expect(screen.getByText("Checked just now")).toHaveAttribute("role", "status");
  });

  it("says the phone's own unlock did not go through, and offers Unlock again", () => {
    locked({ is: "declined" });
    expect(said()).toHaveTextContent(
      "Touch ID did not go through, so Studio server is still locked.",
    );
    expect(unlock()).toBeInTheDocument();
  });

  it.each<[NotUnlocked, string, string]>([
    ["not_allowed", "Studio server is locked", `This phone may not unlock it. ${ELSEWHERE}`],
    [
      "wrong_key",
      "Studio server is locked",
      "This phone's key does not open Studio server. Unlock it in purlis on your computer, then pair this phone again.",
    ],
    [
      "not_this_home",
      "This phone cannot tell whether this is Studio server",
      `purlis did not unlock Studio server: it could not confirm that this is the home this phone paired with. Check that it is the right server. ${ELSEWHERE}`,
    ],
    [
      "older",
      "Studio server is locked",
      `Studio server went back to an older state after this phone last opened it, as after a restore. ${ELSEWHERE}`,
    ],
    [
      "not_this_server",
      "This phone cannot tell whether this is Studio server",
      `purlis did not unlock Studio server: it could not confirm that this is the same server. Check that it is the right one. ${ELSEWHERE}`,
    ],
    [
      "cannot_be_read",
      "Studio server is locked",
      `purlis could not unlock Studio server: some of what it keeps cannot be read. ${ELSEWHERE}`,
    ],
  ])("says why it did not open, and offers only Check again: %s", (why, headline, words) => {
    locked({ is: "refused", why });
    expect(screen.getByText(headline)).toBeInTheDocument();
    expect(said()).toHaveTextContent(words);
    expect(buttons()).toEqual(["Check Studio server again"]);
  });

  it("moves the keyboard to Check again where the Unlock it was on goes", () => {
    const { becomes } = locked({ is: "unlocking" });
    unlock().focus();
    becomes({ is: "refused", why: "not_allowed" });
    expect(check()).toHaveFocus();
  });

  it("leaves the keyboard alone where it was not on Unlock", () => {
    const { becomes } = locked({ is: "unlocking" });
    becomes({ is: "refused", why: "not_allowed" });
    expect(document.body).toHaveFocus();
  });

  it("does not say locked where the home did not answer, and offers both ways on", () => {
    locked({ is: "no_answer" });
    expect(said()).toHaveTextContent("Studio server did not answer");
    expect(said()).toHaveTextContent(
      "purlis cannot tell whether it is unlocked. Check Studio server again to see.",
    );
    expect(screen.queryByText("Studio server is locked")).toBeNull();
    expect(buttons()).toEqual(["Unlock Studio server", "Check Studio server again"]);
  });

  it("opens the phone's own Settings from the computer button, and comes back to it", async () => {
    const { user } = locked({ is: "locked" }, true, { settings: <p>Your computers</p> });
    const computer = () => screen.getByRole("button", { name: "Your computer and settings" });
    await user.click(computer());
    expect(screen.getByText("Your computers")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back to Studio server" }));
    expect(computer()).toHaveFocus();
  });
});
