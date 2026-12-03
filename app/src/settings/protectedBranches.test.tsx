// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { ProtectedBranchRow } from "../bindings";
import { accountsGroup } from "./accounts";
import { protectedBranches } from "./protectedBranches";
import { findGrid } from "../ui/table/table.testkit";

/**
 * **You › Accounts › Protected branches** (#8747): the branches Protect this branch protected,
 * each with Remove, which names the ruleset and nothing else.
 */

let listed: ProtectedBranchRow[];
let sent: { cmd: string; args: Record<string, unknown> }[];
let refusal: string | undefined;

const branch = (name: string, ruleset: string): ProtectedBranchRow => ({
  account: "01ACCOUNT",
  host: "github.com",
  repo: "acme/api",
  branch: name,
  ruleset,
});

beforeEach(() => {
  listed = [branch("m75-policy", "7"), branch("phase-1-proven", "9")];
  sent = [];
  refusal = undefined;
  mockIPC((cmd, args) => {
    sent.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "protected_branches") return structuredClone(listed);
    if (cmd === "unprotect_branch") {
      if (refusal !== undefined) throw refusal;
      listed = listed.filter((one) => one.ruleset !== (args as { ruleset: string }).ruleset);
      return null;
    }
    if (cmd === "forget_protected_branch") {
      listed = listed.filter((one) => one.ruleset !== (args as { ruleset: string }).ruleset);
      return null;
    }
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

function Protected() {
  const { control } = protectedBranches.useControl();
  return <>{control({ id: "protected", labelledBy: "protected-label" })}</>;
}

describe("You › Accounts › Protected branches", () => {
  it("is a row of the Accounts group", () => {
    expect(accountsGroup().settings).toContain(protectedBranches);
  });

  it("lists each branch with its repo, and Remove sends its ruleset and reads the list again", async () => {
    const user = userEvent.setup();
    render(<Protected />);
    const table = await findGrid(screen, "Protected branches");
    expect(
      within(table)
        .getAllByRole("rowheader")
        .map((one) => one.textContent),
    ).toEqual(["m75-policy", "phase-1-proven"]);
    await user.click(
      within(table).getByRole("button", {
        name: "Remove the protection of phase-1-proven in acme/api",
      }),
    );
    await waitFor(() =>
      expect(sent.find((one) => one.cmd === "unprotect_branch")?.args).toEqual({
        host: "github.com",
        repo: "acme/api",
        ruleset: "9",
      }),
    );
    await waitFor(() =>
      expect(
        within(table)
          .getAllByRole("rowheader")
          .map((one) => one.textContent),
      ).toEqual(["m75-policy"]),
    );
  });

  it("says where none is protected yet", async () => {
    listed = [];
    render(<Protected />);
    expect(await screen.findByText(/No branch protected yet/)).toBeTruthy();
  });

  it("keeps the branch listed where removing it did not work", async () => {
    const user = userEvent.setup();
    refusal = "the forge did not do it: Not Found (HTTP 403)";
    function WithError() {
      const used = protectedBranches.useControl();
      return (
        <>
          {used.error?.map((said) => (
            <p key={said} role="alert">
              {said}
            </p>
          ))}
          {used.control({ id: "protected", labelledBy: "protected-label" })}
        </>
      );
    }
    render(<WithError />);
    const table = await findGrid(screen, "Protected branches");
    await user.click(
      within(table).getByRole("button", {
        name: "Remove the protection of m75-policy in acme/api",
      }),
    );
    expect((await screen.findByRole("alert")).textContent).toBe(refusal);
    expect(within(table).getAllByRole("rowheader")).toHaveLength(2);
  });

  it("keeps a branch whose Remove the forge answered 404, and offers Forget it here on its row alone", async () => {
    const user = userEvent.setup();
    refusal =
      "the forge did not do it: Not Found (HTTP 404). GitHub says this where the ruleset is gone and also where your sign-in may not change the repo's settings, so purlis still lists it. Forget it here only if it is gone.";
    function WithError() {
      const used = protectedBranches.useControl();
      return (
        <>
          {used.error?.map((said) => (
            <p key={said} role="alert">
              {said}
            </p>
          ))}
          {used.control({ id: "protected", labelledBy: "protected-label" })}
        </>
      );
    }
    render(<WithError />);
    const table = await findGrid(screen, "Protected branches");
    expect(within(table).queryByRole("button", { name: /^Forget/ })).toBeNull();
    await user.click(
      within(table).getByRole("button", {
        name: "Remove the protection of m75-policy in acme/api",
      }),
    );
    expect((await screen.findByRole("alert")).textContent).toBe(refusal);
    expect(within(table).getAllByRole("rowheader")).toHaveLength(2);
    expect(sent.some((one) => one.cmd === "forget_protected_branch")).toBe(false);
    const forget = await within(table).findByRole("button", {
      name: "Forget the protection of m75-policy in acme/api here",
    });
    expect(within(table).getAllByRole("button", { name: /^Forget/ })).toHaveLength(1);
    await user.click(forget);
    await waitFor(() =>
      expect(sent.find((one) => one.cmd === "forget_protected_branch")?.args).toEqual({
        host: "github.com",
        repo: "acme/api",
        ruleset: "7",
      }),
    );
    await waitFor(() =>
      expect(
        within(table)
          .getAllByRole("rowheader")
          .map((one) => one.textContent),
      ).toEqual(["phase-1-proven"]),
    );
  });
});
