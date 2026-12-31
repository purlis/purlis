// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { ForgeBrowserSignIn } from "./ForgeBrowserSignIn";
import { ForgeSignIn } from "./ForgeSignIn";
import { ForgeSignInEnded } from "./ForgeSignInEnded";
import { PoolPinChangedNotice } from "./PoolPinChangedNotice";
import type { Ending } from "./QuitWarning";
import { SessionBusNotice } from "./SessionBusNotice";
import { YourRepos } from "./YourRepos";

/**
 * **A dialog a Notice or the welcome opens takes only itself when it cannot be drawn** (#11035):
 * the Notice or the page it was opened from stays, whether it fails as it is drawn or as it
 * closes, and it opens again. `edges.guard.test.tsx` holds that no other is drawn bare.
 */

const fault = vi.hoisted(() => ({ drawing: false, closing: false }));

/** What stands for each dialog here: it fails as `fault` says, and leaves by its way out. */
function Standing({ out }: { out: () => void }) {
  if (fault.drawing) throw new Error("the dialog broke");
  useEffect(
    () => () => {
      if (fault.closing) throw new Error("the dialog broke as it closed");
    },
    [],
  );
  return <button onClick={out}>Leave it</button>;
}
function Cancelled({ onCancel }: { onCancel: () => void }) {
  return <Standing out={onCancel} />;
}

vi.mock("./ForgeDeviceSignIn", () => ({ ForgeDeviceSignIn: Cancelled }));
vi.mock("./ForgeGitLabSignIn", () => ({ ForgeGitLabSignIn: Cancelled }));
vi.mock("./ForgeTokenSignIn", () => ({ ForgeTokenSignIn: Cancelled }));
vi.mock("./settings/pools", async (original) => ({
  ...(await original<typeof import("./settings/pools")>()),
  RemovePool: Cancelled,
}));
vi.mock("./QuitWarning", async (original) => ({
  ...(await original<typeof import("./QuitWarning")>()),
  MidTurn: ({ onWait }: { onWait: () => void }) => <Standing out={onWait} />,
}));

const account = (kind: string, host: string) => ({
  id: `${kind}-1`,
  kind,
  host,
  login: "dev",
  method: "browser",
  signed_in: false,
  scopes: [],
});

/** What the core answers in each case, by command. */
const core = (answers: Record<string, unknown>) =>
  mockIPC((cmd) => (cmd === "plugin:event|listen" ? 1 : (answers[cmd] ?? null)));

const MID_TURN: Ending = {
  key: "1",
  project: "plane",
  name: "ide.1",
  harness: "claude",
  cwd: null,
  state: "running",
};
const nothing = () => undefined;

type Case = {
  /** The dialog, and what it is opened from. */
  name: string;
  drawn: ReactElement;
  answers?: Record<string, unknown>;
  /** The button that opens it, which must stay. */
  opens: string;
};

const CASES: Case[] = [
  {
    name: "the restart question of the session bus Notice",
    drawn: <SessionBusNotice chats={[MID_TURN]} />,
    answers: { session_bus: { says: "No session bus.", can_restart: true } },
    opens: "Restart with the full desktop integration",
  },
  {
    name: "Remove pool, from the Notice of a pool whose pin changed",
    drawn: <PoolPinChangedNotice onCheckAndTrust={nothing} />,
    answers: {
      pools_pin_changed: [{ pool: "box", title: "box changed", said: "Its key.", host: "box" }],
    },
    opens: "Remove pool…",
  },
  {
    name: "the GitLab sign-in, from the Notice of one that ended",
    drawn: <ForgeSignInEnded />,
    answers: { forge_accounts: [account("gitlab", "gitlab.com")] },
    opens: "Sign in again",
  },
  {
    name: "the GitHub sign-in, from the Notice of one that ended",
    drawn: <ForgeSignInEnded />,
    answers: { forge_accounts: [account("github", "github.com")] },
    opens: "Sign in again",
  },
  {
    name: "the token sign-in, from your repos",
    drawn: <YourRepos onPick={nothing} busy={false} />,
    answers: {
      forge_repo_list: {
        repos: [],
        reaches: [{ host: "github.com", kind: "github", login: null, listed: 0, trouble: null }],
      },
    },
    opens: "Sign in…",
  },
  {
    name: "the token sign-in, from the welcome's sign-in page",
    drawn: <ForgeSignIn onBack={nothing} onSignInToForge={nothing} />,
    answers: { first_run_found: { forges: [] } },
    opens: "Sign in with a token…",
  },
  {
    name: "the GitHub sign-in, from the browser sign-ins",
    drawn: <ForgeBrowserSignIn onSignedIn={nothing} />,
    opens: "Sign in with GitHub",
  },
  {
    name: "the GitLab sign-in, from the browser sign-ins",
    drawn: <ForgeBrowserSignIn onSignedIn={nothing} />,
    opens: "Sign in with GitLab",
  },
];

beforeEach(() => {
  Object.assign(fault, { drawing: false, closing: false });
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(nothing);
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

describe.each(CASES)("$name", ({ drawn, answers = {}, opens }) => {
  const opener = () => screen.findByRole("button", { name: opens });

  it("says so in its own place when it cannot be drawn, and opens again after Close", async () => {
    core(answers);
    render(drawn);
    fault.drawing = true;
    await userEvent.click(await opener());
    const broke = await screen.findByRole("dialog", { name: "This dialog hit an error" });
    await userEvent.click(within(broke).getByRole("button", { name: "Close" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    fault.drawing = false;
    await userEvent.click(await opener());
    expect(await screen.findByRole("button", { name: "Leave it" })).toBeInTheDocument();
  });

  it("leaves what it was opened from, saying nothing, when it fails as it closes", async () => {
    core(answers);
    render(drawn);
    await userEvent.click(await opener());
    fault.closing = true;
    await userEvent.click(await screen.findByRole("button", { name: "Leave it" }));

    expect(await opener()).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Leave it" })).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
