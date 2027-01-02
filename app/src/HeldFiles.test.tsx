// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi, beforeEach, onTestFinished } from "vitest";
import { cleanup, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { SecretAt, SecretFound, SecretSettled } from "./bindings";
import { HeldFiles } from "./HeldFiles";
import { forgetHeldPresses } from "./heldPress";
import { confirmSaid, heldInTheBar, holdsKey, stuckInTheBar } from "./heldWords";
import { useSavingElsewhere } from "./saving";
import { hearSettingsShown, type SettingsAt } from "./settings/show";
import { tipOf } from "./ui/tooltip/tooltip.testkit";
import { forgetYourEditor, setYourEditor } from "./yourEditor";

afterEach(() => {
  cleanup();
  clearMocks();
  forgetYourEditor();
});

const PLANE = "/home/dev/plane";
const GUESS: SecretFound = {
  line: 12,
  kind: "credential assignment",
  certainty: "guess",
  shown: "token = ********",
  mark: "mark-12",
  random: false,
};
const KEY: SecretFound = {
  line: 3,
  kind: "AWS access key",
  certainty: "definite",
  shown: "AKIA********",
  mark: "mark-3",
  random: false,
};
const file = (path: string, findings: SecretFound[], over: Partial<SecretAt> = {}): SecretAt => ({
  path,
  reason: "value",
  why: "it looks like it holds a secret",
  was: null,
  since: null,
  findings,
  ...over,
});
const NOTE = file("notes/theme.md", [GUESS]);
const DUMP = file("exports/dump.bin", [], {
  reason: "large",
  why: "it is new and 11.0 MB, and purlis reads no file over 10 MB",
  large: { size: "11.0 MB", includeOff: null },
});
const PUSH = { mode: "push", pushes: true, branch: "main", request: "pull request" };

type Asked = { cmd: string; args: Record<string, unknown> };
function core(settled: Partial<SecretSettled> = {}): Asked[] {
  const asked: Asked[] = [];
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd === "mark_not_a_secret") return { outcome: "saved", lines: [], ...settled };
    if (cmd === "include_large_file") return { outcome: "saved", lines: [], ...settled };
    if (cmd === "ignore_large_file") return { outcome: "ignored", lines: [], ...settled };
    return null;
  });
  return asked;
}
const marks = (asked: Asked[]) => asked.filter((one) => one.cmd === "mark_not_a_secret");

function draw(secrets: SecretAt[], over: Partial<Parameters<typeof HeldFiles>[0]> = {}) {
  const props = {
    plane: PLANE,
    secrets,
    saving: PUSH,
    stuck: false,
    waitsOn: [],
    beside: false,
    busy: false,
    onSaid: vi.fn(),
    ...over,
  };
  const drawn = render(<HeldFiles {...props} />);
  return {
    onSaid: props.onSaid,
    again: (now: SecretAt[]) => drawn.rerender(<HeldFiles {...props} secrets={now} />),
  };
}
const said = (name: string) =>
  screen
    .getByRole("status", { name })
    .querySelector('[data-part="message"]')
    // The family says an amber Notice's state to a screen reader first.
    ?.textContent.replace(/^Needs a decision: /, "");

beforeEach(() => forgetHeldPresses());

describe("a file the save holds back", () => {
  it("says a guess in amber, its cost before the press, and has no Save again", () => {
    core();
    draw([NOTE]);
    expect(said(NOTE.path)).toBe(
      "Held back: notes/theme.md, line 12, may hold a credential (token = ********). The rest of the project saves without it. If it is one, keep it in a vault and name the vault entry here. If it is not, press Not a secret: everyone with access to the project will be able to read the value.",
    );
    expect(screen.getByRole("status").closest("[data-variant]")).toHaveAttribute(
      "data-variant",
      "attention",
    );
    expect(screen.queryByRole("button", { name: "Save again" })).toBeNull();
  });

  it("does not say the rest is saved while no save reaches the team", () => {
    core();
    draw([NOTE], { stuck: true });
    expect(said(NOTE.path)).not.toContain("The rest of the project saves without it");
  });

  it("marks a plain guess at once, by the value it showed, and says what was saved", async () => {
    const asked = core();
    const { onSaid } = draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    expect(marks(asked)).toEqual([
      { cmd: "mark_not_a_secret", args: { plane: PLANE, path: NOTE.path, mark: "mark-12" } },
    ]);
    await waitFor(() =>
      expect(onSaid).toHaveBeenCalledWith([
        "Saved notes/theme.md. The value it was held back for is marked not a secret, in this file only.",
      ]),
    );
  });

  it.each([
    ["a key", KEY, "Save this key as not a secret?"],
    ["a value that looks random", { ...GUESS, random: true }, "Save this value as not a secret?"],
    ["a value it cannot point to", { ...GUESS, line: null }, "Save this value as not a secret?"],
  ])("asks once more for %s, starting on Cancel", async (_, found, title) => {
    const asked = core();
    draw([file("a.env", [found])]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret…" }));
    const dialog = await screen.findByRole("alertdialog", { name: title });
    expect(marks(asked)).toEqual([]);
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(marks(asked)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Not a secret…" }));
    await userEvent.click(await screen.findByRole("button", { name: "Save as not a secret" }));
    expect(marks(asked)).toHaveLength(1);
  });

  it("has the title bar say Saving… for as long as the press runs", async () => {
    let done: (() => void) | undefined;
    mockIPC((cmd) =>
      cmd === "mark_not_a_secret"
        ? new Promise((answer) => (done = () => answer({ outcome: "saved", lines: [] })))
        : null,
    );
    const { result } = renderHook(() => useSavingElsewhere(PLANE));
    const other = renderHook(() => useSavingElsewhere("/home/dev/other"));
    draw([NOTE]);
    expect(result.current).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    await waitFor(() => expect(result.current).toBe(true));
    expect(other.result.current).toBe(false);
    done?.();
    await waitFor(() => expect(result.current).toBe(false));
  });

  it("draws keys first and red, and each value of a file with its own answer", async () => {
    const asked = core({ outcome: "more" });
    const both = file("docs/setup.md", [
      { ...GUESS, line: 8 },
      { ...KEY, line: 31 },
    ]);
    const { again } = draw([NOTE, both]);
    expect(screen.getAllByRole("status").map((one) => one.getAttribute("aria-label"))).toEqual([
      "docs/setup.md",
      "notes/theme.md",
    ]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret: line 8" }));
    expect(marks(asked)).toHaveLength(1);
    again([file("docs/setup.md", [{ ...KEY, line: 31 }])]);
    expect(await screen.findByText("Line 8: marked not a secret")).toBeVisible();
    expect(said("docs/setup.md")).toBe(
      "Held back: docs/setup.md holds 1 more value that looks like a credential. The file saves once it is settled.",
    );
    expect(screen.getByRole("button", { name: "Not a secret…: line 31" })).toBeVisible();
  });

  it("forgets what was settled in a file once it is saved, for the next time it is held", async () => {
    const asked = core({ outcome: "more" });
    const { again } = draw([
      NOTE,
      file("docs/setup.md", [
        { ...GUESS, line: 8 },
        { ...KEY, line: 31 },
      ]),
    ]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret: line 8" }));
    await waitFor(() => expect(marks(asked)).toHaveLength(1));
    again([NOTE, file("docs/setup.md", [{ ...KEY, line: 31 }])]);
    expect(await screen.findByText("Line 8: marked not a secret")).toBeVisible();

    again([NOTE]);
    again([NOTE, file("docs/setup.md", [{ ...GUESS, line: 40, mark: "mark-40" }])]);

    expect(screen.queryByText("Line 8: marked not a secret")).toBeNull();
    expect(said("docs/setup.md")).toContain(
      "docs/setup.md, line 40, may hold a credential (token = ********).",
    );
    expect(said("docs/setup.md")).toContain("press Not a secret: everyone with access");
  });

  it("says a value was marked and not pushed, never that it is saved", async () => {
    core({ outcome: "unpushed", lines: ["Not pushed: a resolve is open."] });
    const { onSaid } = draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    await waitFor(() =>
      expect(onSaid).toHaveBeenCalledWith([
        "notes/theme.md is committed here with the value marked not a secret, and it is not pushed yet.",
        "Not pushed: a resolve is open.",
      ]),
    );
  });

  it("says no save takes an edit of the allowlist, and offers no Not a secret on it", () => {
    core();
    draw([file("allowlist.toml", [], { reason: "allowlist" })]);
    expect(said("allowlist.toml")).toBe(
      "Held back: allowlist.toml changed. It lists what a save lets through, so a save takes a change to it only from your press of Not a secret or Remove the entry. To keep this change, commit it yourself in a terminal.",
    );
    expect(screen.getByRole("button", { name: "Open the file" })).toBeVisible();
    expect(screen.queryByRole("button", { name: /Not a secret/ })).not.toBeInTheDocument();
  });

  it("draws a held edit of the allowlist amber, as nothing in it is a key", () => {
    const edit = file("allowlist.toml", [], { reason: "allowlist" });
    expect(holdsKey(edit)).toBe(false);
    expect(heldInTheBar([edit])).toEqual({
      tip: "1 file is held back from the save. Open Saving to settle it.",
    });
  });

  it("says a file that can no longer be read as text was held for a value, and what frees it", () => {
    core();
    draw([file("dump.sql", [], { reason: "unreadable" })]);
    expect(said("dump.sql")).toBe(
      "Held back: dump.sql held a value that looks like a credential, and purlis can no longer read the file as text to check it. Make it plain text of 10 MB or less, or remove it. If it belongs here as it is, commit it yourself in a terminal.",
    );
  });

  it("says nothing was marked when the file changed since, before the value it holds now", async () => {
    core({ outcome: "changed" });
    const { onSaid } = draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    await waitFor(() =>
      expect(said(NOTE.path)).toMatch(
        /^notes\/theme\.md changed after you were shown it, so nothing was marked\. Open the file, then choose again\. Held back:/,
      ),
    );
    expect(onSaid).not.toHaveBeenCalled();
  });

  it("says when the changed file holds nothing any more, until it is dismissed", async () => {
    core({ outcome: "clean" });
    const { again } = draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    const words = await screen.findByText(/purlis no longer finds a credential in it/);
    again([]);
    expect(words).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/no longer finds a credential/)).toBeNull();
  });

  it("says why a press was refused, on the file's own Notice", async () => {
    core({ outcome: "refused", lines: ["Not saved: a rebase is stopped."] });
    draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    await waitFor(() => expect(said(NOTE.path)).toContain("Not saved: a rebase is stopped."));
  });

  it("offers no Not a secret for a file held back whole", () => {
    core();
    draw([file("memory/team.md", [], { reason: "link", why: "it is a link" })]);
    expect(said("memory/team.md")).toMatch(/^Held back: memory\/team\.md is a link\./);
    expect(screen.queryByRole("button", { name: /Not a secret/ })).toBeNull();
  });

  it("says which press is at work, and turns the others off without dropping the keyboard", async () => {
    mockIPC(() => new Promise(() => undefined));
    draw([NOTE, file("other.md", [{ ...GUESS, mark: "mark-other" }])]);
    const [pressed, other] = screen.getAllByRole("button", { name: "Not a secret" });
    await userEvent.click(pressed);
    await waitFor(() => expect(other).toHaveAttribute("aria-disabled", "true"));
    // It shows that it is at work only once the press has lasted (#10789).
    await waitFor(() => expect(pressed).toHaveAttribute("data-pending"));
    expect(pressed).toHaveFocus();
    expect(other).not.toHaveAttribute("data-pending");
  });

  it("turns the answer off, with why, in a project that is read-only", async () => {
    const asked = core();
    draw([NOTE], { off: "This project is read-only." });
    const answer = screen.getByRole("button", { name: "Not a secret" });
    expect(answer).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(answer);
    expect(marks(asked)).toEqual([]);
  });

  it("says how long a file has been held, once that is over a day", () => {
    core();
    const now = Math.floor(Date.now() / 1000);
    draw([
      file("old.md", [GUESS], { since: now - 12 * 86_400 }),
      file("new.md", [GUESS], { since: now - 3600 }),
    ]);
    expect(said("old.md")).toMatch(/ Held back 12 days ago\.$/);
    expect(said("new.md")).not.toMatch(/ago/);
  });

  it("says the name a moved file is still saved under", () => {
    core();
    draw([file("new.md", [GUESS], { was: "old.md" })]);
    expect(said("new.md")).toMatch(/ Until then it stays saved as old\.md\.$/);
  });

  it("folds from six files on, with keys open on top and every file still reached", async () => {
    core();
    const many = ["a", "b", "c", "d"].map((name) => file(`notes/${name}.md`, [GUESS]));
    const link = file("memory/team.md", [], { reason: "link" });
    draw([...many, link, file("deploy.env", [KEY])]);
    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.getByRole("status")).toHaveAccessibleName("deploy.env");
    expect(screen.getByRole("button", { name: /purlis cannot check · 1 file/ })).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: /May hold a credential · 4 files/ }));
    await userEvent.click(screen.getByRole("button", { name: /notes\/b\.md/ }));
    expect(screen.getByRole("status", { name: "notes/b.md" })).toBeVisible();
  });

  it("opens the file in your editor, or links to where one is chosen", async () => {
    const asked = core();
    const links: SettingsAt[] = [];
    const heard = hearSettingsShown((at) => links.push(at));
    draw([NOTE]);
    await userEvent.click(screen.getByRole("button", { name: "Open the file" }));
    expect(said(NOTE.path)).toContain("Choose your editor in Settings first.");
    await userEvent.click(screen.getByRole("button", { name: "Choose your editor" }));
    expect(links).toHaveLength(1);
    heard();
    setYourEditor("zed");
    await userEvent.click(screen.getByRole("button", { name: "Open the file" }));
    expect(asked.filter((one) => one.cmd === "open_blocked_file")).toEqual([
      { cmd: "open_blocked_file", args: { plane: PLANE, path: NOTE.path, editor: "zed" } },
    ]);
  });
});

describe("a new file held back for its size", () => {
  it("says its size, that nothing checks it, and what each answer does", () => {
    core();
    draw([DUMP]);
    expect(said(DUMP.path)).toBe(
      "Held back: exports/dump.bin is a new file of 11.0 MB. purlis checks no file over 10 MB for credentials. Include saves it unchecked, for everyone who has the project. Ignore adds it to .gitignore and keeps it on this machine.",
    );
    expect(screen.getAllByRole("button").map((one) => one.textContent)).toEqual([
      "Open the file",
      "Ignore",
      "Include",
    ]);
    expect(screen.getByRole("status").closest("[data-variant]")).toHaveAttribute(
      "data-variant",
      "attention",
    );
  });

  it.each([
    ["Include", "include_large_file", {}, ["Saved exports/dump.bin, unchecked."]],
    [
      "Include",
      "include_large_file",
      { outcome: "unpushed", lines: ["Not pushed: a resolve is open."] },
      [
        "exports/dump.bin is committed here, unchecked, and it is not pushed yet.",
        "Not pushed: a resolve is open.",
      ],
    ],
    ["Ignore", "ignore_large_file", {}, ["Added exports/dump.bin to .gitignore, and saved that."]],
    [
      "Ignore",
      "ignore_large_file",
      { outcome: "ignored-unsaved", lines: ["Added it.", "Not saved: a merge is stopped."] },
      [
        "Added exports/dump.bin to .gitignore. The next save takes that change.",
        "Not saved: a merge is stopped.",
      ],
    ],
    [
      "Ignore",
      "ignore_large_file",
      { outcome: "ignored-unpushed", lines: ["Not pushed: refused.", "Added it."] },
      ["Not pushed: refused.", "Added it."],
    ],
    [
      "Ignore",
      "ignore_large_file",
      { outcome: "unsaved", lines: ["exports/dump.bin is not held back now."] },
      ["exports/dump.bin is not held back now."],
    ],
  ])(
    "%s sends its own command once, and says what it came to: %#",
    async (name, cmd, came, says) => {
      const asked = core(came);
      const { onSaid } = draw([DUMP]);
      await userEvent.click(screen.getByRole("button", { name }));
      await waitFor(() => expect(onSaid).toHaveBeenCalledWith(says));
      expect(asked).toEqual([{ cmd, args: { plane: PLANE, path: DUMP.path } }]);
    },
  );

  it("says why an answer was refused, on the file's own Notice", async () => {
    core({ outcome: "refused", lines: ["Not saved: a rebase is stopped."] });
    const { onSaid } = draw([DUMP]);
    await userEvent.click(screen.getByRole("button", { name: "Include" }));
    await waitFor(() =>
      expect(said(DUMP.path)).toMatch(/^Not saved: a rebase is stopped\. Held back:/),
    );
    expect(onSaid).not.toHaveBeenCalled();
  });

  it("has Include off with why, and Ignore on, where the forge would refuse the push", async () => {
    const why = "This file is 212.0 MB, and GitHub takes no file over 100 MB.";
    const asked = core();
    draw([{ ...DUMP, large: { size: "212.0 MB", includeOff: why } }]);
    const include = screen.getByRole("button", { name: "Include" });
    expect(include).toHaveAttribute("aria-disabled", "true");
    expect(tipOf(include)).toBe(why);
    await userEvent.click(include);
    expect(asked).toEqual([]);
    expect(screen.getByRole("button", { name: "Ignore" })).not.toHaveAttribute("aria-disabled");
  });

  it("says which answer is at work, and turns the other off", async () => {
    mockIPC(() => new Promise(() => undefined));
    draw([DUMP]);
    const include = screen.getByRole("button", { name: "Include" });
    await userEvent.click(include);
    await waitFor(() => expect(include).toHaveAttribute("data-pending"));
    const ignore = screen.getByRole("button", { name: "Ignore" });
    expect(ignore).toHaveAttribute("aria-disabled", "true");
    expect(ignore).not.toHaveAttribute("data-pending");
  });

  it("folds into a group of its own, with its size on the row", async () => {
    core();
    const many = ["a", "b", "c", "d", "e"].map((name) => file(`notes/${name}.md`, [GUESS]));
    draw([...many, DUMP]);
    expect(screen.queryByRole("button", { name: /purlis cannot check/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /Large · 1 file/ }));
    expect(screen.getByRole("button", { name: /exports\/dump\.bin · 11\.0 MB/ })).toBeVisible();
  });

  it("still draws a file held back for a reason this window does not know", () => {
    core();
    draw([file("a.md", [], { reason: "newer", why: "it waits" })]);
    expect(said("a.md")).toBe("Held back: a.md, because it waits.");
  });
});

describe("a held file an incoming commit changes too", () => {
  const STUCK = { stuck: true, waitsOn: [NOTE.path] };

  it("is red even for a guess, and says first that saves do not reach the team", () => {
    core();
    draw([NOTE], STUCK);
    expect(said(NOTE.path)).toBe(
      "This project's saves are not reaching the team. An incoming commit changes notes/theme.md too, so a save still commits here, but nothing can be pushed until you settle this file. That commit and any after it wait. Held back: notes/theme.md, line 12, may hold a credential (token = ********). If it is one, keep it in a vault and name the vault entry here. If it is not, press Not a secret: everyone with access to the project will be able to read the value.",
    );
    expect(screen.getByRole("status").closest("[data-variant]")).toHaveAttribute(
      "data-variant",
      "trouble",
    );
  });

  it("does not say the file changed where only one that waits with it did", () => {
    core();
    draw([NOTE], { ...STUCK, beside: true });
    expect(said(NOTE.path)).toContain(
      "An incoming commit changes a file that waits with notes/theme.md, so a save",
    );
    expect(said(NOTE.path)).not.toContain("changes notes/theme.md too");
  });

  it("leaves the other held files as they are, and comes before them", () => {
    core();
    draw([DUMP, NOTE], STUCK);
    expect(screen.getAllByRole("status").map((one) => one.getAttribute("aria-label"))).toEqual([
      NOTE.path,
      DUMP.path,
    ]);
    expect(said(DUMP.path)).toMatch(/^Held back: exports\/dump\.bin is a new file/);
  });

  it("never folds, however many files are held", () => {
    core();
    const many = ["a", "b", "c", "d", "e"].map((name) => file(`notes/${name}.md`, [GUESS]));
    draw([...many, NOTE], STUCK);
    expect(screen.getByRole("status")).toHaveAccessibleName(NOTE.path);
  });
});

describe("the words around it", () => {
  it("names the file every push waits on in the title bar, or how many", () => {
    expect(stuckInTheBar([])).toBeUndefined();
    expect(stuckInTheBar(["notes/theme.md"])).toEqual({
      words: "Saves not shared: theme.md",
      tip: "This project's saves are not reaching the team. They stay on this machine until you settle notes/theme.md. Open Saving to settle it.",
      waiting: "notes/theme.md",
    });
    expect(stuckInTheBar(["a.md", "b.md"])).toEqual({
      words: "Saves not shared: 2 files",
      tip: "This project's saves are not reaching the team. They stay on this machine until you settle 2 files. Open Saving to settle them.",
      waiting: "2 files",
    });
  });

  it("says where the value goes, by how the project saves", () => {
    const cost = (mode: string, pushes = true) =>
      confirmSaid("a.env", KEY, { ...PUSH, mode, pushes }).body[1];
    expect(cost("push")).toBe(
      "This commits the file and pushes it to main, where everyone with access to the repo can read the value. Deleting it later does not take it out of the history.",
    );
    expect(cost("pr")).toContain("pushes it for a pull request");
    expect(cost("commit", false)).toBe(
      "This commits the file. Deleting it later does not take it out of the history.",
    );
    expect(confirmSaid("a.env", KEY, PUSH).body[0]).toBe(
      "a.env, line 3, is written in the format of an AWS access key (AKIA********).",
    );
  });

  it("names a key in the title bar, and counts guesses calmly", () => {
    expect(heldInTheBar([])).toBeUndefined();
    expect(heldInTheBar([NOTE])?.key).toBeUndefined();
    expect(heldInTheBar([NOTE])?.tip).toBe(
      "1 file is held back from the save. Open Saving to settle it.",
    );
    expect(heldInTheBar([NOTE, file("deploy.env", [KEY])])).toEqual({
      key: "Key held back",
      tip: "A key was found in deploy.env, so the save leaves that file out. Open Saving to settle it.",
    });
    expect(heldInTheBar([file("a", [KEY]), file("b", [KEY])])?.key).toBe("2 keys held back");
  });
});

describe("a held file's press and its confirmation", () => {
  it("states the push where the project names no save mode, as the core pushes then", () => {
    const cost = (pushes: boolean) =>
      confirmSaid("a.env", KEY, { ...PUSH, mode: null, pushes }).body[1];
    expect(cost(true)).toContain("and pushes it to main");
    expect(cost(false)).toBe(
      "This commits the file. Deleting it later does not take it out of the history.",
    );
  });

  it("is still under way on a view opened again, and what it answers is said there", async () => {
    let answer: (refused: unknown) => void = () => undefined;
    mockIPC((cmd) => (cmd === "mark_not_a_secret" ? new Promise((done) => (answer = done)) : null));
    const first = render(
      <HeldFiles
        plane={PLANE}
        secrets={[NOTE]}
        saving={PUSH}
        stuck={false}
        waitsOn={[]}
        beside={false}
        busy={false}
        onSaid={vi.fn()}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Not a secret" }));
    first.unmount();

    draw([NOTE]);
    expect(screen.getByRole("button", { name: "Not a secret" })).toHaveAttribute("data-pending");
    answer({ outcome: "refused", lines: ["A save of this project is running."] });
    await waitFor(() => expect(said(NOTE.path)).toMatch(/^A save of this project is running\./));
  });

  it("lists two values settled on one line as two", async () => {
    const complaints = vi.spyOn(console, "error");
    onTestFinished(() => complaints.mockRestore());
    core({ outcome: "more" });
    const two = { ...GUESS, line: 4 };
    const others = [
      { ...two, mark: "a" },
      { ...two, mark: "b" },
      { ...two, mark: "c" },
    ];
    const { again } = draw([file("a.env", others)]);
    const press = () =>
      userEvent.click(screen.getAllByRole("button", { name: "Not a secret: line 4" })[0]);
    await press();
    again([file("a.env", others.slice(1))]);
    await press();
    again([file("a.env", others.slice(2))]);
    const settled = () =>
      screen
        .getAllByRole("listitem")
        .filter((one) => one.textContent === "Line 4: marked not a secret");
    await waitFor(() => expect(settled()).toHaveLength(2));
    expect(complaints.mock.calls.join(" ")).not.toContain("same key");
  });
});
