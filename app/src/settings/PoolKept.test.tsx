// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **How a pool's machine is reached, changed in place** (#10265, ADR 0123): nothing is kept until
 *  the person trusts what the machine shows. */
import { questionSettles } from "../approvePlane.testkit";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ClusterPoolRow, PoolConnection as Connection, PoolRow } from "../bindings";
import { PoolBrowsers, PoolCluster, PoolConnection, PoolPrice } from "./PoolKept";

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

const TEAM: ClusterPoolRow = {
  name: "team",
  context: "kind-team",
  pool: "chats",
  namespace: "agents",
  operator_key: `ed25519:${"0a".repeat(32)}`,
  owned: false,
  network: {
    about: "network",
    verdict: "ok",
    title: "Network policies are enforced",
    more: "Checked from a runner 5 minutes ago.",
    took_ms: null,
    waiting_on: null,
  },
};

/** What the core was asked to trust. */
let trusted: { pool: string; to: Connection; fingerprint: string }[];
/** Why the core refuses to keep it, where a test has it refuse. */
let refuses: string | null;
/** The machine's answer to a check, where a test holds it back. */
let meets: Promise<unknown> | undefined;
/** The pools kept, and each save of a pool's own fields, held back where a test says so. */
let kept: PoolRow[];
let saved: Record<string, unknown>[];
let saves: Promise<unknown> | undefined;
/** The Docker context the address was read from. */
let context: string | null;

const MET = {
  state: "key",
  algorithm: "ssh-ed25519",
  fingerprint: "SHA256:met",
  known: null as boolean | null,
  known_by_another_type: false,
  revoked: false,
};

/** An answer a test gives when it says so. */
const heldBack = () => {
  let answer: (what: unknown) => void = () => undefined;
  const promise = new Promise<unknown>((resolve) => {
    answer = resolve;
  });
  return { promise, answer };
};

const row = (name: string): PoolRow => ({
  name,
  image: `ghcr.io/purlis/purlis-runner@sha256:${"4f".repeat(32)}`,
  limits: { cpus: "4", memory_mib: 8192, processes: 4096, tmp_mib: 4096 },
  suspend_after: "24h",
});

beforeEach(() => {
  trusted = [];
  refuses = null;
  meets = undefined;
  kept = [];
  saved = [];
  saves = undefined;
  context = null;
  mockIPC((cmd, args) => {
    if (cmd === "pool_connection") return { ...AT, context };
    if (cmd === "pool_setup_keep_pool_as_it_is") {
      context = null;
      return null;
    }
    if (cmd === "pool_connection_meet") return meets ?? MET;
    if (cmd === "pool_connection_trust") {
      trusted.push(args as unknown as (typeof trusted)[number]);
      return refuses;
    }
    if (cmd === "set_pool_price" || cmd === "set_pool_link_frames") {
      saved.push(args as Record<string, unknown>);
      return saves ?? null;
    }
    if (cmd === "docker_pools") return { pools: kept, clusters: [], native: [] };
    return null;
  });
});
afterEach(() => {
  cleanup();
  clearMocks();
});

describe("What the person's own SSH knows of a machine checked", () => {
  it("tells a key of another type from one that changed", async () => {
    meets = Promise.resolve({ ...MET, known: false });
    const changed = render(<PoolConnection pool="known" host="lab" plane="p" />);
    await press("Check this machine");
    expect(await screen.findByText(/only if you know why it changed/)).toBeInTheDocument();
    changed.unmount();
    meets = Promise.resolve({ ...MET, known: false, known_by_another_type: true });
    render(<PoolConnection pool="known-otherwise" host="lab" plane="p" />);
    await press("Check this machine");
    expect(
      await screen.findByText(
        /by a key of another type, not by this one.*can also mean something else/,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/why it changed/)).toBeNull();
  });

  it("warns of a key it marks as revoked", async () => {
    meets = Promise.resolve({ ...MET, known: false, revoked: true });
    render(<PoolConnection pool="revoked" host="lab" plane="p" />);
    await press("Check this machine");
    expect(await screen.findByText(/marks this key as revoked/)).toBeInTheDocument();
  });
});

describe("A check of a machine still on its way", () => {
  it("is there when the person comes back to the pool's Settings", async () => {
    const answer = heldBack();
    meets = answer.promise;
    const { unmount } = render(<PoolConnection pool="left" host="lab" plane="p" />);
    await typeAddress("ssh://ada@one");
    await press("Check this machine");
    unmount();
    answer.answer(MET);
    render(<PoolConnection pool="left" host="lab" plane="p" />);
    expect(await screen.findByText("SHA256:met")).toBeInTheDocument();
  });

  it("is asked again in another project, whose vaults are others", async () => {
    const { rerender } = render(<PoolConnection pool="planes" host="lab" plane="p" />);
    await press("Check this machine");
    await screen.findByText("SHA256:met");
    rerender(<PoolConnection pool="planes" host="lab" plane="q" />);
    expect(screen.queryByRole("button", { name: "Trust this machine" })).toBeNull();
    expect(screen.getByRole("button", { name: "Check this machine" })).toBeInTheDocument();
  });

  it("is of the address that stands in the field, which waits for it", async () => {
    const answer = heldBack();
    meets = answer.promise;
    render(<PoolConnection pool="waits" host="lab" plane="p" />);
    const address = await typeAddress("ssh://ada@one");
    await press("Check this machine");
    await userEvent.type(address, "-other");
    expect(address).toHaveValue("ssh://ada@one");
    answer.answer(MET);
    expect(await screen.findByText("SHA256:met")).toBeInTheDocument();
  });
});

describe("A field saved as the person leaves it", () => {
  it("keeps what is typed while an earlier value is being saved, and saves it next", async () => {
    const first = heldBack();
    saves = first.promise;
    render(<PoolPrice pool={row("priced")} />);
    const price = screen.getByRole("textbox", { name: "Price per hour" });
    await userEvent.type(price, "0.12 EUR{Enter}");
    await waitFor(() => expect(saved).toHaveLength(1));
    await userEvent.clear(price);
    await userEvent.type(price, "0.20 EUR");
    saves = undefined;
    first.answer(null);
    await waitFor(() => expect(screen.queryByText("Saving…")).toBeNull());
    expect(price).toHaveValue("0.20 EUR");
    await userEvent.tab();
    await waitFor(() => expect(saved).toHaveLength(2));
    expect(saved[1]).toMatchObject({ price: { amount: "0.20", currency: "EUR" } });
  });

  it("saves one of how browsers are watched without undoing the other", async () => {
    const pool = row("watched");
    kept = [pool];
    render(<PoolBrowsers pool={pool} defaults={{ frames: 15, width: 1280 }} />);
    const first = heldBack();
    saves = first.promise;
    const field = (name: string) => screen.getByRole("textbox", { name });
    await userEvent.type(field("Frames a second, at most"), "5{Enter}");
    await userEvent.type(field("Widest picture, in pixels"), "800{Enter}");
    kept = [{ ...pool, frames: 5 }];
    saves = undefined;
    first.answer(null);
    await waitFor(() => expect(saved).toHaveLength(2));
    expect(saved).toEqual([
      { name: "watched", frames: 5, width: null },
      { name: "watched", frames: 5, width: 800 },
    ]);
  });
});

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

/** The browser's own submit loads the page anew, and the window with it: only a real one shows it. */
it("checks a connection without the browser sending its form, which reloads the window", async () => {
  const sent: boolean[] = [];
  const heard = (event: Event) => {
    sent.push(!event.defaultPrevented);
    event.preventDefault();
  };
  window.addEventListener("submit", heard);
  try {
    const { unmount } = render(<PoolConnection pool="submits" host="lab" plane="p" />);
    await press("Check this machine");
    await screen.findByText("SHA256:met");
    unmount();
    render(<PoolCluster pool={TEAM} />);
    await press("Check and save");
    await screen.findByText("Saved. It reaches the same cluster.");
  } finally {
    window.removeEventListener("submit", heard);
  }
  expect(sent).toEqual([false, false]);
});

describe("The program a cluster pool's context signs in with", () => {
  const asks = (context: string) => ({
    id: `of-${context}`,
    context,
    kubeconfig: "/work/team.yaml",
    program: "/opt/bin/team-login",
    arguments: [],
    variables: [],
    server: {
      text: "https://10.0.0.1:6443",
      hidden: false,
      several: false,
      left_out: false,
      cut: false,
    },
    proxy: null,
    certificate_file: null,
    certificate: null,
    certificate_name: null,
    unencrypted: false,
    unchecked: false,
    acts_as: [],
    interactive_mode: null,
    cluster_details: null,
    changed: [],
  });
  /** The core, which asks about what `unasked` holds until it is told yes. */
  const asking = (unasked: Set<string>) => {
    const sent: { cmd: string; args: Record<string, unknown> }[] = [];
    mockIPC((cmd, given) => {
      const args = given as Record<string, unknown>;
      sent.push({ cmd, args });
      const key = String(args.pool ?? args.context);
      if (cmd === "sign_in_program")
        return { asks: unasked.has(key) ? asks(String(args.context)) : null };
      if (cmd === "sign_in_program_confirm") unasked.delete(key);
      return null;
    });
    return sent;
  };

  it("asks about the pool's own as its settings open", async () => {
    const sent = asking(new Set(["asks-own"]));
    render(<PoolCluster pool={{ ...TEAM, name: "asks-own" }} />);
    const run = await screen.findByRole("button", { name: "Run this program" });
    await questionSettles();
    await userEvent.click(run);
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Run this program" })).toBeNull(),
    );
    expect(sent).toContainEqual({
      cmd: "sign_in_program_confirm",
      args: { pool: "asks-own", kubeconfig: null, context: "kind-team", id: "of-kind-team" },
    });
    expect(sent.some((one) => one.cmd === "set_cluster_pool_context")).toBe(false);
  });

  it("asks about another context before it is checked, and saves it on the yes", async () => {
    const sent = asking(new Set(["prod-eu"]));
    render(<PoolCluster pool={{ ...TEAM, name: "asks-another" }} />);
    const context = screen.getByRole("textbox", { name: "Context" });
    await userEvent.clear(context);
    await userEvent.type(context, "prod-eu");
    await press("Check and save");
    const yes = await screen.findByRole("button", { name: "Run this program" });
    expect(sent.some((one) => one.cmd === "set_cluster_pool_context")).toBe(false);
    await questionSettles();
    await userEvent.click(yes);
    await waitFor(() =>
      expect(sent).toContainEqual({
        cmd: "set_cluster_pool_context",
        args: { name: "asks-another", kubeconfig: null, context: "prod-eu" },
      }),
    );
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

it("forgets the Docker context an address was read from, and stays where it is reached", async () => {
  context = "lab";
  render(<PoolConnection pool="from-context" host="lab" plane="p" />);
  await press("Stop comparing with lab");
  await waitFor(() => expect(screen.queryByText(/your Docker context lab/)).toBeNull());
  expect(screen.getByRole("textbox", { name: "The machine's address" })).toHaveValue(AT.route);
  expect(trusted).toEqual([]);
});
