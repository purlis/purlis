// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupCheck, PoolSetupStep } from "../bindings";
import { TryStep } from "./TryStep";

/** A line of Try it, said of what its title names, as the core tags it. */
const check = (verdict: string, title: string, more: string | null = null): PoolSetupCheck => ({
  took_ms: null,
  waiting_on: null,
  about: /forge|\bgh\b/i.test(title) ? "identity" : /signed in/.test(title) ? "signins" : "chat",
  verdict,
  title,
  more,
});

const READY: PoolSetupStep = {
  took_ms: null,
  id: "try",
  name: "Try it",
  state: "current",
  line: null,
  findings: [],
  next: {
    id: "start-test-chat",
    label: "Start a test chat",
    does: "Starts a real chat on dev-box.",
    command: null,
    url: null,
  },
  skippable: false,
  also: null,
  parts: [],
  admin: null,
  undo: null,
  prefill: null,
  forge: null,
  see: null,
  other: null,
  machine: null,
  cause: null,
  checks: [
    check("todo", "A chat starts on dev-box"),
    check("ok", "work is signed in"),
    check("todo", "You're signed in to your forge"),
  ],
};

const PASSED: PoolSetupStep = {
  ...READY,
  state: "done",
  next: null,
  checks: [
    check("ok", "A chat started on dev-box"),
    check("ok", "work is signed in"),
    check("ok", "You're signed in to your forge: octocat on github.com"),
  ],
};

function core(more: Record<string, (args: unknown) => unknown> = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd in more) return more[cmd]?.(args);
    return null;
  });
  return calls;
}

const draw = (step: PoolSetupStep, workspace?: string) => {
  const props = { changed: vi.fn(), onGo: vi.fn(), onOpenChat: vi.fn() };
  render(<TryStep step={step} pool="dev-box" plane="p" workspace={workspace} {...props} />);
  return props;
};

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The press at work is the button called `name`, with its mark, and it takes no second press. */
const atWork = (name: string) =>
  waitFor(() => {
    const button = screen.getByRole("button", { name: new RegExp(`^${name}`) });
    expect(button.querySelector(".spinning")).not.toBeNull();
    expect(button).toHaveAttribute("aria-disabled", "true");
  });

describe("TryStep", () => {
  it("starts a real chat only on its own button", async () => {
    const calls = core({
      pool_setup_try: () => ({ failed: null, cancelled: false, forge: [], workspace: "web" }),
    });
    const { changed } = draw(READY);
    expect(calls.some((call) => call.cmd === "pool_setup_try")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(calls.find((call) => call.cmd === "pool_setup_try")?.args).toEqual({
      plane: "p",
      pool: "dev-box",
      workspace: null,
    });
  });

  it("starts its chat in the workspace the tab is filed in", async () => {
    const calls = core({
      pool_setup_try: () => ({ failed: null, cancelled: false, forge: [], workspace: "web" }),
    });
    const { changed } = draw(READY, "web");
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(calls.find((call) => call.cmd === "pool_setup_try")?.args).toEqual({
      plane: "p",
      pool: "dev-box",
      workspace: "web",
    });
  });

  it("says what is happening while the chat starts, and can't be pressed twice", async () => {
    core({ pool_setup_try: () => new Promise(() => undefined) });
    draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    expect(await screen.findByRole("heading", { name: "Trying it for real" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("Starting a chat on dev-box");
    // Only the chat's start is under way: what the try doesn't check doesn't spin.
    const lines = within(screen.getByRole("list", { name: "The checks" }));
    expect(lines.getByText(/A chat starts on dev-box/).closest("li")?.textContent).toMatch(
      /Running/,
    );
    expect(
      lines.getByText(/You're signed in to your forge/).closest("li")?.textContent,
    ).not.toMatch(/Running/);
    const busy = await screen.findByRole("button", { name: "Starting a test chat" });
    expect(busy.hasAttribute("disabled") || busy.getAttribute("aria-disabled") === "true").toBe(
      true,
    );
  });

  it("can be cancelled while its chat starts, and goes back to its start with nothing kept", async () => {
    let answer: (tried: unknown) => void = () => undefined;
    const calls = core({
      pool_setup_try: () => new Promise((resolve) => (answer = resolve)),
      pool_setup_try_cancel: () => {
        answer({ failed: null, cancelled: true, workspace: null });
        return null;
      },
    });
    const { changed } = draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(calls.find((call) => call.cmd === "pool_setup_try_cancel")?.args).toEqual({
      pool: "dev-box",
    });
    expect(await screen.findByRole("button", { name: "Start a test chat" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Try it for real" })).toBeTruthy();
    expect(screen.queryByText("What happened")).toBeNull();
    expect(changed).not.toHaveBeenCalled();
  });

  it("cancels a try still under way when the person leaves the step", async () => {
    const calls = core({ pool_setup_try: () => new Promise(() => undefined) });
    draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await screen.findByRole("button", { name: "Cancel" });
    cleanup();
    expect(calls.some((call) => call.cmd === "pool_setup_try_cancel")).toBe(true);
  });

  it("cancels nothing when the person leaves a step with no try under way", () => {
    const calls = core();
    draw(READY);
    cleanup();
    expect(calls.some((call) => call.cmd === "pool_setup_try_cancel")).toBe(false);
  });

  it("adds the link's measured round trip to what was checked, on a pool on another machine", async () => {
    let step = READY;
    core({
      pool_setup_try: () => ({
        failed: null,
        cancelled: false,
        forge: [],
        workspace: "web",
        link: {
          about: "link",
          verdict: "ok",
          title: "A docker command on build-box answers in 48 ms, from start to answer.",
          more: null,
        },
      }),
    });
    const props = { changed: vi.fn(), onGo: vi.fn(), onOpenChat: vi.fn() };
    const { rerender } = render(<TryStep step={step} pool="dev-box" plane="p" {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await waitFor(() => expect(props.changed).toHaveBeenCalled());
    step = PASSED;
    rerender(<TryStep step={step} pool="dev-box" plane="p" {...props} />);
    const lines = within(screen.getByRole("list", { name: "What was checked" }));
    expect(lines.getAllByRole("listitem")).toHaveLength(4);
    expect(
      lines.getByText("A docker command on build-box answers in 48 ms, from start to answer."),
    ).toBeTruthy();
    expect(screen.getByRole("heading", { name: "dev-box is ready" })).toBeTruthy();
  });

  it("ends on what passed, with one button to open a chat there", async () => {
    core();
    const { onOpenChat } = draw(PASSED);
    expect(screen.getByRole("heading", { name: "dev-box is ready" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Open a chat on dev-box" }));
    expect(onOpenChat).toHaveBeenCalled();
  });

  it("says gh and git push beside the chat, and never reads them as passed where they weren't", async () => {
    core({
      pool_setup_try: () => ({
        failed: null,
        cancelled: false,
        workspace: "web",
        forge: [
          {
            about: "identity",
            verdict: "ok",
            title: "gh works as your sign-in",
            more: null,
          },
          {
            about: "identity",
            verdict: "missing",
            title: "git push to acme/app failed on the pool's runner",
            more: "The forge refused a push to this repository.",
          },
        ],
      }),
    });
    const props = { changed: vi.fn(), onGo: vi.fn(), onOpenChat: vi.fn() };
    const { rerender } = render(<TryStep step={READY} pool="dev-box" plane="p" {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await waitFor(() => expect(props.changed).toHaveBeenCalled());
    rerender(<TryStep step={PASSED} pool="dev-box" plane="p" {...props} />);

    expect(screen.getByText("gh works as your sign-in")).toBeTruthy();
    expect(screen.getByText("git push to acme/app failed on the pool's runner")).toBeTruthy();
    expect(screen.queryByText("Everything passed")).toBeNull();
  });

  it("opens a chat in the workspace its test chat started in", async () => {
    let step = READY;
    core({
      pool_setup_try: () => ({ failed: null, cancelled: false, forge: [], workspace: "web" }),
    });
    const props = { changed: vi.fn(), onGo: vi.fn(), onOpenChat: vi.fn() };
    const { rerender } = render(<TryStep step={step} pool="dev-box" plane="p" {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await waitFor(() => expect(props.changed).toHaveBeenCalled());
    step = PASSED;
    rerender(<TryStep step={step} pool="dev-box" plane="p" {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Open a chat on dev-box" }));
    expect(props.onOpenChat).toHaveBeenCalledWith("web");
  });

  it("never reads as done where a check was skipped", () => {
    core();
    draw({
      ...PASSED,
      checks: [...PASSED.checks, check("skip", "Forge sign-in was skipped")],
    });
    expect(screen.getByRole("heading", { name: "dev-box works, except for this" })).toBeTruthy();
    expect(screen.queryByText("Everything passed")).toBeNull();
    const lines = screen.getByRole("list", { name: "What was checked" });
    expect(within(lines).getByText(/Skipped/)).toBeTruthy();
  });

  it("keeps a failure on this step, says what happened, and sends the person where to fix it", async () => {
    core({
      pool_setup_try: () => ({
        failed: { why: "work isn't signed in on this pool.", step: "signins" },
        cancelled: false,
        forge: [],
      }),
    });
    const { onGo, changed } = draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    expect(await screen.findByText("work isn't signed in on this pool.")).toBeTruthy();
    expect(changed).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Go to Sign-ins" }));
    expect(onGo).toHaveBeenCalledWith("signins");
  });

  it("can be tried again beside the step it sends the person to", async () => {
    let tries = 0;
    core({
      pool_setup_try: () => {
        tries += 1;
        return tries === 1
          ? {
              failed: { why: "work isn't signed in on this pool.", step: "signins" },
              cancelled: false,
              forge: [],
            }
          : { failed: null, cancelled: false, forge: [], workspace: "web" };
      },
    });
    const { changed } = draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
  });

  it("reads as passed only where every check passed", () => {
    core();
    draw(PASSED);
    expect(screen.getByText("Everything passed")).toBeTruthy();
  });

  it("tries again here after a failure with nothing else to fix", async () => {
    let tries = 0;
    const calls = core({
      pool_setup_try: () => {
        tries += 1;
        if (tries === 1) throw "the runner didn't answer";
        return { failed: null, cancelled: false, forge: [], workspace: "web" };
      },
    });
    const { changed } = draw(READY);
    await userEvent.click(screen.getByRole("button", { name: "Start a test chat" }));
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(calls.filter((call) => call.cmd === "pool_setup_try")).toHaveLength(2);
  });
});

describe("TryStep's proof, in Pools (#9925)", () => {
  it("has Pools read again once the try passes, so the pool's row knows a chat has started there", async () => {
    const calls = core({ docker_pools: () => ({ pools: [] }) });
    draw(PASSED);
    await waitFor(() => expect(calls.some((call) => call.cmd === "docker_pools")).toBe(true));
  });

  it("leaves Pools as they are before the try passes", async () => {
    const calls = core({ pool_setup_code_size: () => null });
    draw(READY);
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "pool_setup_code_size")).toBe(true),
    );
    expect(calls.some((call) => call.cmd === "docker_pools")).toBe(false);
  });
});

describe("TryStep's measure of this workspace's code (#9925)", () => {
  const over = {
    workspace: "smart-ide",
    clone: "purlis",
    mib: 2550,
    limit_mib: 1024,
    over: {
      key: "codeSize",
      said: "it needs 2550 MiB, over this pool's limit of 1024 MiB (Largest code sent to a runner): raise it to 3200 MiB",
      raise_to: 3200,
      older_runner: null,
    },
  };

  it("measures the workspace the tab is filed in, against the pool", async () => {
    const calls = core({ pool_setup_code_size: () => null });
    draw(READY, "web");
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "pool_setup_code_size")?.args).toEqual({
        plane: "p",
        pool: "dev-box",
        workspace: "web",
      }),
    );
  });

  it("says nothing where the largest clone fits the pool's limit", async () => {
    const calls = core({
      pool_setup_code_size: () => ({ ...over, mib: 900, limit_mib: null, over: null }),
    });
    draw(READY);
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "pool_setup_code_size")).toBe(true),
    );
    expect(screen.queryByText(/is over/)).toBeNull();
  });

  it("names the clone over the limit, and says the raise only on its button", async () => {
    core({ pool_setup_code_size: () => over });
    draw(READY);
    expect(await screen.findByText("purlis is over dev-box's code limit")).toBeTruthy();
    expect(
      screen.getByText(/purlis holds 2550 MiB, over dev-box's limit of 1024 MiB\./),
    ).toBeTruthy();
    expect(screen.queryByText(/raise it to/)).toBeNull();
    expect(screen.getByRole("button", { name: "Raise the limit to 3200 MiB" })).toBeTruthy();
  });

  it("raises the limit on a press, says so, and keeps the keyboard there", async () => {
    let raised = false;
    const calls = core({
      pool_setup_code_size: () => (raised ? { ...over, limit_mib: null, over: null } : over),
      pool_limit_set: () => {
        raised = true;
        return null;
      },
    });
    draw(READY);
    await userEvent.click(
      await screen.findByRole("button", { name: "Raise the limit to 3200 MiB" }),
    );

    const said = await screen.findByRole("status");
    expect(said.textContent).toBe("dev-box's code limit is now 3200 MiB.");
    await waitFor(() => expect(document.activeElement).toBe(said));
    expect(screen.queryByText(/is over/)).toBeNull();
    expect(calls.find((call) => call.cmd === "pool_limit_set")?.args).toEqual({
      pool: "dev-box",
      key: "codeSize",
      value: 3200,
    });
  });

  it("never lets an older measure that answers late cover a newer one", async () => {
    let answerTheFirst: (measured: typeof over) => void = () => {};
    let asked = 0;
    core({
      pool_setup_code_size: () => {
        asked += 1;
        if (asked === 1) return new Promise((answer) => (answerTheFirst = answer));
        return { ...over, limit_mib: null, over: null };
      },
      pool_limit_set: () => null,
    });
    const { rerender } = render(
      <TryStep
        step={READY}
        pool="dev-box"
        plane="p"
        changed={vi.fn()}
        onGo={vi.fn()}
        onOpenChat={vi.fn()}
      />,
    );
    // A new workspace asks again; its answer comes first.
    rerender(
      <TryStep
        step={READY}
        pool="dev-box"
        plane="p"
        workspace="web"
        changed={vi.fn()}
        onGo={vi.fn()}
        onOpenChat={vi.fn()}
      />,
    );
    await waitFor(() => expect(asked).toBe(2));

    answerTheFirst(over);

    await new Promise((settle) => setTimeout(settle, 50));
    expect(screen.queryByText(/is over/)).toBeNull();
  });

  it("still says code over the most a limit can be, with nothing to raise it to", async () => {
    core({
      pool_setup_code_size: () => ({
        ...over,
        mib: 70000,
        over: {
          ...over.over,
          said: "it needs 70000 MiB, over this pool's limit of 1024 MiB (Largest code sent to a runner), more than this limit can be: send less than 65536 MiB",
          raise_to: null,
        },
      }),
    });
    draw(READY);
    expect(await screen.findByText("purlis is over dev-box's code limit")).toBeTruthy();
    expect(screen.getByText(/more than this limit can be/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Raise the limit/ })).toBeNull();
  });
});

describe("Raise the limit (#10789)", () => {
  it("keeps the keyboard while it works, and shows it", async () => {
    core({
      pool_setup_code_size: () => ({
        workspace: "web",
        clone: "web",
        mib: 300,
        limit_mib: 256,
        over: { key: "code_mib", raise_to: 512, said: "" },
      }),
      pool_limit_set: () => new Promise(() => {}),
    });
    draw(READY, "web");
    const raise = await screen.findByRole("button", { name: "Raise the limit to 512 MiB" });
    await userEvent.click(raise);
    await atWork("Raise the limit to 512 MiB");
    expect(raise).toHaveFocus();
  });
});
