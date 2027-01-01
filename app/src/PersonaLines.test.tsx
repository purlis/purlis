// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PersonaHosts, SandboxState } from "./bindings";
import { SETTLE_MS } from "./noticeSettle";
import { PersonaHostsNotice } from "./PersonaHostsNotice";
import { PersonaLines } from "./PersonaLines";

/** What a press on a persona's line says when it changed nothing, and to whom (#10177). */

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

/** The person reads what is drawn for longer than an answer that grants waits (#11115). */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

const PLANE = "/home/dev/plane";
const WHY = "purlis changed nothing: devops's tool sentry changed after it was shown.";

const DEVOPS: PersonaHosts = {
  persona: "devops",
  hosts: [],
  reached: [],
  tools: ["sentry-cli with read from vault devops as TOKEN env"],
  digest: "whole",
  allowed: false,
  default: false,
  waiting: false,
  lines: [
    {
      name: "sentry",
      line: "sentry-cli with read from vault devops as TOKEN env",
      digest: "line",
      state: "waiting",
    },
  ],
};

const STATE: SandboxState = {
  on: true,
  offer: false,
  said: null,
  never: [],
  hosts_changed: null,
  presets_changed: null,
  presets: [],
  persona_hosts: [DEVOPS],
  besides: { project_hosts: 0, your_hosts: 0, folders: 0 },
  policy: null,
};

const refusing = () =>
  mockIPC((cmd) => {
    if (cmd === "sandbox_state") return STATE;
    if (cmd === "press_persona_line") throw WHY;
    return null;
  });

describe("a press on a persona's line that changed nothing (#10177)", () => {
  it("is announced where Settings draws the rows, in a region there before it", async () => {
    refusing();
    const onPressed = vi.fn();
    render(<PersonaLines plane={PLANE} one={DEVOPS} revoke onPressed={onPressed} />);
    const region = screen.getByRole("status");
    expect(region).toBeEmptyDOMElement();
    read();
    await userEvent.setup().click(screen.getByRole("button", { name: "Allow devops's sentry" }));
    await waitFor(() => expect(region).toHaveTextContent(WHY));
    expect(onPressed).not.toHaveBeenCalled();
  });

  it("is announced again when the next press is refused with the same words", async () => {
    refusing();
    const user = userEvent.setup();
    render(<PersonaLines plane={PLANE} one={DEVOPS} revoke onPressed={vi.fn()} />);
    const region = screen.getByRole("status");
    const heard: string[] = [];
    new MutationObserver(() => heard.push(String(region.textContent))).observe(region, {
      childList: true,
      characterData: true,
      subtree: true,
    });
    const allow = screen.getByRole("button", { name: "Allow devops's sentry" });
    read();
    await user.click(allow);
    await waitFor(() => expect(heard).toEqual([WHY]));
    await user.click(allow);
    await waitFor(() => expect(heard).toEqual([WHY, "", WHY]));
  });

  it("is announced alone on the arrival Notice, outside the Notice's own live region", async () => {
    refusing();
    render(<PersonaHostsNotice plane={PLANE} />);
    const notice = await screen.findByRole("status", { name: "devops's tools wait for you" });
    await userEvent
      .setup()
      .click(await screen.findByRole("button", { name: "Refuse devops's sentry" }));
    const said = await screen.findByText(WHY);
    expect(said).toHaveAttribute("role", "status");
    expect(notice).not.toContainElement(said);
  });
});

describe("a persona's hosts a policy locks out whole (#10177)", () => {
  const held = { ...DEVOPS, hosts: ["10.0.0.9:6443"], tools: [], lines: null };

  it("are said allowed only where the Allow is of the hosts listed now", () => {
    const { rerender } = render(
      <PersonaLines
        plane={PLANE}
        one={{ ...held, hosts_held: "as-listed" }}
        revoke
        onPressed={vi.fn()}
      />,
    );
    expect(screen.getByRole("listitem")).toHaveTextContent("Your Allow is kept.");
    rerender(
      <PersonaLines
        plane={PLANE}
        one={{ ...held, hosts_held: "of-another-list" }}
        revoke
        onPressed={vi.fn()}
      />,
    );
    // Why it differs is not known from what is kept: both ways it can are said (#10177).
    expect(screen.getByRole("listitem")).toHaveTextContent(
      "Your Allow is kept, for a different list: the project's file changed since, or a policy had narrowed it.",
    );
    expect(screen.getByRole("button", { name: "Revoke devops's hosts" })).toBeVisible();
  });

  it.each([
    [true, "Your Allow is kept, from before devops became this project's default persona."],
    [false, "Your Allow is kept, from when devops was this project's default persona."],
  ])("say that the default persona changed, and not the list (default now: %s)", (now, words) => {
    render(
      <PersonaLines
        plane={PLANE}
        one={{ ...held, default: now, hosts_held: "default-changed" }}
        revoke
        onPressed={vi.fn()}
      />,
    );
    expect(screen.getByRole("listitem")).toHaveTextContent(words);
  });
});
