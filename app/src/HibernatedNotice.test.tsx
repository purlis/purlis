// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import {
  HibernateRefusedNotice,
  HibernatedNotice,
  UnsentNotice,
  hibernateRefused,
  hibernateRefusedFor,
  useHibernationChanges,
} from "./HibernatedNotice";
import type { ChatHibernation, HandedBack } from "./bindings";
import { HIBERNATION_CHANGED } from "./paneEvents";

/**
 * A chat the person hibernated says so on its pane (SC-4a, #7630), with Resume, its restart on
 * its conversation in one press.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";
const BY_YOU: ChatHibernation = { by: "operator" };

/** A core holding `held` for chat 7. */
function core(held: ChatHibernation | null) {
  let now = held;
  mockIPC((cmd) => (cmd === "chat_hibernated" ? now : null), { shouldMockEvents: true });
  return {
    hibernate: (one: ChatHibernation | null) => {
      now = one;
    },
  };
}

describe("the band of a hibernated chat", () => {
  it("says the chat is hibernated, with Resume", async () => {
    core(BY_YOU);
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    const said = await screen.findByRole("status", { name: "Hibernated" });
    expect(said).toHaveTextContent(
      "This chat is hibernated: its program ended and its conversation is kept. Resume starts it again on its conversation.",
    );
    expect(screen.getByRole("button", { name: "Resume" })).toBeVisible();
  });

  it("asks for the chat's restart on its conversation when Resume is pressed", async () => {
    core(BY_YOU);
    const onResume = vi.fn();
    render(<HibernatedNotice plane={PLANE} session={7} onResume={onResume} />);
    await userEvent.click(await screen.findByRole("button", { name: "Resume" }));
    expect(onResume).toHaveBeenCalledTimes(1);
  });

  it("shows nothing for a chat that is not hibernated", async () => {
    core(null);
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByRole("status", { name: "Hibernated" })).toBeNull();
  });

  it("appears when the core says the chat was hibernated", async () => {
    const held = core(null);
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByRole("status", { name: "Hibernated" })).toBeNull();
    held.hibernate(BY_YOU);
    await act(async () => {
      await emit(HIBERNATION_CHANGED, { plane: PLANE, session: 7 });
    });
    expect(await screen.findByRole("status", { name: "Hibernated" })).toBeVisible();
  });
});

describe("what the person typed into a hibernated chat (SC-4d, #7633)", () => {
  it("is shown on its band, unsent, and again when the core says it changed", async () => {
    const held = core(BY_YOU);
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    const said = await screen.findByRole("status", { name: "Hibernated" });
    expect(said).not.toHaveTextContent("was not sent");
    held.hibernate({ by: "operator", unsent: "go on\r" });
    await act(async () => {
      await emit(HIBERNATION_CHANGED, { plane: PLANE, session: 7, hibernated: true });
    });
    // The band stays up while the read after the change is asked, once the window is painted.
    await waitFor(() =>
      expect(screen.getByRole("status", { name: "Hibernated" })).toHaveTextContent(
        "What you typed since was not sent, and is kept until it wakes: “go on”.",
      ),
    );
  });

  it("says why typing in it did not wake it, as a sentence of its own (SC-4j, #7639)", async () => {
    core({ by: "operator", unsent: "go on\r", not_woken: "the kill switch is thrown" });
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    const said = await screen.findByRole("status", { name: "Hibernated" });
    expect(said).toHaveTextContent(
      "What you typed since was not sent, and is kept until it wakes: “go on”. purlis could not wake it: the kill switch is thrown.",
    );
    expect(screen.getByRole("button", { name: "Resume" })).toBeVisible();
  });

  it("says the reason of the latest refused wake once the core says it changed", async () => {
    const held = core({
      by: "operator",
      unsent: "go on\r",
      not_woken: "the kill switch is thrown",
    });
    render(<HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />);
    await screen.findByText(/the kill switch is thrown/);
    held.hibernate({
      by: "operator",
      unsent: "go on\r",
      not_woken: "its harness would not start.",
    });
    await act(async () => {
      await emit(HIBERNATION_CHANGED, { plane: PLANE, session: 7, hibernated: true });
    });
    // The band stays up while the read after the change is asked, once the window is painted.
    await waitFor(() =>
      expect(screen.getByRole("status", { name: "Hibernated" })).toHaveTextContent(
        "purlis could not wake it: its harness would not start.",
      ),
    );
    expect(screen.getByRole("status", { name: "Hibernated" })).not.toHaveTextContent("kill switch");
  });
});

describe("what a woken chat never read, handed back (SC-4j, #7639)", () => {
  /** A core that is asked nothing about it: what was handed back rides the event itself. */
  function quietCore() {
    const asked: string[] = [];
    mockIPC(
      (cmd) => {
        asked.push(cmd);
        return null;
      },
      { shouldMockEvents: true },
    );
    return asked;
  }

  /** The plane's own listener, mounted whether or not a pane of the chat is. */
  function Plane() {
    useHibernationChanges(PLANE, () => {});
    return null;
  }

  /** A pane's notices for chat `session`. */
  function pane(session: number) {
    return (
      <>
        <HibernatedNotice plane={PLANE} session={session} onResume={() => {}} />
        <UnsentNotice plane={PLANE} session={session} />
      </>
    );
  }

  const BACK: HandedBack = {
    text: "go on\r",
    why: "Its new run ended before it was ready to read it.",
    sessions: [9, 8],
  };

  /** The core telling the window, for each session `back` names, as it does. */
  async function handedBack(back: HandedBack) {
    await act(async () => {
      for (const session of back.sessions) {
        await emit(HIBERNATION_CHANGED, {
          plane: PLANE,
          session,
          hibernated: false,
          handed_back: back,
        });
      }
    });
  }

  it("is shown on the pane once the core says so, unsent, with why, until it is put away", async () => {
    const asked = quietCore();
    render(
      <>
        <Plane />
        {pane(8)}
      </>,
    );
    await handedBack(BACK);
    const said = await screen.findByRole("status", { name: "Not sent" });
    expect(said).toHaveTextContent(
      "This chat was woken, but what you typed before it was ready was not sent: “go on”. Its new run ended before it was ready to read it. Type it again if you still want it.",
    );
    // The notice asks the core nothing: only the band reads the chat's hibernation.
    expect(asked.filter((cmd) => !cmd.startsWith("plugin:event|"))).toEqual(
      asked.filter((cmd) => cmd === "chat_hibernated"),
    );
    await userEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    expect(screen.queryByRole("status", { name: "Not sent" })).toBeNull();
  });

  it("is kept when no pane of the chat is mounted as the core says so, and shown once one is", async () => {
    // SC-4j fix round 4, B1: the person typed into a hibernated chat and switched tabs while it
    // woke; its woken run ended before its first hook. Only the plane heard it.
    quietCore();
    const { rerender } = render(<Plane />);
    await handedBack(BACK);
    rerender(
      <>
        <Plane />
        {pane(9)}
      </>,
    );
    expect(await screen.findByRole("status", { name: "Not sent" })).toHaveTextContent("go on");
    await userEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
  });

  it("is still shown once the pane swaps to the woken run, and put away from both", async () => {
    quietCore();
    const { rerender } = render(
      <>
        <Plane />
        {pane(8)}
      </>,
    );
    await handedBack(BACK);
    await screen.findByRole("status", { name: "Not sent" });
    rerender(
      <>
        <Plane />
        {pane(9)}
      </>,
    );
    expect(await screen.findByRole("status", { name: "Not sent" })).toHaveTextContent("go on");
    await userEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    expect(screen.queryByRole("status", { name: "Not sent" })).toBeNull();
    rerender(
      <>
        <Plane />
        {pane(8)}
      </>,
    );
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByRole("status", { name: "Not sent" })).toBeNull();
  });
});

describe("why a chat was not hibernated (#7677)", () => {
  it("goes once a later Hibernate takes, so the pane never shows it beside the band", async () => {
    const held = core(null);
    render(
      <>
        <HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />
        <HibernateRefusedNotice plane={PLANE} session={7} />
      </>,
    );
    act(() => hibernateRefused(PLANE, 7, "Not hibernated: this chat is asking you something."));
    expect(await screen.findByRole("status", { name: "Not hibernated" })).toBeVisible();
    held.hibernate(BY_YOU);
    await act(async () => {
      await emit(HIBERNATION_CHANGED, { plane: PLANE, session: 7, hibernated: true });
    });
    expect(await screen.findByRole("status", { name: "Hibernated" })).toBeVisible();
    expect(screen.queryByRole("status", { name: "Not hibernated" })).toBeNull();
  });

  it("is never said for a chat already hibernated: its pane reads it again and shows the band", async () => {
    // #8235: no hibernation moved, so the core tells the window nothing to read again by.
    const held = core(null);
    render(
      <>
        <HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />
        <HibernateRefusedNotice plane={PLANE} session={7} />
      </>,
    );
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByRole("status", { name: "Hibernated" })).toBeNull();
    held.hibernate(BY_YOU);
    act(() => hibernateRefusedFor(PLANE, 7, "hibernated"));
    expect(await screen.findByRole("status", { name: "Hibernated" })).toBeVisible();
    expect(screen.queryByRole("status", { name: "Not hibernated" })).toBeNull();
  });

  // #8317: a Hibernate that fails says its refusal by `hibernateRefused`, as `PlaneView`'s
  // `hibernateChat` does, with the core's error, or with what was thrown. The chat's answer is
  // the one already held, so only reading whether a refusal is held puts it away.
  it.each([
    ["fails with an error", "The core could not reach the chat's host."],
    ["throws", "purlis could not hibernate the chat: Error: the window went away"],
  ])(
    "is never left beside the band when a Hibernate on a chat already hibernated %s",
    async (_path, why) => {
      core(BY_YOU);
      render(
        <>
          <HibernatedNotice plane={PLANE} session={7} onResume={() => {}} />
          <HibernateRefusedNotice plane={PLANE} session={7} />
        </>,
      );
      expect(await screen.findByRole("status", { name: "Hibernated" })).toBeVisible();
      act(() => hibernateRefused(PLANE, 7, why));
      await waitFor(() =>
        expect(screen.queryByRole("status", { name: "Not hibernated" })).toBeNull(),
      );
      expect(screen.getByRole("status", { name: "Hibernated" })).toBeVisible();
    },
  );

  it("says any other reason in its words", async () => {
    core(null);
    render(<HibernateRefusedNotice plane={PLANE} session={9} />);
    act(() => hibernateRefusedFor(PLANE, 9, "paused"));
    expect(await screen.findByRole("status", { name: "Not hibernated" })).toHaveTextContent(
      "this chat is paused",
    );
  });

  it("stays on the pane of a chat that is still not hibernated, until it is put away", async () => {
    core(null);
    render(<HibernateRefusedNotice plane={PLANE} session={8} />);
    act(() =>
      hibernateRefused(PLANE, 8, "Not hibernated: this chat is paused. Let it go on first."),
    );
    expect(await screen.findByRole("status", { name: "Not hibernated" })).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("status", { name: "Not hibernated" })).toBeNull();
  });
});
