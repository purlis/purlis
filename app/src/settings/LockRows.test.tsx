// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { LockForge, LockRow } from "../bindings";
import { userEvent } from "@testing-library/user-event";
import {
  ACCEPT_GAP,
  FORGE_SAID,
  LOCK_ROWS_SETTING,
  LockRows,
  NO_REPO_YET,
  STATE_SAID,
  STATE_SAYS,
  NO_LONGER_READ,
  WITHDRAW_ALL,
  WITHDRAW_GAP,
  keptSaid,
  lockRowsSetting,
  type LockRead,
} from "./lockRows";
import {
  BYPASS_SAYS,
  DEPLOY_KEYS_SAYS,
  GITHUB_RULESET_REFUSED,
  GITLAB_TAGS_REFUSED,
  NO_ACCOUNT_CHOSEN,
  cannotRead,
  deployKeysAccepted,
  deployKeysReopened,
  locked,
  lockedExcept,
  lockedExceptAccepted,
  notLocked,
  notLockedByDeployKeys,
  notLockedPersonBypasses,
  notRead,
} from "./lockRows.testkit";

/**
 * **Settings › Project › Repo locks** (G12a, #7208): a row per repo a chat works in, each state in
 * plain words on GitHub and on GitLab, why a lock cannot be read, and no row for a repo no chat
 * works in.
 */

const PLANE = "/home/dev/plane";
const IDS = { id: LOCK_ROWS_SETTING, labelledBy: undefined, label: "Repos" };

afterEach(() => {
  cleanup();
  clearMocks();
});

function shown(rows: LockRow[]) {
  const read: LockRead = { status: "ok", rows };
  return render(<LockRows ids={IDS} read={read} />);
}

/** The fold of `repo`, by its trigger's words. */
function fold(repo: string) {
  return screen.getByTestId(`lock-${repo}`);
}

const FORGES: LockForge[] = ["github", "gitlab"];

describe("the lock row", () => {
  it("a_repo_with_no_chat_shows_no_lock_row: the core's rows are all that is drawn", async () => {
    // The core answers only the repos a chat works in; the window draws those and no other.
    mockIPC((cmd) => (cmd === "lock_shown" ? [locked("gitlab", "acme/app")] : null));
    function Row() {
      const setting = lockRowsSetting(PLANE);
      return <>{setting.useControl().control(IDS)}</>;
    }
    render(<Row />);

    await waitFor(() => expect(screen.getByTestId("lock-acme/app")).toBeTruthy());
    expect(screen.queryByTestId("lock-acme/gone")).toBeNull();
  });

  it("says so when no chat works in a repo of the project", async () => {
    mockIPC((cmd) => (cmd === "lock_shown" ? [] : null));
    function Row() {
      const setting = lockRowsSetting(PLANE);
      return <>{setting.useControl().control(IDS)}</>;
    }
    render(<Row />);

    expect(await screen.findByText(NO_REPO_YET)).toBeTruthy();
  });

  it("says the core's refusal when the locks cannot be read", async () => {
    mockIPC((cmd) => {
      if (cmd === "lock_shown") throw new Error("the project is not open");
      return null;
    });
    function Row() {
      const setting = lockRowsSetting(PLANE);
      return <>{setting.useControl().control(IDS)}</>;
    }
    render(<Row />);

    expect(await screen.findByText("purlis could not read the repos' locks.")).toBeTruthy();
  });

  for (const forge of FORGES) {
    describe(`on ${FORGE_SAID[forge]}`, () => {
      it("draws a locked repo folded, with its badge and its sentence", () => {
        shown([locked(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.locked)).toBeTruthy();
        expect(within(row).getByRole("button").getAttribute("aria-expanded")).toBe("false");
      });

      it("draws a repo locked except the person's bypass, with the bypass named", async () => {
        shown([lockedExcept(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.locked_except)).toBeTruthy();
        within(row).getByRole("button").click();
        await waitFor(() =>
          expect(within(row).getByText(STATE_SAYS.locked_except_bypass)).toBeTruthy(),
        );
        expect(within(row).queryByText(STATE_SAYS.locked_except)).toBeNull();
        const accepted = within(row).getByRole("list", { name: "Accepted gaps" });
        expect(within(accepted).getByText(BYPASS_SAYS)).toBeTruthy();
      });

      it("says a repo locked but for gaps the person accepted is stopped by the forge", async () => {
        shown([lockedExceptAccepted(forge)]);

        const row = fold("acme/app");
        within(row).getByRole("button").click();
        await waitFor(() => expect(within(row).getByText(STATE_SAYS.locked_except)).toBeTruthy());
        expect(within(row).queryByText(STATE_SAYS.locked_except_bypass)).toBeNull();
      });

      it("says a repo with an open gap is not fully locked, not that the forge stops nothing", () => {
        shown([notLocked(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.not_locked)).toBeTruthy();
        expect(within(row).getByText(STATE_SAYS.not_locked)).toBeTruthy();
        expect(within(row).queryByText(/The forge does not stop/)).toBeNull();
      });

      it("says the forge does not stop a chat only where the person's sign-in can bypass it", () => {
        shown([notLockedPersonBypasses(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAYS.not_locked_bypass)).toBeTruthy();
        expect(within(row).queryByText(STATE_SAYS.not_locked)).toBeNull();
      });

      it("draws a repo whose lock is not read open, with why, and no sign-in or read time", () => {
        shown([notRead(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.not_read)).toBeTruthy();
        expect(within(row).getByRole("button").getAttribute("aria-expanded")).toBe("true");
        expect(within(row).getByText(NO_ACCOUNT_CHOSEN[forge])).toBeTruthy();
        expect(within(row).queryByText(/Chats act here as you/)).toBeNull();
        expect(within(row).queryByText(/ · read /)).toBeNull();
      });

      it("draws a repo that is not fully locked open, its open gaps before the accepted", () => {
        shown([notLockedPersonBypasses(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.not_locked)).toBeTruthy();
        const open = within(row).getByRole("list", { name: "Open gaps" });
        const rule = forge === "github" ? "ruleset" : "protection rule";
        expect(within(open).getByText(`No active ${rule} protects every tag.`)).toBeTruthy();
        expect(within(row).getByText(new RegExp(`${FORGE_SAID[forge]} · `))).toBeTruthy();
      });

      it("draws a repo whose lock cannot be read open, with why", () => {
        shown([cannotRead(forge)]);

        const row = fold("acme/app");
        expect(within(row).getByText(STATE_SAID.cannot_read)).toBeTruthy();
        const why = forge === "gitlab" ? GITLAB_TAGS_REFUSED : GITHUB_RULESET_REFUSED;
        expect(within(row).getByText(why)).toBeTruthy();
        expect(within(row).queryByText("What the lock does not close")).toBeNull();
      });

      it("names who acts and what the lock does not close", () => {
        shown([notLocked(forge)]);

        const row = fold("acme/app");
        expect(
          within(row).getByText(/Chats act here as you, the-person, through purlis\./),
        ).toBeTruthy();
        expect(within(row).getByText("What the lock does not close")).toBeTruthy();
      });
    });
  }

  it("draws one fold per repo, on both forges at once", () => {
    shown([locked("github", "acme/web"), cannotRead("gitlab", "acme/app")]);

    expect(fold("acme/web")).toBeTruthy();
    expect(fold("acme/app")).toBeTruthy();
  });
});

/** The Repo locks row as Settings draws it, reading and pressing through the faked core. */
function Pressable() {
  const setting = lockRowsSetting(PLANE);
  return <>{setting.useControl().control(IDS)}</>;
}

describe("the accept press (G12b)", () => {
  it("accepts an open gap, the row reads locked with gaps accepted, and Withdraw reverts it", async () => {
    const asked: { cmd: string; gap: unknown }[] = [];
    mockIPC((cmd, args) => {
      const gap = (args as { gap?: unknown } | undefined)?.gap;
      if (cmd === "lock_shown") return [notLockedByDeployKeys()];
      asked.push({ cmd, gap });
      if (cmd === "lock_gap_accept") return [deployKeysAccepted()];
      if (cmd === "lock_gap_withdraw") return [notLockedByDeployKeys()];
      return null;
    });
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    const open = within(row).getByRole("list", { name: "Open gaps" });
    // The deploy-key gap says how many keys today, and that a new one reopens it.
    expect(
      within(open).getByText(/\(2 today\).*A new write deploy key reopens this\./),
    ).toBeTruthy();
    await userEvent.click(within(open).getByRole("button", { name: ACCEPT_GAP }));

    await waitFor(() => expect(within(row).getByText(STATE_SAID.locked_except)).toBeTruthy());
    expect(asked).toEqual([
      {
        cmd: "lock_gap_accept",
        gap: {
          forge: "github",
          host: "github.com",
          repo: "acme/app",
          key: `key:${DEPLOY_KEYS_SAYS}`,
        },
      },
    ]);

    const accepted = within(row).getByRole("list", { name: "Accepted gaps" });
    await userEvent.click(within(accepted).getByRole("button", { name: WITHDRAW_GAP }));
    await waitFor(() => expect(within(row).getByText(STATE_SAID.not_locked)).toBeTruthy());
    expect(asked.map((one) => one.cmd)).toEqual(["lock_gap_accept", "lock_gap_withdraw"]);
  });

  it("offers no accept for a repo whose id the forge did not give", async () => {
    mockIPC((cmd) =>
      cmd === "lock_shown" ? [{ ...notLockedByDeployKeys(), can_accept: false }] : null,
    );
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    expect(within(row).queryByRole("button", { name: ACCEPT_GAP })).toBeNull();
  });

  it("offers no Withdraw on the person's own bypass, which is accepted by default", async () => {
    mockIPC((cmd) => (cmd === "lock_shown" ? [notLockedPersonBypasses("github")] : null));
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    expect(within(row).getByRole("button", { name: ACCEPT_GAP })).toBeTruthy();
    expect(within(row).queryByRole("button", { name: WITHDRAW_GAP })).toBeNull();
  });

  it("says the core's refusal in a Notice beside the row, and keeps the row as it was", async () => {
    const refusal =
      "This gap has changed since the row was drawn, so nothing was changed. Look at the repo's lock again, then choose.";
    mockIPC((cmd) => {
      if (cmd === "lock_shown") return [notLockedByDeployKeys()];
      if (cmd === "lock_gap_accept") throw refusal;
      return null;
    });
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    await userEvent.click(within(row).getByRole("button", { name: ACCEPT_GAP }));

    expect(await within(row).findByText(refusal)).toBeTruthy();
    expect(within(row).getByText(STATE_SAID.not_locked)).toBeTruthy();
  });
});

describe("every acceptance kept, and Withdraw all (#9507)", () => {
  it("lists an acceptance the lock no longer reads, says so, and Withdraw all takes it away", async () => {
    const asked: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "lock_shown") return [deployKeysReopened()];
      asked.push({ cmd, args });
      if (cmd === "lock_acceptances_withdraw_all") return [notLockedByDeployKeys()];
      return null;
    });
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    const kept = within(row).getByRole("list", { name: "Your acceptances" });
    // Open by default: one of them holds nothing open.
    expect(within(row).getByRole("button", { name: keptSaid(1) })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(within(kept).getByText(DEPLOY_KEYS_SAYS)).toBeTruthy();
    expect(within(kept).getByText(NO_LONGER_READ, { exact: false })).toBeTruthy();

    await userEvent.click(within(row).getByRole("button", { name: WITHDRAW_ALL }));

    await waitFor(() =>
      expect(within(row).queryByRole("list", { name: "Your acceptances" })).toBeNull(),
    );
    expect(asked).toEqual([
      {
        cmd: "lock_acceptances_withdraw_all",
        args: { plane: PLANE, repo: { forge: "github", host: "github.com", repo: "acme/app" } },
      },
    ]);
  });

  it("keeps the fold closed while the lock reads every acceptance kept", async () => {
    mockIPC((cmd) => (cmd === "lock_shown" ? [deployKeysAccepted()] : null));
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    // A repo locked but for gaps accepted is folded: open it first.
    await userEvent.click(within(row).getByRole("button", { name: /acme\/app/ }));
    expect(within(row).getByRole("button", { name: keptSaid(1) })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });

  it("draws no fold for a repo with nothing kept", async () => {
    mockIPC((cmd) => (cmd === "lock_shown" ? [notLockedByDeployKeys()] : null));
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    expect(within(row).queryByRole("button", { name: /Your acceptance/ })).toBeNull();
    expect(within(row).queryByRole("button", { name: WITHDRAW_ALL })).toBeNull();
  });

  it("says the core's refusal of Withdraw all beside the row", async () => {
    const refusal =
      "No chat of this project acts on this repo through purlis now, so there is nothing to accept for it.";
    mockIPC((cmd) => {
      if (cmd === "lock_shown") return [deployKeysReopened()];
      if (cmd === "lock_acceptances_withdraw_all") throw refusal;
      return null;
    });
    render(<Pressable />);

    const row = await screen.findByTestId("lock-acme/app");
    await userEvent.click(within(row).getByRole("button", { name: WITHDRAW_ALL }));

    expect(await within(row).findByText(refusal)).toBeTruthy();
    expect(within(row).getByRole("list", { name: "Your acceptances" })).toBeTruthy();
  });

  it("offers no Withdraw all where the rows only say", () => {
    shown([deployKeysReopened()]);
    expect(screen.queryByRole("button", { name: WITHDRAW_ALL })).toBeNull();
  });
});
