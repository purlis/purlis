// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { holdsDefinite, SaveBlockedBySecret, whereAndWhy } from "./SaveBlockedBySecret";
import { hearSettingsShown, type SettingsAt } from "./settings/show";
import { forgetYourEditor, setYourEditor } from "./yourEditor";
import type { SecretAt } from "./bindings";

afterEach(() => {
  cleanup();
  clearMocks();
  forgetYourEditor();
});

const PLANE = "/home/dev/plane";

const NOTE: SecretAt = {
  path: "personas/devops/memory/the-client-is-now-tofu.md",
  reason: "value",
  why: "it looks like it holds a secret",
  was: null,
  findings: [
    { line: 5, kind: "credential assignment", certainty: "guess", shown: "token = ********" },
  ],
};

type Asked = { cmd: string; args: Record<string, unknown> };

/** The core: `open_blocked_file` answers `opened`, or throws it when it is an `Error`. */
function core(opened: null | Error = null): Asked[] {
  const asked: Asked[] = [];
  mockIPC((cmd, args) => {
    asked.push({ cmd, args: args as Record<string, unknown> });
    if (cmd === "open_blocked_file" && opened instanceof Error) throw opened.message;
    return null;
  });
  return asked;
}

describe("SaveBlockedBySecret", () => {
  it("names the file, the line, the kind and what it matched, never a value", () => {
    core();
    render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy={false}
        onSaveAgain={vi.fn()}
      />,
    );

    const notice = screen.getByRole("status", {
      name: "The save holds back personas/devops/memory/the-client-is-now-tofu.md",
    });
    expect(notice).toHaveTextContent(
      "personas/devops/memory/the-client-is-now-tofu.md, line 5: credential assignment (token = ********).",
    );
    expect(notice).toHaveTextContent("If it is not, reword the line. Then save again.");
    expect(within(notice).getByRole("button", { name: "Open the file" })).toBeInTheDocument();
    expect(within(notice).getByRole("button", { name: "Save again" })).toBeInTheDocument();
  });

  it("says a finding with no line was read through the file's escapes", () => {
    const found = { line: null, kind: "JWT", certainty: "definite", shown: null };
    expect(whereAndWhy({ ...NOTE, path: "a.json", findings: [found] })).toBe(
      "a.json, read through its escapes: JWT.",
    );
  });

  it("says why a file is held back whole, and nothing of a credential", () => {
    core();
    const link: SecretAt = {
      path: "personas/devops/memory/link.md",
      reason: "link",
      why: "it is a link",
      was: null,
      findings: [],
    };
    render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[link]}
        updatesWait={false}
        busy={false}
        onSaveAgain={vi.fn()}
      />,
    );

    const notice = screen.getByRole("status");
    expect(notice).toHaveTextContent("personas/devops/memory/link.md: it is a link.");
    expect(notice).not.toHaveTextContent("credential");
  });

  it("says the size a new file is held back for, and its way out", () => {
    core();
    draw([
      {
        path: "exports/dump.bin",
        reason: "large",
        why: "it is new and 11.0 MB, and purlis reads no file over 10 MB",
        was: null,
        findings: [],
      },
    ]);

    const notice = screen.getByRole("status");
    expect(notice).toHaveTextContent("exports/dump.bin: it is new and 11.0 MB");
    expect(notice).toHaveTextContent(
      "Name it in the project's .gitignore, or move it out of the project, then save again.",
    );
  });

  it("still draws a file held back for a reason this window does not know", () => {
    core();
    draw([{ path: "a.md", reason: "newer", why: "it waits", was: null, findings: [] }]);

    expect(screen.getByRole("status")).toHaveTextContent(
      "a.md: it waits. It stays on disk, and is not saved. Settle that, then save again.",
    );
  });

  it("asks the core to open the file it named, in your editor", async () => {
    const asked = core();
    setYourEditor("zed");
    render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy={false}
        onSaveAgain={vi.fn()}
      />,
    );

    await userEvent.click(screen.getByRole("button", { name: "Open the file" }));

    expect(asked.filter((one) => one.cmd === "open_blocked_file")).toEqual([
      {
        cmd: "open_blocked_file",
        args: { plane: PLANE, path: NOTE.path, editor: "zed" },
      },
    ]);
  });

  it("asks for an editor where none is chosen, with the link to where one is", async () => {
    const asked = core();
    const links: SettingsAt[] = [];
    const heard = hearSettingsShown((at) => links.push(at));
    render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy={false}
        onSaveAgain={vi.fn()}
      />,
    );

    await userEvent.click(screen.getByRole("button", { name: "Open the file" }));

    expect(asked.filter((one) => one.cmd === "open_blocked_file")).toEqual([]);
    expect(screen.getByRole("status")).toHaveTextContent("Choose your editor in Settings first.");
    await userEvent.click(screen.getByRole("button", { name: "Choose your editor" }));
    heard();
    expect(links).toEqual([
      { level: "you", plane: PLANE, link: { group: "you.editor", setting: "you.editor.yours" } },
    ]);
  });

  it("says the core's refusal beside the file it refused", async () => {
    core(new Error("purlis opens only a file the save holds back"));
    setYourEditor("zed");
    render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy={false}
        onSaveAgain={vi.fn()}
      />,
    );

    await userEvent.click(screen.getByRole("button", { name: "Open the file" }));

    expect(await screen.findByText(/purlis opens only a file the save holds back/)).toBeTruthy();
  });

  it("saves again on the press, and not while a save runs", async () => {
    core();
    const again = vi.fn();
    const { rerender } = render(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy={false}
        onSaveAgain={again}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Save again" }));
    expect(again).toHaveBeenCalledTimes(1);

    rerender(
      <SaveBlockedBySecret
        plane={PLANE}
        secrets={[NOTE]}
        updatesWait={false}
        busy
        onSaveAgain={again}
      />,
    );
    const busy = screen.getByRole("button", { name: "Save again" });
    expect(busy).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(busy);
    expect(again).toHaveBeenCalledTimes(1);
  });

  it("draws a Notice for every held file, with every value in it", () => {
    core();
    const second = { line: 9, kind: "JWT", certainty: "definite", shown: null };
    const many: SecretAt[] = Array.from({ length: 7 }, (_, n) => ({
      ...NOTE,
      path: `notes/${n}.md`,
      findings: [...NOTE.findings, second],
    }));
    draw(many);

    expect(screen.getAllByRole("status")).toHaveLength(7);
    expect(
      screen.getByText(
        /notes\/6\.md, line 5: credential assignment \(token = \*{8}\); line 9: JWT\./,
      ),
    ).toBeInTheDocument();
    expect(holdsDefinite(many)).toBe(true);
    expect(holdsDefinite([NOTE])).toBe(false);
  });

  it("says that updates wait, and which name a moved file is still saved under", () => {
    core();
    draw([{ ...NOTE, was: "notes/old.md" }]);

    const notice = screen.getByRole("status");
    expect(notice).toHaveTextContent("Until then it stays saved as notes/old.md.");
    expect(notice).toHaveTextContent("purlis brings in no updates by itself until it is settled.");
  });
});

/** The Notices for `secrets`, in a project with a remote. */
function draw(secrets: SecretAt[]) {
  return render(
    <SaveBlockedBySecret
      plane={PLANE}
      secrets={secrets}
      updatesWait
      busy={false}
      onSaveAgain={vi.fn()}
    />,
  );
}
