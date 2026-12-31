// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PersonaHosts, SandboxState } from "./bindings";
import { PersonaAnswersUnreadNotice } from "./PersonaAnswersUnreadNotice";

const showSettingsLink = vi.hoisted(() => vi.fn());
vi.mock("./settings/show", () => ({ showSettingsLink }));

afterEach(() => {
  cleanup();
  clearMocks();
  showSettingsLink.mockClear();
});

const PLANE = "/home/dev/plane";

const DEVOPS: PersonaHosts = {
  persona: "devops",
  hosts: ["10.0.0.5:6443"],
  reached: ["10.0.0.5:6443"],
  tools: [],
  digest: "d1",
  allowed: false,
  default: false,
  waiting: false,
};

const UNREAD: SandboxState = {
  on: true,
  offer: false,
  said: null,
  never: [],
  hosts_changed: null,
  presets_changed: null,
  presets: [],
  persona_hosts: [DEVOPS],
  persona_answers_unread: true,
  besides: { project_hosts: 0, your_hosts: 0, folders: 0 },
  policy: null,
};

/** A core whose sandbox state is `state`; what it was asked, by name. */
function core(state: SandboxState) {
  const asked: string[] = [];
  mockIPC((cmd) => {
    asked.push(cmd);
    return cmd === "sandbox_state" ? state : null;
  });
  return asked;
}

const NAME = "Your answers about personas could not be read";

describe("the Notice that your answers about personas could not be read (#10239)", () => {
  it("says they must be given again, and opens Sandbox settings at the one that waits", async () => {
    core(UNREAD);
    render(<PersonaAnswersUnreadNotice plane={PLANE} />);
    const notice = await screen.findByRole("status", { name: NAME });
    expect(notice).toHaveTextContent("the ones you refused too");
    expect(notice).toHaveTextContent("Other things you allowed here may be asked about again too.");
    expect(screen.queryByRole("button", { name: /Allow/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Open Sandbox settings" }));
    expect(showSettingsLink).toHaveBeenCalledWith(
      { group: "project.sandbox", setting: "project.sandbox.persona.devops" },
      PLANE,
    );
  });

  it.each([
    ["the answers read", { ...UNREAD, persona_answers_unread: null }],
    ["each is answered again", { ...UNREAD, persona_hosts: [{ ...DEVOPS, allowed: true }] }],
  ])("says nothing where %s", async (_when, state) => {
    const asked = core(state);
    const { container } = render(<PersonaAnswersUnreadNotice plane={PLANE} />);
    await waitFor(() => expect(asked).toContain("sandbox_state"));
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });
});
