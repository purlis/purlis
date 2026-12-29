// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { HeldActAsks, HeldActRow, onceMoreSaid } from "./HeldActAsks";
import { asksMoved } from "./asks";
import { SETTLE_MS } from "./noticeSettle";
import type { HeldActShown } from "./bindings";
import {
  CI_PUSH,
  CI_PUSH_NEEDS_SIGN_IN,
  EVERY_KIND,
  FORK,
  RELEASE,
  TAG,
} from "./HeldActAsks.fixtures";

/**
 * **Held forge acts in Asks** (one login F2; ADR 0128 D8): each ask shows every field the digest
 * covers, a press asks once more before it makes anything, the second press names the nonce the
 * first returned, and Don't makes nothing.
 */

/** How far the settle guard's clock is ahead: it runs on, and jumps as the person reads. */
let ahead = 0;

beforeEach(() => {
  ahead = 0;
  const now = performance.now.bind(performance);
  vi.spyOn(performance, "now").mockImplementation(() => now() + ahead);
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

/** A person who reads what is drawn before each click, for longer than a press waits (#11015):
 *  so where a click does nothing here, the settle guard is not why. */
function reader() {
  const user = userEvent.setup();
  return {
    click: (way: Element) => {
      ahead += SETTLE_MS + 1;
      return user.click(way);
    },
    keyboard: (keys: string) => user.keyboard(keys),
  };
}

const PLANE = "/home/dev/plane";
const noop = () => undefined;

describe("a CI-file push that waits on the second sign-in (#8265)", () => {
  it("says why, holds the push, and its Allow CI files starts that account's second sign-in", async () => {
    const sent: { cmd: string; args: Record<string, unknown> }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === "forge_ci_permission_start") return new Promise(() => undefined);
      return null;
    });
    const onPress = vi.fn();
    render(
      <ul>
        <HeldActRow act={CI_PUSH_NEEDS_SIGN_IN} onPress={onPress} onCancel={noop} onDont={noop} />
      </ul>,
    );
    expect(
      screen.getByText(/waits on the sign-in that allows CI files for octocat on github\.com/),
    ).toBeTruthy();
    const push = screen.getByRole("button", { name: "Push the branch" });
    expect(push).toBeDisabled();
    await reader().click(screen.getByRole("button", { name: "Allow CI files" }));
    expect(await screen.findByRole("dialog", { name: /Allow CI files/ })).toBeTruthy();
    await waitFor(() =>
      expect(sent.find((one) => one.cmd === "forge_ci_permission_start")?.args).toMatchObject({
        accountId: "01ACCOUNT",
      }),
    );
    expect(onPress).not.toHaveBeenCalled();
  });

  it("offers no second sign-in on a push whose sign-in is there", () => {
    render(
      <ul>
        <HeldActRow act={CI_PUSH} onPress={noop} onCancel={noop} onDont={noop} />
      </ul>,
    );
    expect(screen.queryByRole("button", { name: "Allow CI files" })).toBeNull();
    expect(screen.getByRole("button", { name: "Push the branch" })).toBeEnabled();
  });

  it("a push no sign-in can make keeps its press, and the press withdraws it with the reason", async () => {
    const user = reader();
    // The core waits on no sign-in for an account whose everyday sign-in holds the workflow
    // permission: the row has no ci_sign_in, and only its press can withdraw it.
    const notOffered: HeldActShown = { ...CI_PUSH, ci_sign_in: null };
    const withdrawn =
      "A push that changes CI files is not offered: this account's everyday sign-in already holds the workflow permission, so purlis does not push CI files for it: push this one from your own terminal.";
    let presses = 0;
    mockIPC((cmd) => {
      if (cmd === "held_acts_waiting") return presses > 1 ? [] : [notOffered];
      if (cmd === "press_held_act") {
        presses += 1;
        if (presses === 1) return { step: "asks-once-more", shown: notOffered, nonce: "n" };
        throw withdrawn;
      }
      return undefined;
    });
    render(<HeldActAsks plane={PLANE} />);
    const push = await screen.findByRole("button", { name: "Push the branch" });
    expect(push).toBeEnabled();
    expect(screen.queryByRole("button", { name: "Allow CI files" })).toBeNull();
    expect(screen.queryByText(/waits on the sign-in/)).toBeNull();
    await user.click(push);
    await screen.findByText(onceMoreSaid(notOffered));
    await user.click(screen.getByRole("button", { name: "Yes, push the branch" }));
    expect(await screen.findByText(withdrawn)).toBeTruthy();
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: /push the branch/i })).toBeNull(),
    );
  });
});

describe("what an ask shows", () => {
  it.each(EVERY_KIND.map((act) => [act.kind, act] as const))(
    "a %s ask shows every row its digest covers and the long text under them",
    (_kind, act) => {
      render(
        <ul>
          <HeldActRow act={act} onPress={noop} onCancel={noop} onDont={noop} />
        </ul>,
      );
      const facts = document.querySelector<HTMLElement>(`dl[aria-label="What the ${act.kind} is"]`);
      if (facts === null) throw new Error("no facts");
      for (const row of act.rows) {
        const term = within(facts).getByText(row.label);
        expect(term.closest("div")?.textContent).toContain(row.value);
      }
      if (act.body !== null) {
        const figure = screen.getByRole("figure", { name: act.body.label });
        expect(figure.textContent).toContain(act.body.text);
      } else {
        expect(screen.queryByRole("figure")).toBeNull();
      }
    },
  );

  it("names the chat, the kind and the repo, and draws a way to say no beside the press", () => {
    render(
      <ul>
        <HeldActRow act={RELEASE} onPress={noop} onCancel={noop} onDont={noop} />
      </ul>,
    );
    expect(screen.getByText("Chat 3 asked for a release in acme/app")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Make the release" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Don't" })).toBeTruthy();
  });

  it("draws the CI diff with its paths, as plain text", () => {
    render(
      <ul>
        <HeldActRow act={CI_PUSH} onPress={noop} onCancel={noop} onDont={noop} />
      </ul>,
    );
    const diff = screen.getByRole("figure", { name: "Changed lines" });
    expect(diff.textContent).toContain("+++ b/.github/workflows/ci.yml");
    expect(diff.textContent).toContain("-    runs-on: ubuntu-22.04");
    expect(diff.textContent).toContain("+    runs-on: ubuntu-24.04");
  });
});

/**
 * **A press shows at once that it was taken** (#10789): until the core answers, the button pressed
 * is busy, keeps the keyboard's focus, and sends nothing again.
 */
describe("a press that is still running (#10789)", () => {
  /** A core whose `slow` command answers only when told to, after `before` quick answers. */
  function slowCore(slow: string, before: readonly unknown[] = []) {
    let calls = 0;
    let refuse: (why: string) => void = () => undefined;
    mockIPC((cmd) => {
      if (cmd === "held_acts_waiting") return [CI_PUSH];
      if (cmd !== slow) return undefined;
      calls += 1;
      if (calls <= before.length) return before[calls - 1];
      return new Promise((_done, fail) => {
        refuse = fail;
      });
    });
    return { calls: () => calls, refuse: (why: string) => refuse(why) };
  }
  const once = { step: "asks-once-more", shown: CI_PUSH, nonce: "n" };
  const busyButton = () => {
    const busy = screen
      .getAllByRole("button")
      .filter((one) => one.getAttribute("aria-busy") === "true");
    expect(busy).toHaveLength(1);
    return busy[0];
  };

  it("the first press is busy, keeps the focus, and a second press sends nothing", async () => {
    const user = reader();
    const core = slowCore("press_held_act");
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    const busy = busyButton();
    // It only reads the forge again: nothing is pushed yet.
    await waitFor(() => expect(busy).toHaveTextContent(/^Checking with the forge…$/));
    expect(busy).toHaveAttribute("aria-disabled", "true");
    expect(busy).toHaveFocus();
    await user.click(busy);
    await user.keyboard("{Enter}");
    expect(core.calls()).toBe(1);
  });

  it("the press that pushes says Pushing…, and its card how long it has run once that is about 2 s", async () => {
    const user = reader();
    const core = slowCore("press_held_act", [once]);
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    await user.click(await screen.findByRole("button", { name: "Yes, push the branch" }));
    const busy = busyButton();
    await waitFor(() => expect(busy).toHaveTextContent(/^Pushing…$/));
    expect(screen.queryByText(/Working for/)).toBeNull();
    expect(await screen.findByText(/^Working for \d+ s\.$/, {}, { timeout: 4_000 })).toBeTruthy();
    // The button's own words never change with the time.
    expect(busy).toHaveTextContent(/^Pushing…$/);
    await user.click(busy);
    expect(core.calls()).toBe(2);
  });

  it("a press that is refused says why, and can be pressed again", async () => {
    const user = reader();
    const core = slowCore("press_held_act");
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    busyButton();
    act(() => core.refuse("the forge did not answer"));
    expect(await screen.findByText(/the forge did not answer/)).toBeTruthy();
    const push = await screen.findByRole("button", { name: "Push the branch" });
    await waitFor(() => expect(push).not.toHaveAttribute("aria-disabled", "true"));
    expect(push).toHaveFocus();
  });

  it("Don't is busy itself while it is sent, and is sent once", async () => {
    const user = reader();
    const core = slowCore("dont_held_act");
    render(<HeldActAsks plane={PLANE} />);
    const dont = await screen.findByRole("button", { name: "Don't" });
    await user.click(dont);
    expect(busyButton()).toBe(dont);
    await user.click(dont);
    expect(core.calls()).toBe(1);
  });
});

/** The core, as a test stands it in: what it listed, and every command it was sent. */
function core(listed: readonly HeldActShown[], answers: Record<string, unknown>) {
  const sent: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    sent.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "held_acts_waiting") return listed;
    if (cmd in answers) {
      const answer = answers[cmd];
      if (answer instanceof Error) throw answer.message;
      return answer;
    }
    return undefined;
  });
  return sent;
}

describe("the two presses", () => {
  it("the first press makes nothing and asks once more; the second names the nonce", async () => {
    const user = reader();
    const sent = vi.fn();
    const first = {
      step: "asks-once-more",
      shown: TAG,
      nonce: "nonce-1",
    };
    const log = core([TAG], {
      press_held_act: (() => undefined) as never,
    });
    clearMocks();
    let calls = 0;
    mockIPC((cmd, args) => {
      log.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      sent(cmd);
      if (cmd === "held_acts_waiting") return calls > 1 ? [] : [TAG];
      if (cmd === "press_held_act") {
        calls += 1;
        return calls === 1 ? first : { step: "done", said: "Made the tag v1.4.0." };
      }
      return undefined;
    });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Make the tag" }));
    expect(await screen.findByText(onceMoreSaid(TAG))).toBeTruthy();
    const firstPress = log.find((one) => one.cmd === "press_held_act");
    expect(firstPress?.args).toMatchObject({ ask: 1, digest: "digest-tag", nonce: null });

    await user.click(screen.getByRole("button", { name: "Yes, make the tag" }));
    expect(await screen.findByText("Made the tag v1.4.0.")).toBeTruthy();
    const presses = log.filter((one) => one.cmd === "press_held_act");
    expect(presses).toHaveLength(2);
    expect(presses[1].args).toMatchObject({ ask: 1, digest: "digest-tag", nonce: "nonce-1" });
  });

  it("Cancel takes the question back without sending anything, and the next press asks afresh", async () => {
    const user = reader();
    const log = core([FORK], {
      press_held_act: { step: "asks-once-more", shown: FORK, nonce: "n" },
    });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Fork it" }));
    await screen.findByText(onceMoreSaid(FORK));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByText(onceMoreSaid(FORK))).toBeNull());
    expect(log.filter((one) => one.cmd === "press_held_act")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Fork it" }));
    await waitFor(() => expect(log.filter((one) => one.cmd === "press_held_act")).toHaveLength(2));
    expect(log.filter((one) => one.cmd === "press_held_act")[1].args).toMatchObject({
      nonce: null,
    });
  });

  it("says the app's sentence where a press did nothing, and keeps the ask", async () => {
    const user = reader();
    core([TAG], { press_held_act: new Error("the ask no longer shows what you pressed") });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Make the tag" }));
    expect(await screen.findByText(/the ask no longer shows what you pressed/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Make the tag" })).toBeTruthy();
  });

  it("an ask whose second sign-in was refused stays, says why and offers the press again", async () => {
    const user = reader();
    const refused =
      "github.com refused the sign-in that allows CI files, so nothing was pushed: Bad credentials (HTTP 401). The ask waits: Allow CI files again if it asks, then press again";
    const waits: HeldActShown = {
      ...CI_PUSH,
      ci_sign_in: {
        account_id: "01J9ACCOUNT",
        login: "octo",
        host: "github.com",
        said: "pushing a CI file needs a second sign-in",
      },
    };
    let presses = 0;
    mockIPC((cmd) => {
      // The core removed the refused sign-in, so the row now waits on a new one.
      if (cmd === "held_acts_waiting") return presses > 1 ? [waits] : [CI_PUSH];
      if (cmd === "press_held_act") {
        presses += 1;
        if (presses === 1) return { step: "asks-once-more", shown: CI_PUSH, nonce: "n" };
        throw refused;
      }
      return undefined;
    });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    await screen.findByText(onceMoreSaid(CI_PUSH));
    await user.click(screen.getByRole("button", { name: "Yes, push the branch" }));
    expect(await screen.findByText(refused)).toBeTruthy();
    await waitFor(() => expect(screen.queryByText(onceMoreSaid(CI_PUSH))).toBeNull());
    // The ask starts over: two presses again, once CI files are allowed.
    expect(await screen.findByRole("button", { name: "Allow CI files" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Push the branch" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Yes, push the branch" })).toBeNull();
  });

  it("the line of an ask that ended with its press can be dismissed", async () => {
    const user = reader();
    const refused =
      "failed: Update is not a fast forward. The ask has ended, and the chat was told";
    let pressed = false;
    mockIPC((cmd) => {
      if (cmd === "held_acts_waiting") return pressed ? [] : [CI_PUSH];
      if (cmd === "press_held_act") {
        pressed = true;
        throw refused;
      }
      return undefined;
    });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    expect(await screen.findByText(refused)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() => expect(screen.queryByText(refused)).toBeNull());
  });

  it("Don't after a refusal leaves no line", async () => {
    const user = reader();
    const refused = "the forge did not do it: Update is not a fast forward";
    let put = false;
    mockIPC((cmd) => {
      if (cmd === "held_acts_waiting") return put ? [] : [CI_PUSH];
      if (cmd === "press_held_act") throw refused;
      if (cmd === "dont_held_act") {
        put = true;
        return true;
      }
      return undefined;
    });
    const { container } = render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    // The ask waits again, with the refusal on its own row.
    expect(await screen.findByText(refused)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Push the branch" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Don't" }));
    await waitFor(() => expect(screen.queryByText(refused)).toBeNull());
    await waitFor(() => expect(container.querySelector("li")).toBeNull());
    expect(screen.queryByRole("button", { name: /Dismiss/ })).toBeNull();
  });

  it("an ask that goes for another reason after a refusal takes its refusal along", async () => {
    const user = reader();
    const refused = "the forge did not do it: Update is not a fast forward";
    let listed: readonly HeldActShown[] = [CI_PUSH];
    mockIPC((cmd) => {
      if (cmd === "held_acts_waiting") return listed;
      if (cmd === "press_held_act") throw refused;
      return undefined;
    });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Push the branch" }));
    expect(await screen.findByText(refused)).toBeTruthy();
    // The chat closed: the core lists the ask no more, and the Asks are read again.
    listed = [];
    act(() => asksMoved(PLANE));
    await waitFor(() => expect(screen.queryByText(refused)).toBeNull());
  });

  it("Don't sends the ask's number and nothing else", async () => {
    const user = reader();
    const log = core([RELEASE], { dont_held_act: true });
    render(<HeldActAsks plane={PLANE} />);
    await user.click(await screen.findByRole("button", { name: "Don't" }));
    await waitFor(() => expect(log.some((one) => one.cmd === "dont_held_act")).toBe(true));
    expect(log.find((one) => one.cmd === "dont_held_act")?.args).toMatchObject({ ask: 2 });
    expect(log.some((one) => one.cmd === "press_held_act")).toBe(false);
  });

  it("draws nothing where no act waits", async () => {
    core([], {});
    const { container } = render(<HeldActAsks plane={PLANE} />);
    await waitFor(() => expect(container.querySelector("li")).toBeNull());
    expect(screen.queryByRole("list", { name: "Held forge acts" })).toBeNull();
  });
});
