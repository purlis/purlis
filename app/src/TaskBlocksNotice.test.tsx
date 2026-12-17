// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { ChatBlocked, GrantLevel } from "./bindings";
import type { TaskBlockGroup } from "./taskAsks";
import { TaskBlocksNotice } from "./TaskBlocksNotice";
import { askOfBlock } from "./test-asks";
import { NoticeWayGuard, grantsByLook } from "./noticeSettle";

/**
 * **The question for several tasks says what the single-chat Notice says** (#1709): a held
 * connection waits on it, what policy ruled out is said, and its scopes come in the same order.
 */

const PLANE = "/home/dev/plane";

const clock = { now: 1_000_000 };
beforeEach(() => {
  clock.now = 1_000_000;
  vi.spyOn(performance, "now").mockImplementation(() => clock.now);
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

function blocked(session: number, over: Partial<ChatBlocked> = {}): ChatBlocked {
  return {
    plane: PLANE,
    session,
    operation: "connect",
    kind: "host",
    ours: false,
    harness: "claude",
    said: "a connection to a host",
    offer: "host",
    target: "registry.npmjs.org",
    route: null,
    levels: ["chat", "you", "project"],
    held: false,
    ruled: null,
    ...over,
  };
}

function group(
  offer: "host" | "write",
  levels: GrantLevel[],
  over: (session: number) => Partial<ChatBlocked> = () => ({}),
): TaskBlockGroup {
  const target = offer === "host" ? "registry.npmjs.org" : "/work/cache";
  return {
    key: `${offer}:${target}`,
    session: 1,
    offer,
    target,
    said: offer === "host" ? "a connection to a host" : "a write to a folder",
    levels,
    members: [4, 5].map((session) => ({
      session,
      whose: session === 4 ? "talk" : "sweep",
      block: blocked(session, { offer, target, levels, ...over(session) }),
    })),
  };
}

function shown(of: TaskBlockGroup) {
  render(
    <TaskBlocksNotice
      plane={PLANE}
      group={of}
      asks={of.members.flatMap((one) => askOfBlock(one.block))}
      onAnswered={vi.fn()}
      onKeepBlocked={vi.fn()}
    />,
  );
  return screen.getByRole("status", { name: "Sandbox block for 2 tasks" });
}

const buttons = (within_: HTMLElement) =>
  within(within_)
    .getAllByRole("button")
    .map((one) => one.textContent);

describe("the question for several tasks (#1709)", () => {
  it("offers a host for this machine first, then only these tasks or everyone, as one chat's does", async () => {
    const asked: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      asked.push({ cmd, args });
      return { answered: [4, 5], said: "Allowed." };
    });
    const question = shown(group("host", ["chat", "you", "project"]));
    expect(buttons(question)).toEqual([
      "Allow for me on this machine",
      "Other scopes…",
      "Keep blocked",
      "Say why…",
    ]);
    // Allow is the grants style, the rest the plain one, none primary (ADR 0097 §6).
    expect(
      within(question)
        .getAllByRole("button")
        .map((one) => one.getAttribute("data-variant") === "grants"),
    ).toEqual([true, false, false, false]);
    await userEvent.click(within(question).getByRole("button", { name: "Other scopes…" }));
    // Under the menu: only these tasks, then everyone in the project.
    expect(
      screen
        .getAllByRole("button")
        .map((one) => one.textContent)
        .filter((label) => label !== null && !buttons(question).includes(label)),
    ).toEqual(["Allow only for these 2 tasks", "Allow for everyone in this project"]);
    clock.now += 5_000;
    await userEvent.click(screen.getByRole("button", { name: "Allow only for these 2 tasks" }));
    await waitFor(() =>
      expect(
        asked
          .filter((one) => one.cmd === "allow_sandbox_block_for_tasks")
          .map((one) => (one.args as { level: GrantLevel }).level),
      ).toEqual(["chat"]),
    );
  });

  it("holds an Allow under Other scopes to the settle guard of the place it stands in (#5942)", async () => {
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      return { answered: [4, 5], said: "Allowed." };
    });
    const of = group("host", ["chat", "you", "project"]);
    // A band whose Notices just moved: every answer that grants waits, opening the menu does not.
    const held: Element[] = [];
    render(
      <NoticeWayGuard
        value={(way) => {
          if (!grantsByLook(way)) return true;
          held.push(way);
          return false;
        }}
      >
        <TaskBlocksNotice
          plane={PLANE}
          group={of}
          asks={of.members.flatMap((one) => askOfBlock(one.block))}
          onAnswered={vi.fn()}
          onKeepBlocked={vi.fn()}
        />
      </NoticeWayGuard>,
    );
    // Past the list's own settle, so only the place's guard can hold the press.
    clock.now += 5_000;
    await userEvent.click(screen.getByRole("button", { name: "Other scopes…" }));
    for (const name of ["Allow only for these 2 tasks", "Allow for everyone in this project"]) {
      const way = screen.getByRole("button", { name });
      await userEvent.click(way);
      expect(held, name).toContain(way);
    }

    expect(asked).not.toContain("allow_sandbox_block_for_tasks");
  });

  it("offers a folder for these tasks first, then this machine, and never the project", async () => {
    const question = shown(group("write", ["chat", "you"]));
    expect(buttons(question)).toEqual([
      "Allow only for these 2 tasks",
      "Always allow…",
      "Keep blocked",
      "Say why…",
    ]);
    await userEvent.click(within(question).getByRole("button", { name: "Always allow…" }));
    expect(screen.getByRole("button", { name: "Allow for me on this machine" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Allow for everyone in this project" })).toBeNull();
  });

  it("offers only the scopes policy leaves open, and says what it ruled out", () => {
    const ruled = "Your administrator's policy does not let a host be allowed for everyone.";
    const question = shown(group("host", ["chat"], () => ({ ruled })));
    expect(buttons(question)).toEqual(["Allow only for these 2 tasks", "Keep blocked", "Say why…"]);
    expect(question.textContent).toContain(ruled);
    // Said once, though each task's block says it.
    expect(question.textContent?.split(ruled).length).toBe(2);
  });

  it("says each command waits while the person answers, where every connection is held", () => {
    const question = shown(group("host", ["chat", "you"], () => ({ held: true })));
    expect(question.textContent).toContain(
      "Each one's command is waiting on a connection to a host: purlis holds the connection",
    );
    expect(question.textContent).not.toContain("The sandbox blocked");
  });

  it("names the tasks that wait, where only some connections are held", () => {
    const question = shown(group("host", ["chat", "you"], (session) => ({ held: session === 5 })));
    expect(question.textContent).toContain("sweep is waiting");
    expect(question.textContent).toContain("The sandbox blocked it in the others.");
  });

  it("says the sandbox blocked it, where no connection is held", () => {
    const question = shown(group("host", ["chat", "you"]));
    expect(question.textContent).toContain("The sandbox blocked a connection to a host in each.");
    expect(question.textContent).not.toContain("waiting");
  });
});

describe("a folder's question for several tasks says what each task's restart ends (#1986)", () => {
  it("names, for each task listed, what its restart will stop", async () => {
    mockIPC((cmd, args) => {
      if (cmd !== "what_a_restart_ends") return null;
      return (args as { session: number }).session === 4
        ? { listening: [{ program: "node", port: 5173 }], others: 0 }
        : null;
    });
    shown(group("write", ["chat", "you"]));

    const each = screen.getByRole("list", { name: "What restarting each task ends" });
    await waitFor(() =>
      expect(
        within(each)
          .getAllByRole("listitem")
          .map((one) => one.textContent),
      ).toEqual([
        "Allowing restarts talk on its conversation at its next pause between turns; its node on port 5173 will stop.",
        "Allowing restarts sweep on its conversation at its next pause between turns. purlis cannot tell what it has running, so anything it started may stop.",
      ]),
    );
  });

  it("says nothing of a restart for a host, which a task may take without one", () => {
    mockIPC(() => null);
    shown(group("host", ["chat", "you", "project"]));
    expect(screen.queryByRole("list", { name: "What restarting each task ends" })).toBeNull();
  });
});

/** What the window sent for Keep blocked, in order. */
function keeping() {
  const sent: (string | null)[] = [];
  mockIPC((cmd, args) => {
    if (cmd !== "keep_sandbox_block_for_tasks") return { answered: [4, 5], said: "Allowed." };
    sent.push((args as { reason: string | null }).reason);
    return [4, 5];
  });
  return sent;
}

const why = () => screen.getByRole("button", { name: "Say why…" });
const box = () => screen.queryByRole("textbox", { name: "Why keep it blocked? (optional)" });
const keep = () => screen.getByRole("button", { name: "Keep blocked" });

describe("a reason for the tasks' Keep blocked (#2088)", () => {
  it("is one press with the box closed, and sends no reason", async () => {
    const sent = keeping();
    shown(group("host", ["chat", "you"]));
    expect(box()).toBeNull();
    clock.now += 5_000;
    await userEvent.click(keep());
    await waitFor(() => expect(sent).toEqual([null]));
  });

  it("opens the box from Say why, which says it is open and what it controls", async () => {
    keeping();
    shown(group("host", ["chat", "you"]));
    expect(why().getAttribute("aria-expanded")).toBe("false");
    await userEvent.click(why());
    expect(why().getAttribute("aria-expanded")).toBe("true");
    const id = why().getAttribute("aria-controls") ?? "";
    expect(document.getElementById(id)?.contains(box())).toBe(true);
    expect(box()?.getAttribute("maxlength")).toBe("200");
  });

  it("puts the keyboard in the box as it opens, under a label that stays (#9770)", async () => {
    keeping();
    shown(group("host", ["chat", "you"]));
    await userEvent.click(why());
    await waitFor(() => expect(box()).toHaveFocus());
    await userEvent.keyboard("use the mirror");
    expect((box() as HTMLInputElement).value).toBe("use the mirror");
    expect(screen.getByText("Why keep it blocked? (optional)")).toBeVisible();
    expect(box()).toHaveAccessibleDescription("Each of these 2 tasks is told.");
  });

  it("keeps what was typed when Say why is pressed again, and goes back to the box (#9770)", async () => {
    const sent = keeping();
    shown(group("host", ["chat", "you"]));
    await userEvent.click(why());
    await userEvent.type(box() as HTMLElement, "use the mirror");
    await userEvent.click(why());
    expect((box() as HTMLInputElement).value).toBe("use the mirror");
    expect(box()).toHaveFocus();
    clock.now += 5_000;
    await userEvent.click(keep());
    await waitFor(() => expect(sent).toEqual(["use the mirror"]));
  });

  it("sends the trimmed reason on Keep blocked", async () => {
    const sent = keeping();
    shown(group("host", ["chat", "you"]));
    await userEvent.click(why());
    await userEvent.type(box() as HTMLElement, "  use the mirror  ");
    clock.now += 5_000;
    await userEvent.click(keep());
    await waitFor(() => expect(sent).toEqual(["use the mirror"]));
  });

  it("sends the reason on Return in the box, and never an Allow", async () => {
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      return [4, 5];
    });
    shown(group("host", ["chat", "you"]));
    await userEvent.click(why());
    clock.now += 5_000;
    await userEvent.type(box() as HTMLElement, "no network{Enter}");
    await waitFor(() => expect(asked).toEqual(["keep_sandbox_block_for_tasks"]));
  });

  it("closes and clears the box on Escape, and gives the keyboard back to Say why", async () => {
    keeping();
    shown(group("host", ["chat", "you"]));
    await userEvent.click(why());
    await userEvent.type(box() as HTMLElement, "half a thought{Escape}");
    expect(box()).toBeNull();
    expect(document.activeElement).toBe(why());
    await userEvent.click(why());
    expect((box() as HTMLInputElement).value).toBe("");
  });

  it("keeps what was typed when a task joins, and holds a press within the settle time", async () => {
    const sent = keeping();
    const of = group("host", ["chat", "you"]);
    const listing = (members: TaskBlockGroup["members"]) => (
      <TaskBlocksNotice
        plane={PLANE}
        group={{ ...of, members }}
        asks={members.flatMap((member) => askOfBlock(member.block))}
        onAnswered={vi.fn()}
        onKeepBlocked={vi.fn()}
      />
    );
    const view = render(listing(of.members));
    await userEvent.click(why());
    await userEvent.type(box() as HTMLElement, "ask devops");
    clock.now += 5_000;
    view.rerender(listing([...of.members, { session: 6, whose: "probe", block: blocked(6) }]));
    expect((box() as HTMLInputElement).value).toBe("ask devops");
    expect(box()).toHaveAccessibleDescription("Each of these 3 tasks is told.");
    await userEvent.click(keep());
    expect(sent).toEqual([]);
    expect(screen.getByRole("status").textContent).toContain("nothing was answered");
    clock.now += 5_000;
    await userEvent.click(keep());
    await waitFor(() => expect(sent).toEqual(["ask devops"]));
  });

  it("says which tasks' connections were refused while the person was answering", () => {
    const of = group("host", ["chat", "you"], (session) => ({ held: session === 5 }));
    render(
      <TaskBlocksNotice
        plane={PLANE}
        group={of}
        asks={of.members
          .flatMap((one) => askOfBlock(one.block))
          .map((ask) => ({ ...ask, held_until: undefined }))}
        onAnswered={vi.fn()}
        onKeepBlocked={vi.fn()}
      />,
    );
    const said = screen.getByRole("status").textContent;
    expect(said).toContain(
      "Nobody answered for sweep within a minute, so its connection was refused.",
    );
    expect(said).toContain("Your answer still reaches it.");
    expect(said).not.toContain("is waiting");
  });
});
