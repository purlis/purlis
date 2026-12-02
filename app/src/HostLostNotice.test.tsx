// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { HostLostNotice } from "./HostLostNotice";
import { LOST } from "./paneEvents";
import type { LostChat } from "./bindings";

/**
 * A chat whose program ended with its session host says so on its pane (#2007): how its run
 * was left, failed or hibernated, and Resume, its restart on its conversation in one click.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

const FAILED: LostChat = {
  plane: PLANE,
  session: 7,
  left_in: "failed",
  resumable: true,
  with_the_runner: false,
  pool_forgotten: false,
  left_behind_in: null,
  ended: null,
};
const HIBERNATED: LostChat = { ...FAILED, left_in: "hibernated" };
const NO_CONVERSATION: LostChat = { ...FAILED, resumable: false };

/** A core holding `held` for chat 7. */
function core(held: LostChat | null) {
  const asked: { cmd: string; args: unknown }[] = [];
  let now = held;
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args });
      if (cmd === "chat_lost_with_the_host") return now;
      if (cmd === "put_away_lost_chat") {
        now = null;
        return null;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    pressed: () => asked.filter((one) => one.cmd !== "chat_lost_with_the_host"),
    lose: (one: LostChat) => {
      now = one;
    },
  };
}

const notice = () => screen.findByRole("status", { name: "Session host stopped" });

describe("the Notice of a chat lost with its session host", () => {
  it("says a chat that ended with a gone runner lost its conversation, with no Resume", async () => {
    core({ ...HIBERNATED, resumable: false, with_the_runner: true });
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    const said = await screen.findByRole("status", { name: "Ended with its runner" });
    expect(said).toHaveTextContent(
      "This chat ended with its pool's runner, which this machine no longer keeps, and its conversation was on that runner. Start a new chat to go on.",
    );
    expect(said).not.toHaveTextContent("nothing was lost");
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  });

  it("says a chat on a forgotten pool ended with Pool forgotten, with no Resume (#7187)", async () => {
    core({ ...HIBERNATED, resumable: false, pool_forgotten: true });
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    const said = await screen.findByRole("status", { name: "Pool forgotten" });
    expect(said).toHaveTextContent("its pool was forgotten on this machine");
    expect(said).toHaveTextContent("Start a new chat to go on.");
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  });

  it("says a chat whose runner was left behind on another engine is not lost, with no Resume (#8473)", async () => {
    core({ ...HIBERNATED, resumable: false, left_behind_in: "purlis-runner-builds-home" });
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    const said = await screen.findByRole("status", { name: "Runner left behind" });
    expect(said).toHaveTextContent(
      "This chat ended because purlis left its pool's runner behind on another Docker engine. Its conversation is still there, in that runner's home, the volume purlis-runner-builds-home, which purlis no longer reaches. Removing that volume deletes the conversation; `purlis pool left-behind` lists it. Start a new chat to go on.",
    );
    expect(said).not.toHaveTextContent("no longer keeps");
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  });

  it("names no home once the window comes back after the runner left behind was removed (#8581)", async () => {
    const left = { ...HIBERNATED, resumable: false, left_behind_in: "purlis-runner-builds-home" };
    const { lose } = core(left);
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    await screen.findByRole("status", { name: "Runner left behind" });

    // `purlis pool left-behind --remove`, run from a terminal, tells the app nothing: the core
    // judges the mark as it is read, and the window reads again as it comes back.
    lose({ ...left, with_the_runner: true, left_behind_in: null });
    act(() => void window.dispatchEvent(new Event("focus")));

    const said = await screen.findByRole("status", { name: "Ended with its runner" });
    expect(said).not.toHaveTextContent("purlis-runner-builds-home");
  });

  it("says a chat lost mid-turn failed, with Resume", async () => {
    core(FAILED);
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    expect(await notice()).toHaveTextContent(
      "purlis's session host stopped unexpectedly in the middle of this chat's turn, so that turn was lost. Resume starts it again on its conversation.",
    );
    expect(screen.getByRole("button", { name: "Resume" })).toBeInTheDocument();
  });

  it("says a chat that waited for you was hibernated and lost nothing", async () => {
    core(HIBERNATED);
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    expect(await notice()).toHaveTextContent(
      "purlis's session host stopped unexpectedly while this chat was waiting for you, so nothing was lost.",
    );
  });

  it("names what a waiting chat had running of its own as ended, never that nothing was lost", async () => {
    core({ ...HIBERNATED, ended: "1 background shell, 1 monitor" });
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    const said = await notice();
    expect(said).toHaveTextContent(
      "purlis's session host stopped unexpectedly while this chat was waiting on work of its own. What it had running of its own ended with the host: 1 background shell, 1 monitor. Resume starts it again on its conversation and tells it what ended.",
    );
    expect(said).not.toHaveTextContent("nothing was lost");
  });

  it("names what a chat lost mid-turn had running of its own as ended too", async () => {
    core({ ...FAILED, ended: "1 background shell" });
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    expect(await notice()).toHaveTextContent(
      "purlis's session host stopped unexpectedly in the middle of this chat's turn, so that turn was lost. What it had running of its own ended with the host: 1 background shell. Resume starts it again on its conversation and tells it what ended.",
    );
  });

  it("resumes the chat in one click and puts the Notice away", async () => {
    const { pressed } = core(HIBERNATED);
    const restart = vi.fn();
    render(<HostLostNotice plane={PLANE} session={7} onRestart={restart} />);
    await notice();

    await userEvent.click(screen.getByRole("button", { name: "Resume" }));

    expect(restart).toHaveBeenCalledTimes(1);
    await waitFor(() =>
      expect(pressed()).toEqual([
        { cmd: "put_away_lost_chat", args: { plane: PLANE, session: 7 } },
      ]),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("status", { name: "Session host stopped" }),
      ).not.toBeInTheDocument(),
    );
  });

  it("offers no Resume for a chat with no conversation to resume", async () => {
    core(NO_CONVERSATION);
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    expect(await notice()).toHaveTextContent("It named no conversation to resume");
    expect(screen.queryByRole("button", { name: "Resume" })).not.toBeInTheDocument();
  });

  it("draws nothing until the chat is lost, and the Notice when the core says so", async () => {
    const { lose } = core(null);
    render(<HostLostNotice plane={PLANE} session={7} onRestart={() => {}} />);
    await act(async () => {});
    expect(screen.queryByRole("status", { name: "Session host stopped" })).not.toBeInTheDocument();

    lose(FAILED);
    await act(async () => {
      await emit(LOST, FAILED);
    });

    expect(await notice()).toHaveTextContent("so that turn was lost");
  });
});
