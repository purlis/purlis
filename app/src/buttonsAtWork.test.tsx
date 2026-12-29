// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type {
  ArchivedMemory,
  DeletedSkill,
  PlaneSaving,
  RepoSaving,
  VaultContents,
} from "./bindings";
import { KillSwitch } from "./KillSwitch";
import { LinkWorkItem } from "./LinkWorkItem";
import { MemoryArchiveTab } from "./MemoryArchiveTab";
import { Notice } from "./Notice";
import { ProtectionRow } from "./ProtectionRow";
import { RunnerWriteTab } from "./RunnerWriteTab";
import { SaveIndicator, SavingView } from "./SavingView";
import { SecretAskNotice } from "./SecretAskNotice";
import { DeletedPage } from "./SkillStudioDeleted";
import { VaultTab } from "./VaultTab";
import { ENTRIES, runAsk } from "./secretAsk.testkit";
import { CardButton } from "./ui/card/CardButton";
import { ACCEPT_GAP, LockRows } from "./settings/lockRows";
import { notLocked } from "./settings/lockRows.testkit";

/**
 * **A press shows on the button pressed, and on no other** (#10789), in the families whose buttons
 * share one busy flag: the one pressed is at work and keeps the keyboard, and those beside it are
 * off without being disabled, which would drop the keyboard to the page.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

/** The core, answering what `reads` holds, and leaving every other call unanswered. */
function core(reads: Record<string, unknown>) {
  mockIPC((cmd) => (cmd in reads ? reads[cmd] : new Promise(() => undefined)));
}

/** Presses `name`, and holds that it alone is at work, with the keyboard, `beside` it off. */
async function pressedAlone(name: string, beside: readonly string[]) {
  const pressed = await screen.findByRole("button", { name });
  await userEvent.click(pressed);
  await waitFor(() => expect(pressed).toHaveAttribute("aria-busy", "true"));
  expect(pressed).toHaveFocus();
  expect(pressed).not.toHaveAttribute("disabled");
  for (const one of beside) {
    const other = screen.getByRole("button", { name: one });
    expect(other, one).toHaveAttribute("aria-disabled", "true");
    expect(other, one).not.toHaveAttribute("disabled");
    expect(other, one).not.toHaveAttribute("aria-busy");
  }
}

describe("a press at work (#10789)", () => {
  it("shows on the way out of a Notice that was pressed, of two with one busy flag", async () => {
    function Two() {
      const [busy, setBusy] = useState(false);
      const fix = (label: string) => ({ label, busy, onPress: () => setBusy(true) });
      return (
        <Notice cause="two" fixes={[fix("Accept"), fix("Keep it on for me")]}>
          Your team turned the sandbox off.
        </Notice>
      );
    }
    render(<Two />);
    await pressedAlone("Keep it on for me", ["Accept"]);
  });

  it("marks no way out of a Notice whose press started nothing", async () => {
    render(
      <Notice cause="one" fixes={[{ label: "Accept", busy: false, onPress: () => undefined }]}>
        Read it first.
      </Notice>,
    );
    const accept = screen.getByRole("button", { name: "Accept" });
    await userEvent.click(accept);
    expect(accept).not.toHaveAttribute("aria-busy");
  });

  it("shows on a Secret ask's Not now, and not on its Allow", async () => {
    function Ask() {
      const [busy, setBusy] = useState(false);
      return (
        <SecretAskNotice
          ask={runAsk()}
          chat="developer 7"
          entries={() => Promise.resolve(ENTRIES)}
          busy={busy}
          onAnswer={() => setBusy(true)}
          onSaid={vi.fn()}
        />
      );
    }
    render(<Ask />);
    await pressedAlone("Not now", ["Fill and allow once"]);
  });

  it("shows on the repo being saved, and not on the project's Save", async () => {
    const plane = {
      stage: "changed",
      changed: ["notes/a.md"],
      ahead: 0,
      pr: null,
      request: "pull request",
      blocked: null,
      branch: "main",
      pushes: true,
      behind: 2,
      pushFailed: null,
      live: [],
      conflicts: [],
      conflictKeys: {},
      notice: null,
      mode: "push",
      modeFrom: "charter.toml",
      journal: [],
    } satisfies Partial<PlaneSaving>;
    const repo = {
      name: "svc",
      branch: "main",
      stage: "changed",
      changed: 1,
      pushes: true,
      request: "pull request",
      behind: 0,
      pr: null,
      mode: "push",
      modeFrom: "charter.toml",
      autosave: false,
    } as unknown as RepoSaving;
    core({ plane_saving: plane, workspace_saving: [repo], repo_saving: [repo] });
    render(<SavingView plane={PLANE} workspace="alpha" />);
    await pressedAlone("Save svc", ["Save", "Save all", "Save, then update"]);
  });

  it("shows on the move of a vault's token, and not on Put", async () => {
    const contents: VaultContents = {
      name: "ops",
      provider: "1password",
      count: 0,
      health: { ok: true, detail: "0 secrets" },
      secrets: [],
      refused: null,
      identity_unset_elsewhere: [],
      identity: [{ variable: "OP_TEAM_TOKEN", held: "environment" }] as VaultContents["identity"],
      identity_in_app_env: [],
      left_behind: [],
    };
    core({ vault_open: contents, secret_need_personas: [] });
    render(<VaultTab plane={PLANE} vault="ops" onChanged={vi.fn()} />);
    await pressedAlone("Move the token from purlis's environment", [
      "Put this vault's token in your system keychain",
      "Change how this vault signs in",
    ]);
  });

  it("shows on a restored memory's own name, and not on the other", async () => {
    const one = (archived: string): ArchivedMemory => ({
      archived,
      title: "Freeze",
      stamp: "2026-09-28 16:05",
      body: "No deploys on Friday.",
      path: `personas/steward/memory/archive/${archived}.md`,
    });
    core({ memory_archived: [one("freeze")] });
    render(
      <MemoryArchiveTab plane={PLANE} scope={{ kind: "persona", name: "steward" }} changed={0} />,
    );
    await userEvent.click(await screen.findByRole("option", { name: "Freeze" }));
    await pressedAlone("Restore memory", []);
  });

  it("shows on Dismiss of a runner's change, and not on Apply", async () => {
    core({
      runner_write: {
        path: "docs/a.md",
        session: 3,
        pool: "builds",
        applies: true,
        why: null,
        before: "a\n",
        after: "b\n",
        hunks: [],
      },
    });
    render(<RunnerWriteTab plane={PLANE} id={4} />);
    await pressedAlone("Dismiss", ["Apply"]);
  });

  it("shows on Bring back only for its own press, where the studio is busy with another", async () => {
    const deleted = {
      id: "d1",
      name: "deploy",
      label: "project",
      days_left: 9,
      in_history: true,
      clash: null,
    } as unknown as DeletedSkill;
    const page = (busy: boolean) => (
      <DeletedPage plane={PLANE} deleted={deleted} busy={busy} onBringBack={vi.fn()} />
    );
    render(page(true));
    const back = screen.getByRole("button", { name: "Bring back deploy" });
    expect(back).toHaveAttribute("aria-disabled", "true");
    expect(back).not.toHaveAttribute("disabled");
    expect(back).not.toHaveAttribute("aria-busy");
  });

  it("shows on the title bar's Update, and not on its Save", async () => {
    const saving = {
      stage: "changed",
      changed: ["a.md"],
      ahead: 0,
      behind: 2,
      request: "pull request",
      branch: "main",
    } as unknown as PlaneSaving;
    function Bar() {
      const [busy, setBusy] = useState(false);
      const act = () => setBusy(true);
      return (
        <SaveIndicator saving={saving} busy={busy} onOpen={vi.fn()} onSave={act} onUpdate={act} />
      );
    }
    render(<Bar />);
    const update = await screen.findByRole("button", { name: /^Update/ });
    await userEvent.click(update);
    await waitFor(() => expect(update.querySelector(".spinning")).not.toBeNull());
    expect(update).toHaveFocus();
    const save = screen.getByRole("button", { name: "Save the project" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(save.querySelector(".spinning")).toBeNull();
  });

  it("shows on the stop of every chat, and keeps the keyboard", async () => {
    core({ agents_stopped: false });
    render(<KillSwitch />);
    const stop = await screen.findByRole("button", { name: /stop every chat and shell/i });
    await userEvent.click(stop);
    await waitFor(() => expect(stop.querySelector(".spinning")).not.toBeNull());
    expect(stop).toHaveAttribute("aria-busy", "true");
    expect(stop).toHaveFocus();
  });

  it("keeps the keyboard on Use Basic sandbox while the page's act is done", () => {
    const row = (busy: boolean) => (
      <ProtectionRow
        value="off"
        onChange={vi.fn()}
        noSandbox={{ refused: { said: "The team's file keeps a vault." } } as never}
        disabled={busy}
      />
    );
    const { rerender } = render(row(false));
    const basic = screen.getByRole("button", { name: "Use Basic sandbox" });
    basic.focus();
    rerender(row(true));
    expect(basic).toHaveFocus();
    expect(basic).toHaveAttribute("aria-disabled", "true");
  });

  it("takes no press on a card while another is at work, and keeps the keyboard", async () => {
    const pick = vi.fn();
    const { rerender } = render(<CardButton title="acme/app" onPress={pick} />);
    const card = screen.getByRole("button", { name: "acme/app" });
    card.focus();
    rerender(<CardButton title="acme/app" onPress={pick} unavailable />);
    await userEvent.click(card);
    expect(pick).not.toHaveBeenCalled();
    expect(card).toHaveFocus();
    expect(card).not.toHaveAttribute("disabled");
  });

  it("keeps the keyboard on a dialog's answer while it links", () => {
    render(<LinkWorkItem chat="developer 7" linking onLink={vi.fn()} onCancel={vi.fn()} />);
    const link = screen.getByRole("button", { name: "Linking…" });
    expect(link).toHaveAttribute("aria-busy", "true");
    expect(link).not.toHaveAttribute("disabled");
  });
});

describe("a store that was refused (#10789)", () => {
  it("puts the keyboard in the emptied box of its variable, and says why", async () => {
    const contents = {
      name: "ops",
      provider: "1password",
      count: 0,
      health: { ok: true, detail: "0 secrets" },
      secrets: [],
      refused: null,
      identity_unset_elsewhere: [],
      identity: [
        { variable: "OP_A", held: "nowhere" },
        { variable: "OP_B", held: "nowhere" },
      ],
      identity_in_app_env: [],
      left_behind: [],
    };
    mockIPC((cmd) => {
      if (cmd === "vault_open") return contents;
      if (cmd === "secret_need_personas") return [];
      if (cmd === "vault_identity_put") throw "the keychain said no";
      return new Promise(() => undefined);
    });
    render(<VaultTab plane={PLANE} vault="ops" onChanged={vi.fn()} />);
    const box = await screen.findByLabelText("Token for $OP_B");
    await userEvent.type(box, "t0ken");
    await userEvent.click(screen.getByRole("button", { name: "Store the token for $OP_B" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("the keychain said no");
    await waitFor(() => expect(box).toHaveFocus());
    expect(box).toHaveValue("");
  });
});

describe("a press that never reached the core (#10789)", () => {
  it("says why on a repo's lock, and can be pressed again", async () => {
    render(
      <LockRows
        ids={{ id: "locks", labelledBy: undefined, label: "Repos" }}
        read={{
          status: "ok",
          rows: [notLocked("github")],
        }}
        onPress={() => Promise.reject(new Error("the app is closing"))}
      />,
    );
    const accept = screen.getAllByRole("button", { name: ACCEPT_GAP })[0];
    await userEvent.click(accept);
    expect(await screen.findByText(/the app is closing/)).toBeInTheDocument();
    await waitFor(() => expect(accept).not.toHaveAttribute("aria-disabled"));
  });
});
