// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactElement } from "react";
import type { StudioSkill } from "./bindings";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { AddVision } from "./AddVision";
import { DeleteVault } from "./DeleteVault";
import { DeleteWorkspace } from "./DeleteWorkspace";
import { NewBranch } from "./NewBranch";
import { NewPersona } from "./NewPersona";
import { NewProject } from "./NewProject";
import { NewVault } from "./NewVault";
import { NewWorkspace } from "./NewWorkspace";
import { NewSkillDialog } from "./NewSkillDialog";
import { PinToWorkspace, UnpinArtifact } from "./PinToWorkspace";
import { RemovePersona } from "./RemovePersona";
import { RemoveFromWorkspace } from "./RemoveFromWorkspace";
import { RenameChat } from "./RenameChat";
import { RenameTab } from "./RenameTab";
import { RenameWorkspace } from "./RenameWorkspace";
import { MoveDialog, RenameDialog } from "./SkillChangeDialogs";
import { SkillCopy } from "./SkillCopy";
import { WorkspaceWriteDialog } from "./WorkspaceWrites";
import { userEvent } from "@testing-library/user-event";

afterEach(() => {
  cleanup();
  clearMocks();
});

const none = () => undefined;

const PROJECT_LEVEL = { at: "project", local: false } as const;
const LEVELS = [
  { level: PROJECT_LEVEL, label: "project" },
  { level: { at: "workspace", name: "ops", local: false } as const, label: "workspace ops" },
];

const SKILL: StudioSkill = {
  name: "deploy",
  source_label: null,
  level: "project",
  label: "project",
  copy_workspace: null,
  local: false,
  grant: "root",
  granted: { to: "root" },
  turned_off: false,
  not_granted: null,
  on: true,
  left_out: null,
  accept: null,
  description: "Ships it.",
  folder: "skills/deploy",
  written: "deploy",
  named: false,
  unchecked: null,
  owner: null,
  switch: null,
  compat: [],
  lint: [],
  hidden: [],
  pinned: false,
  hidden_in: [],
  replaced_in: [],
  archived: false,
  pinned_by: [],
};

/**
 * **A dialog at work says what it is doing** (#630, DS-8; `docs/ui-copy.md`, *Work in
 * progress*): its act, pressed, reads as a present participle with an ellipsis until the core
 * answers, as Rename workspace's `Renaming…` and Start's `Starting…` already do. A button that
 * only greys out says nothing about whether the press was taken.
 *
 * **Each is unavailable while it works, never disabled** (#9850, #9953): it says
 * `aria-disabled` and `aria-busy`, so the keyboard stays on it for a refusal.
 */
describe("a dialog at work", () => {
  const unavailable: [string, ReactElement, string | RegExp][] = [
    ["New branch", <NewBranch repo="svc" making onCut={none} onCancel={none} />, "Creating…"],
    [
      "Delete workspace",
      <DeleteWorkspace workspace="alpha" atRisk={[]} deleting onDelete={none} onCancel={none} />,
      "Deleting…",
    ],
    [
      "Delete persona",
      <RemovePersona persona="ops" deleting onDelete={none} onCancel={none} />,
      "Deleting…",
    ],
    ["New persona", <NewPersona plane="ops" making onCreate={none} onCancel={none} />, "Creating…"],
    [
      "New vault",
      <NewVault plane="ops" making onCreate={none} onMade={none} onCancel={none} />,
      "Creating…",
    ],
    [
      "New workspace",
      <NewWorkspace plane="ops" planeId="ops" making onCreate={none} onCancel={none} />,
      "Creating…",
    ],
    [
      "Delete vault",
      <DeleteVault vault="db" deleting onDelete={none} onCancel={none} />,
      "Deleting…",
    ],
    [
      "Add a vision",
      <AddVision workspace="alpha" current="" saving onSave={none} onCancel={none} />,
      "Saving…",
    ],
    [
      "Rename chat",
      <RenameChat name="steward 3" renaming onRename={none} onCancel={none} />,
      "Renaming…",
    ],
    [
      "Rename tab",
      <RenameTab
        renames={{ kind: "chat", session: 7 }}
        name="steward 3"
        chat="steward 3"
        own={false}
        busy
        onRename={none}
        onClear={none}
        onCancel={none}
      />,
      "Renaming…",
    ],
    [
      "Rename workspace",
      <RenameWorkspace
        workspace="alpha"
        startsFresh={null}
        renaming
        onRename={none}
        onCancel={none}
      />,
      "Renaming…",
    ],
    [
      "Pin to workspace",
      <PinToWorkspace
        project="ops"
        workspace="alpha"
        ask={{
          live: true,
          folder: "page",
          copied: false,
          name: "Page",
          icon: "chart",
          pinned: false,
        }}
        pinning
        onPin={none}
        onCancel={none}
      />,
      "Pinning…",
    ],
    [
      "Unpin from workspace",
      <UnpinArtifact
        project="ops"
        workspace="alpha"
        pin={{
          id: "id-page",
          folder: "page",
          name: "Page",
          icon: "chart",
          missing: null,
          live: true,
          too_large: null,
          fresh: null,
        }}
        live
        unpinning
        onUnpin={none}
        onCancel={none}
      />,
      "Unpinning…",
    ],
    [
      "Make my own copy",
      <SkillCopy
        builtIns={["browser", "secrets"]}
        descriptionOf={(name) => `What ${name} does.`}
        from="browser"
        levels={LEVELS}
        start={PROJECT_LEVEL}
        busy
        onEdit={none}
        onCopy={none}
        onCancel={none}
      />,
      "Copying…",
    ],
    [
      "Rename a skill",
      <RenameDialog
        plane="p"
        skill={SKILL}
        level={PROJECT_LEVEL}
        taken={[]}
        busy
        onEdit={none}
        onRename={none}
        onClose={none}
      />,
      "Renaming…",
    ],
    [
      "Move a skill",
      <MoveDialog
        plane="p"
        skill={SKILL}
        from={PROJECT_LEVEL}
        levels={LEVELS}
        workspaces={["ops"]}
        busy
        onEdit={none}
        onMove={none}
        onClose={none}
      />,
      "Moving…",
    ],
    [
      "New file",
      <WorkspaceWriteDialog
        asking={{
          does: {
            verb: "newWorkspaceEntry",
            at: { workspace: "alpha", repo: "", piece: null, path: "notes" },
            folder: false,
          },
          busy: true,
        }}
        onName={none}
        onGoOn={none}
        onTrash={none}
        onClose={none}
      />,
      "Creating…",
    ],
    [
      "Open repo",
      <NewProject making={false} opening onCreate={none} onOpenRepo={none} onCancel={none} />,
      /^Open repo/,
    ],
  ];

  for (const [name, dialog, doing] of unavailable) {
    it(`${name} says ${String(doing)} on its act while it runs, unavailable but focusable`, () => {
      mockIPC(() => new Promise(() => undefined));
      render(dialog);
      const act = screen.getByRole("button", { name: doing, hidden: true });
      expect(act).toHaveAttribute("aria-disabled", "true");
      expect(act).toHaveAttribute("aria-busy", "true");
      expect(act).not.toBeDisabled();
    });
  }
});

describe("New skill at work (#9953)", () => {
  it("keeps its act unavailable but focusable while it runs, once a way is picked", async () => {
    mockIPC(() => new Promise(() => undefined));
    render(
      <NewSkillDialog
        plane="p"
        levels={LEVELS}
        start={PROJECT_LEVEL}
        takenAt={() => []}
        busy
        onEdit={none}
        onMake={none}
        onDraft={none}
        onSources={none}
        onClose={none}
      />,
    );
    // It opens on how to make the skill; its act is drawn once a way is picked.
    await userEvent.click(screen.getByRole("button", { name: /Ask a chat to draft it/ }));
    const act = await screen.findByRole("button", { name: /^Open a chat/, hidden: true });
    expect(act).toHaveAttribute("aria-disabled", "true");
    expect(act).toHaveAttribute("aria-busy", "true");
    expect(act).not.toBeDisabled();
  });
});

describe("Remove from workspace (#630)", () => {
  it("says what it does in the reader's words, not the file underneath", () => {
    render(
      <RemoveFromWorkspace plane="ops" workspace="alpha" repo="svc" onClose={none} onDone={none} />,
    );
    expect(screen.getByText(/alpha stops naming svc\. Nothing is deleted/)).toBeInTheDocument();
    expect(screen.queryByText(/workspace\.json/)).not.toBeInTheDocument();
  });

  it("says Removing… while it runs, and Escape does not close it under the answer", async () => {
    mockIPC(() => new Promise(() => undefined));
    const onClose = vi.fn();
    render(
      <RemoveFromWorkspace
        plane="ops"
        workspace="alpha"
        repo="svc"
        onClose={onClose}
        onDone={none}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remove from workspace" }));
    const removing = await screen.findByRole("button", { name: "Removing…" });
    expect(removing).toHaveAttribute("aria-disabled", "true");
    expect(removing).toHaveAttribute("aria-busy", "true");
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveAttribute("aria-disabled", "true");
    await userEvent.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("keeps the keyboard on its act through a refusal, and is pressed once (#9835)", async () => {
    let refuse: (why: unknown) => void = none;
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      return new Promise((_, no) => (refuse = no));
    });
    render(
      <RemoveFromWorkspace plane="ops" workspace="alpha" repo="svc" onClose={none} onDone={none} />,
    );
    // It opens on Cancel, the safe answer; the person moves to the act and presses Return.
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus());
    const remove = screen.getByRole("button", { name: "Remove from workspace" });
    act(() => remove.focus());
    await userEvent.keyboard("{Enter}");
    const removing = await screen.findByRole("button", { name: "Removing…" });
    expect(removing).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(asked.filter((cmd) => cmd === "drop_repo_membership")).toHaveLength(1);

    act(() => refuse("the workspace is not yours"));
    expect(await screen.findByRole("alert")).toHaveTextContent("the workspace is not yours");
    expect(screen.getByRole("button", { name: "Remove from workspace" })).toHaveFocus();
  });
});

describe("New project at work (#630)", () => {
  it("says it is copying the repo while one opens, in the first run's words", () => {
    render(<NewProject making={false} opening onCreate={none} onOpenRepo={none} onCancel={none} />);
    expect(screen.getByText("Copying your repo into its workspace…")).toBeInTheDocument();
  });

  it("says Creating… on Create project while a project of its own is made", () => {
    render(<NewProject making opening={false} onCreate={none} onOpenRepo={none} onCancel={none} />);
    const creating = screen.getByRole("button", { name: "Creating…", hidden: true });
    expect(creating).toHaveAttribute("aria-disabled", "true");
    expect(creating).toHaveAttribute("aria-busy", "true");
    expect(creating).not.toBeDisabled();
  });

  it("calls a code repository a repo, everywhere it is named", () => {
    render(
      <NewProject
        making={false}
        opening={false}
        onCreate={none}
        onOpenRepo={none}
        onCancel={none}
      />,
    );
    expect(document.body.textContent).not.toMatch(/repository/i);
    expect(screen.getByLabelText("Repo to adopt")).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Browse for the repo to adopt", hidden: true }),
    ).toBeTruthy();
  });
});
