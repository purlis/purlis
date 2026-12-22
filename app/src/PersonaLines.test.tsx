// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PersonaHosts, SandboxState } from "./bindings";
import { PersonaHostsNotice } from "./PersonaHostsNotice";
import { PersonaLines } from "./PersonaLines";

/** What a press on a persona's line says when it changed nothing, and to whom (#10177). */

afterEach(() => {
  cleanup();
  clearMocks();
});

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
    await userEvent.setup().click(screen.getByRole("button", { name: "Allow devops's sentry" }));
    await waitFor(() => expect(region).toHaveTextContent(WHY));
    expect(onPressed).not.toHaveBeenCalled();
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
