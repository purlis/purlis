// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import { forgetPools } from "../pools";
import { NativeHost } from "./NativeHost";

const KEY = {
  fingerprint: "SHA256:abc",
  algorithm: "ecdsa-sha2-nistp256",
  file: "/etc/ssh/ssh_host_ecdsa_key.pub",
  says: "This is the key build-box shows, and your SSH already knows it for build-box.",
};
const ROW = { name: "box", route: "ssh://ada@build-box:2222", fingerprint: KEY.fingerprint };

/** The core, answering what `more` says over a machine that shows {@link KEY} and is added. */
function core(more: Record<string, () => unknown> = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd in more) return more[cmd]?.();
    if (cmd === "native_host_key") return KEY;
    if (cmd === "add_native_host") return ROW;
    if (cmd === "docker_pools") return { pools: [], clusters: [], native: [ROW] };
    return null;
  });
  return { calls, sent: (cmd: string) => calls.filter((one) => one.cmd === cmd) };
}

afterEach(() => {
  cleanup();
  clearMocks();
  forgetPools();
});

async function connect() {
  await userEvent.type(screen.getByRole("textbox", { name: "Pool name" }), "box");
  await userEvent.type(
    screen.getByRole("textbox", { name: "The machine's address" }),
    "ada@build-box:2222",
  );
  await userEvent.click(screen.getByRole("button", { name: "Connect" }));
}

describe("a Linux machine without Docker, added in Pool setup (#10266)", () => {
  it("shows the machine's key and adds nothing until the person trusts it", async () => {
    const { sent } = core();
    render(<NativeHost />);
    await connect();
    await screen.findByText(KEY.fingerprint);
    // What the person's SSH knows of it, and the check in the file of its own type.
    expect(screen.getByText(KEY.says)).toBeVisible();
    expect(screen.getByText(`ssh-keygen -lf ${KEY.file}`)).toBeVisible();
    // The button pressed is gone: the keyboard is on what came of it.
    expect(screen.getByRole("heading", { name: "Check it's the right machine" })).toHaveFocus();
    expect(sent("native_host_key")[0]?.args).toEqual({
      name: "box",
      on: "ssh://ada@build-box:2222",
    });
    expect(sent("add_native_host")).toEqual([]);
  });

  it("keeps the address as it was asked about while its key is read", async () => {
    core({ native_host_key: () => new Promise(() => undefined) });
    render(<NativeHost />);
    await connect();
    const address = screen.getByRole("textbox", { name: "The machine's address" });
    await userEvent.type(address, "0");
    expect(address).toHaveValue("ada@build-box:2222");
  });

  it("adds it with the key that was shown, and offers a chat there", async () => {
    const { sent } = core();
    const start = vi.fn();
    render(<NativeHost onStartChat={start} />);
    await connect();
    // The check on the machine reads the file of the key it showed.
    expect(await screen.findByText(`ssh-keygen -lf ${KEY.file}`)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Trust and add" }));
    await screen.findByText("Pool box is ready");
    expect(sent("add_native_host")[0]?.args).toEqual({
      adding: { name: "box", on: "ssh://ada@build-box:2222", trust: KEY.fingerprint },
    });
    await userEvent.click(screen.getByRole("button", { name: "Start a chat…" }));
    expect(start).toHaveBeenCalledWith("box");
  });

  it("says while a machine is being added, so the step can stay on it", async () => {
    let answer: () => void = () => undefined;
    core({ add_native_host: () => new Promise((done) => (answer = () => done(ROW))) });
    const adding = vi.fn();
    render(<NativeHost onAdding={adding} />);
    await connect();
    await userEvent.click(await screen.findByRole("button", { name: "Trust and add" }));
    await screen.findByText(/Installing purlis on build-box/);
    expect(adding.mock.calls).toEqual([[true]]);
    answer();
    await screen.findByText("Pool box is ready");
    expect(adding.mock.calls).toEqual([[true], [false]]);
  });

  it("counts the seconds of an install, and says a sign-in may wait on the person", async () => {
    core({ add_native_host: () => new Promise(() => undefined) });
    render(<NativeHost />);
    await connect();
    await userEvent.click(await screen.findByRole("button", { name: "Trust and add" }));
    expect(await screen.findByText(/approve a sign-in, approve it there/)).toBeInTheDocument();
    expect(await screen.findByText("1 s", undefined, { timeout: 3000 })).toBeInTheDocument();
  });

  it("says why a machine could not be met, and keeps what was typed", async () => {
    core({
      native_host_key: () => {
        throw "build-box did not answer";
      },
    });
    render(<NativeHost />);
    await connect();
    await screen.findByText("build-box did not answer");
    expect(screen.getByRole("textbox", { name: "Pool name" })).toHaveValue("box");
  });

  it("says why a machine was not added, and lets the person try again", async () => {
    core({
      add_native_host: () => {
        throw "systemd did not answer there";
      },
    });
    render(<NativeHost />);
    await connect();
    await userEvent.click(await screen.findByRole("button", { name: "Trust and add" }));
    await screen.findByText("systemd did not answer there");
    expect(screen.getByRole("button", { name: "Trust and add" })).toBeEnabled();
  });

  it("goes back to the address where the key is not the machine's", async () => {
    const { sent } = core();
    render(<NativeHost />);
    await connect();
    await userEvent.click(await screen.findByRole("button", { name: "This isn't it" }));
    expect(screen.getByRole("heading", { name: "Which machine?" })).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "The machine's address" })).toHaveValue(
      "ada@build-box:2222",
    );
    expect(sent("add_native_host")).toEqual([]);
  });
});
