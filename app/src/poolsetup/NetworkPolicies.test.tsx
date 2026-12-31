// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupCheck } from "../bindings";
import { CheckList } from "../ui/checks/Checks";
import { ABOUT_NETWORK_POLICIES, NetworkPoliciesLine } from "./NetworkPolicies";

const said = (verdict: string, title: string, more: string): PoolSetupCheck => ({
  about: "network",
  verdict,
  title,
  more,
  took_ms: null,
  waiting_on: null,
});
const NOT_ENFORCED = said(
  "warn",
  "Network policies aren't enforced",
  "The pool works, but this cluster doesn't apply purlis's network rules for its runners. Checked from a runner 10 minutes ago.",
);

const draw = (check: PoolSetupCheck, pool: string | null, onChecked?: () => void) =>
  render(
    <CheckList aria-label="Network policies">
      <NetworkPoliciesLine check={check} pool={pool} onChecked={onChecked} />
    </CheckList>,
  );

afterEach(() => clearMocks());

describe("Whether network policies are enforced", () => {
  it("warns where they aren't, with a link to what it means", async () => {
    const opened: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plugin:opener|open_url") opened.push(args);
      return null;
    });
    draw(NOT_ENFORCED, "team");
    const line = within(screen.getByRole("list", { name: "Network policies" })).getByRole(
      "listitem",
    );
    expect(line).toHaveTextContent("Needs a look: Network policies aren't enforced");
    expect(line).toHaveTextContent("The pool works, but this cluster doesn't apply");
    await userEvent.click(screen.getByRole("button", { name: "Read about network policies" }));
    await waitFor(() =>
      expect(opened).toContainEqual(expect.objectContaining({ url: ABOUT_NETWORK_POLICIES })),
    );
  });

  it("links nowhere where they are, or where nothing was checked", () => {
    mockIPC(() => null);
    draw(said("ok", "Network policies are enforced", "Checked from a runner just now."), "team");
    draw(said("skip", "Network policies not checked", "Press Check again."), "team");
    expect(screen.queryByRole("button", { name: /Read about/ })).not.toBeInTheDocument();
  });

  it("has nothing to press before there is a pool", () => {
    mockIPC(() => null);
    draw(
      said("skip", "Network policies not checked yet", "purlis checks once a runner is up."),
      null,
    );
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("checks again from the pool's runner, and says why where it can't", async () => {
    const asked: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd !== "check_cluster_pool_network") return null;
      asked.push(args);
      // eslint-disable-next-line @typescript-eslint/only-throw-error -- a command refuses with its words.
      throw "the cluster didn't answer";
    });
    const checked = vi.fn();
    draw(NOT_ENFORCED, "team", checked);
    await userEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Couldn't check again: the cluster didn't answer",
    );
    expect(asked).toEqual([{ name: "team" }]);
    expect(checked).toHaveBeenCalledOnce();
  });
});
