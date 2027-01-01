// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type {
  BlockChoices,
  ChatBlocked,
  PersonaHosts,
  PersonaToolLine,
  PlaneId,
  SandboxState,
} from "./bindings";
import { ROW_MOVED_JUST_NOW } from "./blockWays";
import { NOTICE_MOVED_JUST_NOW, SETTLE_MS } from "./noticeSettle";
import { PersonaHostsNotice } from "./PersonaHostsNotice";
import { PersonaLines } from "./PersonaLines";
import { SandboxBlockNotice } from "./SandboxBlockNotice";
import { askOfBlock } from "./test-asks";

/**
 * **An answer drawn under a Notice's line settles as one on it does** (#11115, ADR 0097): each
 * Allow of a persona's hosts and tool lines, and the choice of a socket or a service, takes no
 * press until it has stood where it is for {@link SETTLE_MS}, and says so. Refuse and Revoke
 * answer at once.
 */

const PLANE = "/home/dev/plane" as PlaneId;

const SENTRY: PersonaToolLine = {
  name: "sentry",
  line: "sentry-cli with read from vault devops as TOKEN env",
  digest: "line",
  state: "waiting",
};

const DEVOPS: PersonaHosts = {
  persona: "devops",
  hosts: ["10.0.0.5:6443"],
  reached: ["10.0.0.5:6443"],
  tools: ["sentry-cli with read from vault devops as TOKEN env"],
  digest: "whole",
  allowed: false,
  default: false,
  waiting: false,
  hosts_allowed: false,
  hosts_digest: "hosts",
  lines: [SENTRY],
};

const stateOf = (one: PersonaHosts): SandboxState => ({
  on: true,
  offer: false,
  said: null,
  never: [],
  hosts_changed: null,
  presets_changed: null,
  presets: [],
  persona_hosts: [one],
  besides: { project_hosts: 0, your_hosts: 0, folders: 0 },
  policy: null,
});

const SOCKET: ChatBlocked = {
  plane: PLANE,
  session: 4,
  operation: "connect",
  kind: "local-socket",
  ours: false,
  harness: "claude",
  said: "a connection to a local socket",
  offer: "unsandboxed",
  target: null,
  route: "The sandbox did not say which socket it refused, so you can choose it.",
  levels: [],
  held: false,
  ruled: null,
  choose: "socket",
};
const SERVICE: ChatBlocked = {
  ...SOCKET,
  operation: "lookup",
  kind: "system-service",
  said: "a lookup of a system service",
  choose: "service",
};
const FOUND: BlockChoices = {
  choices: [{ target: "/run/one.sock", named: "Local service", says: "It is a service." }],
  typed: true,
};

/** Where every answer that grants is drawn: a test moves them all by changing it. */
let top = 0;
/** What the core was asked to do. */
let sent: { cmd: string; press?: string }[] = [];
/** What the core answers a press on a persona's line with. */
let after: PersonaHosts = DEVOPS;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
  top = 0;
  sent = [];
  after = DEVOPS;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const grants = this.closest('[data-variant="grants"]') !== null;
    return DOMRect.fromRect({ x: 0, y: grants ? top : 0, width: 90, height: 24 });
  });
  mockIPC((cmd, args) => {
    if (cmd === "sandbox_state") return stateOf(DEVOPS);
    if (cmd === "sandbox_block_choices") return FOUND;
    if (cmd === "press_persona_line") {
      sent.push({ cmd, press: (args as { press: string }).press });
      return stateOf(after);
    }
    if (cmd === "choose_sandbox_block_target") {
      sent.push({ cmd });
      return SOCKET;
    }
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** The person reads what is drawn for longer than a press waits. */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

const button = (name: string) => screen.findByRole("button", { name });

/** Opens the choice a block's Notice offers and picks the one the app found. */
async function chooses(block: ChatBlocked, open: string) {
  render(
    <SandboxBlockNotice
      block={block}
      asks={askOfBlock(block)}
      more={0}
      onDismiss={vi.fn()}
      onAllowed={vi.fn()}
      onWithoutSandbox={vi.fn()}
    />,
  );
  await userEvent.click(await button(open));
  await userEvent.click(await screen.findByRole("radio", { name: "/run/one.sock" }));
}

/** The rows as Settings holds them: drawn from what the core answers a press with. */
function InSettings({ first }: { first: PersonaHosts }) {
  const [one, setOne] = useState(first);
  return (
    <PersonaLines
      plane={PLANE}
      one={one}
      revoke
      onPressed={(now) => setOne(now.persona_hosts[0] ?? one)}
    />
  );
}

/** Each answer that grants: its name, how it comes to be drawn, and what a press on it sends. */
const GRANTS = [
  {
    grant: "Allow devops's hosts",
    draw: () => void render(<PersonaHostsNotice plane={PLANE} />),
    sends: { cmd: "press_persona_line", press: "allow" },
  },
  {
    grant: "Allow devops's sentry",
    draw: () => void render(<PersonaHostsNotice plane={PLANE} />),
    sends: { cmd: "press_persona_line", press: "allow" },
  },
  {
    grant: "Use this socket",
    draw: () => chooses(SOCKET, "Choose the socket…"),
    sends: { cmd: "choose_sandbox_block_target" },
  },
  {
    grant: "Use this service",
    draw: () => chooses(SERVICE, "Choose the service…"),
    sends: { cmd: "choose_sandbox_block_target" },
  },
];

describe.each(GRANTS)("$grant", ({ grant, draw, sends }) => {
  it("grants nothing right after it appears, says so, and grants once it has stood", async () => {
    await draw();
    await userEvent.click(await button(grant));
    expect(sent).toEqual([]);
    expect(screen.getByText(NOTICE_MOVED_JUST_NOW)).toBeInTheDocument();

    read();
    await userEvent.click(await button(grant));
    await waitFor(() => expect(sent).toEqual([sends]));
    expect(screen.queryByText(NOTICE_MOVED_JUST_NOW)).toBeNull();
  });

  it("grants nothing right after it moved, by the pointer or by Enter", async () => {
    await draw();
    const way = await button(grant);
    read();
    top = 40;
    await userEvent.click(way);
    act(() => way.focus());
    await userEvent.keyboard("{Enter}");
    expect(sent).toEqual([]);
    expect(screen.getByText(NOTICE_MOVED_JUST_NOW)).toBeInTheDocument();

    read();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(sent).toEqual([sends]));
  });

  it("says it again at a second early press, so a screen reader hears it again", async () => {
    await draw();
    await userEvent.click(await button(grant));
    const said = screen.getByText(NOTICE_MOVED_JUST_NOW);
    expect(said.closest('[role="status"], [role="alert"]')).not.toBeNull();
    // A live region is read out when words are put in it, and not when they stay as they were.
    const putIn: (string | null)[] = [];
    const watching = new MutationObserver((changes) => {
      for (const change of changes)
        for (const node of change.addedNodes) putIn.push(node.textContent);
    });
    watching.observe(document.body, { childList: true, subtree: true });
    await userEvent.click(await button(grant));
    await waitFor(() => expect(putIn).toContain(NOTICE_MOVED_JUST_NOW));
    watching.disconnect();
    expect(sent).toEqual([]);
  });
});

describe("an Allow drawn where another answer was just pressed, in Settings", () => {
  it.each([
    {
      pressed: "Revoke devops's hosts",
      grant: "Allow devops's hosts",
      press: "revoke",
      first: { ...DEVOPS, hosts_allowed: true },
      then: DEVOPS,
    },
    {
      pressed: "Refuse devops's sentry",
      grant: "Allow devops's sentry",
      press: "refuse",
      first: { ...DEVOPS, lines: [{ ...SENTRY, state: "allowed" as const }] },
      then: { ...DEVOPS, lines: [{ ...SENTRY, state: "refused" as const }] },
    },
  ])("$grant takes no second press meant for $pressed", async (one) => {
    after = one.then;
    render(<InSettings first={one.first} />);
    read();
    await userEvent.click(await button(one.pressed));
    await userEvent.click(await button(one.grant));
    expect(sent).toEqual([{ cmd: "press_persona_line", press: one.press }]);
    expect(screen.getByText(ROW_MOVED_JUST_NOW)).toBeInTheDocument();

    read();
    await userEvent.click(await button(one.grant));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ cmd: "press_persona_line", press: "allow" });
  });
});

describe("an answer that grants nothing does not wait", () => {
  it("Refuse answers right after it appears, on the Notice", async () => {
    render(<PersonaHostsNotice plane={PLANE} />);
    await userEvent.click(await button("Refuse devops's sentry"));
    await waitFor(() => expect(sent).toEqual([{ cmd: "press_persona_line", press: "refuse" }]));
  });

  it.each([
    ["Revoke devops's hosts", { ...DEVOPS, hosts_allowed: true }],
    ["Revoke devops's sentry", { ...DEVOPS, lines: [{ ...SENTRY, state: "allowed" as const }] }],
    [
      "Revoke devops's hosts",
      { ...DEVOPS, reached: [], lines: null, hosts_digest: null, hosts_held: "as-listed" as const },
    ],
  ])("%s answers right after it appears, in Settings", async (name, first) => {
    render(<InSettings first={first} />);
    await userEvent.click(await button(name));
    await waitFor(() => expect(sent).toEqual([{ cmd: "press_persona_line", press: "revoke" }]));
  });
});
