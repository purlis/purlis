// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { conflictOver, endResolveStep } from "./resolvePress";
import { SaveConflict } from "./SavingResolve";
import { FIX_STARTED, WAY_OUT, type FixStarted, type WayOut } from "./saving";
import type { Fixing, PlaneSaving, SaveResolving, SaveSettled } from "./bindings";

afterEach(() => {
  cleanup();
  clearMocks();
  // The press outlives the tab, so it would outlive the test too.
  endResolveStep(PLANE, {});
  conflictOver(PLANE);
});

const PLANE = "/home/dev/plane";

function standing(over: Partial<PlaneSaving> = {}): PlaneSaving {
  return {
    stage: "blocked",
    changed: [],
    ahead: 1,
    pr: null,
    request: "pull request",
    blocked: null,
    branch: "main",
    pushes: true,
    behind: 3,
    pushFailed: null,
    live: [],
    conflicts: [],
    conflictKeys: {},
    notice: null,
    mode: null,
    modeFrom: "default",
    journal: [],
    ...over,
  };
}

function commandsSent(answers: Record<string, unknown> = {}) {
  const sent: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    sent.push({ cmd, args: args as Record<string, unknown> });
    const answer = answers[cmd];
    if (answer instanceof Error) throw answer.message;
    return answer ?? null;
  });
  return sent;
}

const settled = (over: Partial<SaveSettled>): SaveSettled => ({
  outcome: "refused",
  said: "",
  files: [],
  lines: [],
  ...over,
});

const STOPPED: Partial<PlaneSaving> = {
  blocked: "a rebase is stopped part-way with conflicts in notes.md",
  conflicts: ["notes.md"],
  stoppedBy: "rebase",
};

describe("SaveConflict", () => {
  it("offers Resolve on a save's replay that conflicted, which the window runs itself", async () => {
    const sent = commandsSent({
      settle_save_conflict: settled({
        outcome: "stopped",
        said: "git stopped on a conflict.",
        files: ["notes.md"],
      }),
    });
    render(
      <SaveConflict
        plane={PLANE}
        saving={standing({ conflicts: ["notes.md"], toResolve: "Press Resolve." })}
      />,
    );

    expect(screen.getByRole("status").textContent).toContain("resolve folder beside the project");
    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Resolve" }));

    expect(sent).toEqual([
      {
        cmd: "settle_save_conflict",
        args: { plane: PLANE, step: "start", files: ["notes.md"], keys: [] },
      },
    ]);
    expect(await screen.findByText("git stopped on a conflict.")).toBeTruthy();
  });

  it("while the window's replay is stopped, offers a chat, Continue, Abort and the terminal", async () => {
    const sent = commandsSent({
      settle_save_conflict: settled({ outcome: "saved", said: "Resolved." }),
    });
    const onSaved = vi.fn();
    render(<SaveConflict plane={PLANE} saving={standing(STOPPED)} onSaved={onSaved} />);

    expect(
      within(screen.getByRole("list", { name: "Where it conflicts" }))
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["notes.md"]);
    for (const name of ["Resolve in a chat", "Continue", "Abort", "Open terminal here"])
      expect(screen.getByRole("button", { name })).toBeTruthy();

    await userEvent.click(screen.getByRole("button", { name: "Continue" }));

    expect(sent).toEqual([
      {
        cmd: "settle_save_conflict",
        args: { plane: PLANE, step: "continue", files: ["notes.md"], keys: [] },
      },
    ]);
    expect(await screen.findByText("Resolved.")).toBeTruthy();
    expect(onSaved).toHaveBeenCalledTimes(1);
  });

  it("names the keys both machines changed beside the file, and Continue stages the file alone", async () => {
    // #5824 F6 review: a key in the path made Continue refuse it as no file git stopped in.
    const sent = commandsSent({
      settle_save_conflict: settled({ outcome: "saved", said: "Resolved." }),
    });
    render(
      <SaveConflict
        plane={PLANE}
        saving={standing({
          ...STOPPED,
          stoppedBy: "merge",
          conflicts: ["charter.toml"],
          conflictKeys: { "charter.toml": ["sandbox.mode", "theme.name"] },
        })}
      />,
    );

    expect(
      within(screen.getByRole("list", { name: "Where it conflicts" }))
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["charter.toml: sandbox.mode, theme.name"]);

    await userEvent.click(screen.getByRole("button", { name: "Continue" }));

    expect(sent).toEqual([
      {
        cmd: "settle_save_conflict",
        args: { plane: PLANE, step: "continue", files: ["charter.toml"], keys: [] },
      },
    ]);
  });

  it("aborts on the press, and says what the window refused", async () => {
    const sent = commandsSent({
      settle_save_conflict: settled({
        said: "`notes.md` still has conflict markers (`<<<<<<<`, `>>>>>>>`). Settle them, then Continue.",
      }),
    });
    render(<SaveConflict plane={PLANE} saving={standing(STOPPED)} />);

    await userEvent.click(screen.getByRole("button", { name: "Abort" }));

    expect(sent[0]).toEqual({
      cmd: "settle_save_conflict",
      args: { plane: PLANE, step: "abort", files: ["notes.md"], keys: [] },
    });
    expect(await screen.findByText(/still has conflict markers/)).toBeTruthy();
  });

  it("starts the chat that edits the files, and the window brings its tab forward", async () => {
    const chat: Fixing = {
      session: 9,
      name: "9",
      label: "Resolve the conflict",
      persona: null,
      harness: "claude",
      workspace: null,
      existing: false,
    };
    const sent = commandsSent({ resolve_save_in_a_chat: chat });
    const started: FixStarted[] = [];
    const hear = (event: Event) => started.push((event as CustomEvent<FixStarted>).detail);
    window.addEventListener(FIX_STARTED, hear);
    render(<SaveConflict plane={PLANE} saving={standing(STOPPED)} />);

    await userEvent.click(screen.getByRole("button", { name: "Resolve in a chat" }));

    expect(sent).toEqual([
      { cmd: "resolve_save_in_a_chat", args: { plane: PLANE, columns: 80, rows: 24 } },
    ]);
    await vi.waitFor(() => expect(started).toEqual([{ plane: PLANE, chat }]));
    window.removeEventListener(FIX_STARTED, hear);
  });

  it("offers no chat once nothing is left in conflict, only Continue and Abort", () => {
    commandsSent();
    render(<SaveConflict plane={PLANE} saving={standing({ ...STOPPED, conflicts: [] })} />);

    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Abort" })).toBeTruthy();
  });

  it("draws nothing for a block that is not a conflict of a save's replay", () => {
    const { container } = render(
      <SaveConflict plane={PLANE} saving={standing({ blocked: "off its branch" })} />,
    );
    expect(container.textContent).toBe("");
  });

  it("offers Skip when the settling left the commit empty, and sends it", async () => {
    let answers: SaveSettled[] = [
      settled({ outcome: "empty", said: "Skip drops it." }),
      settled({ outcome: "saved", said: "Resolved." }),
    ];
    const sent: { cmd: string; args: Record<string, unknown> }[] = [];
    mockIPC((cmd, args) => {
      sent.push({ cmd, args: args as Record<string, unknown> });
      const [first, ...rest] = answers;
      answers = rest;
      return first;
    });
    render(<SaveConflict plane={PLANE} saving={standing({ ...STOPPED, conflicts: [] })} />);

    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    await userEvent.click(await screen.findByRole("button", { name: "Skip" }));

    expect(sent.map((one) => one.args.step)).toEqual(["continue", "skip"]);
    expect(await screen.findByText("Resolved.")).toBeTruthy();
  });
});

describe("SaveConflict, with a resolve open in its folder (#5824 F7)", () => {
  const FOLDER = "/home/dev/plane/.purlis/resolve";
  const minutesAgo = (n: number) => Math.floor(Date.now() / 1000) - n * 60;
  const OPEN: SaveResolving = {
    folder: FOLDER,
    keys: [],
    behind: 0,
    since: minutesAgo(5),
    remade: null,
    waitsOn: [],
    settled: false,
    edited: false,
    chatOpen: false,
  };
  const RESOLVING: Partial<PlaneSaving> = {
    blocked: "a resolve is open",
    conflicts: ["notes.md"],
    stoppedBy: "resolve",
    resolving: OPEN,
  };

  it("names the folder, offers a chat, Continue and Abort, and never says the project stopped", () => {
    commandsSent();
    render(<SaveConflict plane={PLANE} saving={standing(RESOLVING)} />);
    expect(screen.getByRole("status")).toHaveTextContent(
      `The resolve folder is ready, and 1 file conflicts in it. Next: settle it in a chat, or by hand in ${FOLDER}. Then Continue saves the result. Abort removes the folder and changes nothing here. Every save of this project waits until you do one of them.`,
    );
    expect(screen.queryByText(/is stopped/)).toBeNull();
    for (const name of ["Resolve in a chat", "Continue", "Abort"]) {
      expect(screen.getByRole("button", { name })).toBeTruthy();
    }
  });

  /** What the Notice says, without its buttons. */
  const sentence = () =>
    screen.getByRole("status").querySelector('[data-part="message"]')?.textContent;
  const said = (open: Partial<SaveResolving>, more: Partial<PlaneSaving> = {}) => {
    commandsSent();
    render(
      <SaveConflict
        plane={PLANE}
        saving={standing({ ...RESOLVING, resolving: { ...OPEN, ...open }, ...more })}
      />,
    );
    return sentence();
  };

  it.each([
    [
      "holds what was settled",
      { settled: true },
      "It holds what you settled, so purlis does not make it again.",
    ],
    [
      "waits on its chat",
      { chatOpen: true },
      "It is kept as it is while the chat you started to settle it is open.",
    ],
    [
      "is left as it is",
      {},
      "Settle the files in it and Continue appears, or Abort and press Resolve again",
    ],
  ])("claims no edits and offers no Continue where an untouched folder %s", (_, open, why) => {
    const words = said({ behind: 3, ...open });
    expect(words).toContain(why);
    expect(words).not.toContain("Your edits");
    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.getByRole("button", { name: "Abort" })).toBeTruthy();
  });

  it("offers Continue on an untouched folder where only settings keys are left", () => {
    const key = { file: "charter.toml", key: "plane.sign", ours: "true", theirs: "false" };
    said({ behind: 1, keys: [key] }, { conflicts: ["charter.toml"] });
    expect(screen.getByRole("button", { name: "Continue" })).toBeTruthy();
  });

  it("calls a settled value what you settled, and says what Abort drops", () => {
    const key = { file: "charter.toml", key: "plane.sign", ours: "true", theirs: "false" };
    const words = said({ settled: true, keys: [key] }, { conflicts: ["charter.toml"] });
    expect(screen.getByRole("radio", { name: "What you settled: false" })).toBeTruthy();
    expect(screen.queryByRole("radio", { name: /The remote's/ })).toBeNull();
    expect(words).toContain("Abort drops what you settled, and changes nothing in the project.");
  });

  it("says when it was made again from newer commits, after what is ready", () => {
    const words = said({ remade: minutesAgo(0) });
    expect(words).toMatch(/^The resolve folder is ready, and 1 file conflicts in it\./);
    expect(words).toMatch(
      / Made again at .*\d{2}.* from main's latest commits, since nothing in it was edited\.$/,
    );
  });

  it("says the day too, where it was made again before today", () => {
    expect(said({ remade: minutesAgo(24 * 60) })).toMatch(/ Made again yesterday, .* from main's/);
  });

  it("says it is out of date and that Continue keeps the edits, with the same ways out", () => {
    expect(said({ behind: 3, edited: true })).toBe(
      "The resolve folder is out of date: main has 3 commits it does not hold. Your edits in it are kept. Continue commits them, then brings the newer commits in. If those change the same lines, a new resolve opens.",
    );
    for (const name of ["Resolve in a chat", "Continue", "Abort"])
      expect(screen.getByRole("button", { name })).toBeTruthy();
  });

  it("says since when only once it has been open for a day", () => {
    // At midday: 25 hours before the first hour of a day is two days back, not yesterday.
    vi.useFakeTimers({ toFake: ["Date"] });
    onTestFinished(() => void vi.useRealTimers());
    vi.setSystemTime(new Date(2026, 11, 30, 12, 0));
    expect(said({ since: minutesAgo(23 * 60) })).not.toMatch(/Open since/);
    cleanup();
    expect(said({ since: minutesAgo(25 * 60) })).toMatch(
      /^Open since yesterday, .*\. The resolve folder is ready/,
    );
  });

  it("names the held file that stopped Continue, once, and says to settle it first", async () => {
    const stopped =
      "Continue stopped, and nothing moved: notes/theme.md is held back, and the result changes it too. Settle that file first, then press Continue. The resolve folder and your edits are kept.";
    commandsSent({ settle_save_conflict: settled({ outcome: "waits", said: stopped }) });
    const drawn = render(<SaveConflict plane={PLANE} saving={standing(RESOLVING)} />);
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    drawn.rerender(
      <SaveConflict
        plane={PLANE}
        saving={standing({ ...RESOLVING, resolving: { ...OPEN, waitsOn: ["notes/theme.md"] } })}
      />,
    );
    await waitFor(() => expect(sentence()).toBe(stopped));

    // Settled, the file is not in the way any more, and nothing says it still is.
    drawn.rerender(<SaveConflict plane={PLANE} saving={standing(RESOLVING)} />);
    expect(sentence()).toMatch(/^The resolve folder is ready/);
    expect(sentence()).not.toContain("held back");
  });

  it("still says why Continue was refused for another reason while a held file is known", async () => {
    commandsSent({ settle_save_conflict: settled({ outcome: "refused", said: "Markers left." }) });
    const waiting = standing({
      ...RESOLVING,
      resolving: { ...OPEN, waitsOn: ["notes/theme.md"] },
    });
    render(<SaveConflict plane={PLANE} saving={waiting} />);
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(sentence()).toContain("Markers left."));
  });

  it("names Skip where it was Skip a held file stopped", async () => {
    commandsSent({ settle_save_conflict: settled({ outcome: "empty", said: "Nothing left." }) });
    const waiting = standing({
      ...RESOLVING,
      resolving: { ...OPEN, waitsOn: ["notes/theme.md"] },
    });
    render(<SaveConflict plane={PLANE} saving={waiting} />);
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    await screen.findByRole("button", { name: "Skip" });
    expect(sentence()).toContain("Skip stopped, and nothing moved");
    expect(sentence()).toContain("then press Skip");
  });

  it("drops a choice for a settings key once the value it was made on is another", async () => {
    commandsSent();
    const keyed = (theirs: string) =>
      standing({
        ...RESOLVING,
        conflicts: ["charter.toml"],
        resolving: {
          ...OPEN,
          keys: [{ file: "charter.toml", key: "sandbox.mode", ours: '"ask"', theirs }],
        },
      });
    const drawn = render(<SaveConflict plane={PLANE} saving={keyed('"off"')} />);
    await userEvent.click(screen.getByRole("radio", { name: `The remote's: "off"` }));
    expect(screen.getByRole("radio", { name: `The remote's: "off"` })).toBeChecked();

    drawn.rerender(<SaveConflict plane={PLANE} saving={keyed('"strict"')} />);

    expect(screen.getByRole("radio", { name: `The remote's: "strict"` })).not.toBeChecked();
  });

  it("opens the terminal in the resolve folder, not at the project's root", async () => {
    commandsSent();
    const asked: WayOut[] = [];
    const hear = (event: Event) => asked.push((event as CustomEvent<WayOut>).detail);
    window.addEventListener(WAY_OUT, hear);
    render(<SaveConflict plane={PLANE} saving={standing(RESOLVING)} />);

    await userEvent.click(screen.getByRole("button", { name: "Open terminal in the folder" }));

    window.removeEventListener(WAY_OUT, hear);
    expect(asked).toEqual([{ plane: PLANE, way: "terminal", folder: FOLDER }]);
  });

  it("offers Continue alone once nothing in the folder conflicts any more", () => {
    commandsSent();
    render(<SaveConflict plane={PLANE} saving={standing({ ...RESOLVING, conflicts: [] })} />);
    expect(screen.getByRole("status")).toHaveTextContent(
      "The resolve folder is ready, and nothing in it conflicts any more. Continue saves the result.",
    );
    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
  });

  it("asks for each settings key's value, and Continue sends the choice", async () => {
    const sent = commandsSent({
      settle_save_conflict: settled({ outcome: "refused", said: "not yet" }),
    });
    render(
      <SaveConflict
        plane={PLANE}
        saving={standing({
          ...RESOLVING,
          conflicts: ["charter.toml"],
          conflictKeys: { "charter.toml": ["sandbox.mode"] },
          resolving: {
            ...OPEN,
            keys: [
              { file: "charter.toml", key: "sandbox.mode", ours: '"workspace"', theirs: '"off"' },
            ],
          },
        })}
      />,
    );
    const group = screen.getByRole("radiogroup", { name: "sandbox.mode in charter.toml" });
    // No chat for a settings key: only the person chooses it.
    expect(screen.queryByRole("button", { name: "Resolve in a chat" })).toBeNull();
    await userEvent.click(within(group).getByRole("radio", { name: 'The remote\'s: "off"' }));
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(sent).toEqual([
      {
        cmd: "settle_save_conflict",
        args: {
          plane: PLANE,
          step: "continue",
          files: ["charter.toml"],
          keys: [{ file: "charter.toml", key: "sandbox.mode", theirs: true }],
        },
      },
    ]);
  });

  it("offers Skip once Continue finds nothing of this machine's left", async () => {
    commandsSent({
      settle_save_conflict: settled({ outcome: "empty", said: "Settled, nothing is left." }),
    });
    render(<SaveConflict plane={PLANE} saving={standing(RESOLVING)} />);
    await userEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByRole("button", { name: "Skip" })).toBeTruthy();
  });
});
