// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupStep } from "../bindings";
import { IdentityStep } from "./IdentityStep";

const SIGNED_OUT: PoolSetupStep = {
  took_ms: null,
  id: "identity",
  name: "Forge sign-in",
  state: "current",
  line: null,
  findings: ["You aren't signed in to github.com."],
  next: {
    id: "sign-in-to-forge",
    label: "Sign in to github.com",
    does: "Signs you in to github.com in your browser, as Settings › Accounts does. Its token stays in this machine's keychain.",
    command: null,
    url: null,
  },
  skippable: true,
  also: null,
  parts: [],
  admin: null,
  undo: null,
  prefill: null,
  see: null,
  other: null,
  machine: null,
  cause: null,
  checks: [],
  forge: { kind: "github", host: "github.com", browser: true },
};

const SIGNED_IN: PoolSetupStep = {
  ...SIGNED_OUT,
  state: "done",
  line: "octocat on github.com",
  findings: [],
  next: null,
  forge: null,
};

/** The core's commands of Agent identity and GitLab access: refused since One login (#7302). */
const REFUSED_ROUTE = /^(agent_identit|gitlab_access)/;

function core(more: Record<string, (args: unknown) => unknown> = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd in more) return more[cmd]?.(args);
    if (cmd === "forge_device_sign_in_start")
      return { user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device" };
    // What the core says a token needs, as it always answers.
    if (cmd === "forge_token_help") {
      const { host } = args as { host: string };
      return { host, scopes: ["repo", "read:org"], create_at: `https://${host}/settings/tokens` };
    }
    return null;
  });
  return calls;
}

const draw = (step: PoolSetupStep) => {
  const props = { changed: vi.fn(), onNext: vi.fn() };
  render(<IdentityStep step={step} pool="dev-box" plane="p" {...props} />);
  return props;
};

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("IdentityStep", () => {
  it("offers a signed-out person Sign in, and never Create the GitHub App", () => {
    core();
    draw(SIGNED_OUT);
    expect(screen.getByRole("heading", { name: "Sign in to github.com" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in to github.com" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Create the GitHub App" })).toBeNull();
    expect(screen.queryByText(/GitHub App/)).toBeNull();
    expect(screen.queryByText(/never reaches a chat/)).toBeNull();
  });

  it("runs the sign-in in place, on the host the core names", async () => {
    const calls = core();
    draw(SIGNED_OUT);
    await userEvent.click(screen.getByRole("button", { name: "Sign in to github.com" }));
    await waitFor(() =>
      expect(calls.some((call) => call.cmd === "forge_device_sign_in_start")).toBe(true),
    );
    expect(calls.find((call) => call.cmd === "forge_device_sign_in_start")?.args).toMatchObject({
      host: "github.com",
    });
  });

  it("signs in with a token where the host has no application for a browser sign-in", async () => {
    const calls = core();
    draw({
      ...SIGNED_OUT,
      next: {
        id: "sign-in-to-forge",
        label: "Sign in to ghe.acme.internal",
        does: "Signs you in to ghe.acme.internal with a token you make there.",
        command: null,
        url: null,
      },
      forge: { kind: "github", host: "ghe.acme.internal", browser: false },
    });
    expect(screen.queryByRole("button", { name: "Sign in with a token…" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Sign in to ghe.acme.internal" }));
    expect(await screen.findByDisplayValue("ghe.acme.internal")).toBeTruthy();
    expect(calls.some((call) => call.cmd === "forge_device_sign_in_start")).toBe(false);
  });

  it("says a chat on a pool uses the sign-in, and that Try it checks it there", () => {
    core();
    draw(SIGNED_IN);
    expect(
      screen.getByText(
        "In a chat on a pool, gh and git push use your sign-in. Try it checks both on the pool's runner.",
      ),
    ).toBeTruthy();
    expect(screen.queryByText(/token connection/)).toBeNull();
  });

  it("never calls Agent identity's or GitLab access's refused routes, in any state", async () => {
    const calls = core();
    const states: PoolSetupStep[] = [
      SIGNED_OUT,
      SIGNED_IN,
      { ...SIGNED_OUT, state: "skipped", next: null, findings: [] },
      {
        ...SIGNED_OUT,
        forge: null,
        next: {
          id: "check-again",
          label: "Check again",
          does: "Reads your accounts again. It changes nothing.",
          command: null,
          url: null,
        },
      },
    ];
    for (const step of states) {
      const { unmount } = render(
        <IdentityStep step={step} pool="dev-box" plane="p" changed={vi.fn()} onNext={vi.fn()} />,
      );
      for (const button of screen.queryAllByRole("button")) await userEvent.click(button);
      unmount();
    }
    expect(calls.filter((call) => REFUSED_ROUTE.test(call.cmd))).toEqual([]);
  });

  it("shows a signed-in person as done, with the account chats use", async () => {
    core();
    const { onNext } = draw(SIGNED_IN);
    expect(screen.getByRole("heading", { name: "Signed in" })).toBeTruthy();
    expect(screen.getByText(/octocat on github\.com/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Sign in to/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Continue to Try it" }));
    expect(onNext).toHaveBeenCalled();
  });

  it("can be skipped, and says so to the core", async () => {
    const calls = core();
    const { changed } = draw(SIGNED_OUT);
    await userEvent.click(screen.getByRole("button", { name: "Skip for now" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(calls.find((call) => call.cmd === "pool_setup_skip")?.args).toEqual({
      pool: "dev-box",
      step: "identity",
      skipped: true,
    });
  });

  it("offers to come back to a step that was skipped", async () => {
    const calls = core();
    const { changed } = draw({ ...SIGNED_OUT, state: "skipped", next: null, findings: [] });
    expect(screen.getByText("You skipped this for now")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Set it up now" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(calls.find((call) => call.cmd === "pool_setup_skip")?.args).toEqual({
      pool: "dev-box",
      step: "identity",
      skipped: false,
    });
  });

  it("says a host purlis knows no forge at plainly, and checks again", async () => {
    core();
    const { changed } = draw({
      ...SIGNED_OUT,
      forge: null,
      findings: ["Your repos are on bitbucket.org, and purlis knows no forge there."],
      next: {
        id: "check-again",
        label: "Check again",
        does: "Reads your accounts again. It changes nothing.",
        command: null,
        url: null,
      },
    });
    expect(screen.getByText(/bitbucket\.org/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(changed).toHaveBeenCalled();
  });
});

describe("Skip for now (#10789)", () => {
  it("says why the call was rejected, and can be pressed again", async () => {
    core({
      pool_setup_skip: () => {
        throw new Error("the core went away");
      },
    });
    render(
      <IdentityStep
        step={SIGNED_OUT}
        pool="dev-box"
        plane="p"
        changed={() => {}}
        onNext={() => {}}
      />,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Skip for now" }));
    expect(await screen.findByText(/the core went away/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Skip for now" })).not.toHaveAttribute(
      "aria-disabled",
    );
  });
});
