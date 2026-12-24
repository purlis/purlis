// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **How a pool's machine is reached, changed in place** (#10265, ADR 0123): nothing is kept until
 *  the person trusts what the machine shows. */
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { PoolConnection as Connection } from "../bindings";
import { PoolConnection } from "./PoolKept";

const AT: Connection = {
  route: "ssh://me@lab",
  identity: null,
  ca: null,
  cert: null,
  key: null,
  key_vault: null,
  key_name: null,
  context: null,
};

/** What the core was asked to trust. */
let trusted: { pool: string; to: Connection; fingerprint: string }[];
/** Why the core refuses to keep it, where a test has it refuse. */
let refuses: string | null;

beforeEach(() => {
  trusted = [];
  refuses = null;
  mockIPC((cmd, args) => {
    if (cmd === "pool_connection") return AT;
    if (cmd === "pool_connection_meet")
      return { state: "key", algorithm: "ssh-ed25519", fingerprint: "SHA256:met", known: null };
    if (cmd === "pool_connection_trust") {
      trusted.push(args as unknown as (typeof trusted)[number]);
      return refuses;
    }
    if (cmd === "docker_pools") return { pools: [], clusters: [], native: [] };
    return null;
  });
});
afterEach(() => clearMocks());

const typeAddress = async (to: string) => {
  const address = await screen.findByRole("textbox", { name: "The machine's address" });
  await userEvent.clear(address);
  await userEvent.type(address, to);
  return address;
};
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

describe.each([
  { kind: "Docker on another machine", pool: "far", native: false },
  { kind: "a machine without Docker", pool: "box", native: true },
])("How $kind is reached", ({ pool, native }) => {
  it("is kept only once the person trusts the key the machine shows", async () => {
    render(<PoolConnection pool={pool} host="lab" plane="p" native={native} />);
    await typeAddress("ada@10.0.0.7");
    await press("Check this machine");
    await screen.findByText("SHA256:met");
    expect(trusted).toEqual([]);
    await press("Trust this machine");
    await screen.findByText("Saved. purlis reaches the pool there from now on.");
    expect(trusted).toHaveLength(1);
    expect(trusted[0]).toMatchObject({
      pool,
      to: { ...AT, route: "ssh://ada@10.0.0.7" },
      fingerprint: "SHA256:met",
    });
  });

  it("says why it was not kept, with what was typed still there", async () => {
    refuses = "nothing answered there.";
    render(<PoolConnection pool={`${pool}-refused`} host="lab" plane="p" native={native} />);
    const address = await typeAddress("ssh://ada@elsewhere");
    await press("Check this machine");
    await press("Trust this machine");
    await screen.findByText(/^Nothing changed for pool .*: nothing answered there\.$/);
    await waitFor(() => expect(address).toHaveValue("ssh://ada@elsewhere"));
  });

  it("checks a machine again once its address changes after it was checked", async () => {
    render(<PoolConnection pool={`${pool}-again`} host="lab" plane="p" native={native} />);
    await typeAddress("ssh://ada@one");
    await press("Check this machine");
    await screen.findByText("SHA256:met");
    await typeAddress("ssh://ada@two");
    expect(screen.queryByRole("button", { name: "Trust this machine" })).toBeNull();
    expect(screen.getByRole("button", { name: "Check this machine" })).toBeEnabled();
  });
});

it("offers Docker's TLS fields only to a pool that has Docker", async () => {
  const { unmount } = render(<PoolConnection pool="tls-docker" host="lab" plane="p" />);
  await typeAddress("tcp://lab:2376");
  expect(screen.getByRole("textbox", { name: "Authority (CA) file" })).toBeInTheDocument();
  unmount();
  render(<PoolConnection pool="tls-native" host="lab" plane="p" native />);
  await typeAddress("tcp://lab:2376");
  expect(screen.queryByRole("textbox", { name: "Authority (CA) file" })).toBeNull();
});
